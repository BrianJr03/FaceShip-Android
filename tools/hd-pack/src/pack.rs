//! Building the pack: every distinct texture upscaled, given a full mip chain, compressed to BC7
//! and written as one DDS file named by its key. The build is resumable: files already written
//! for the same model are kept, and the manifest is written only once every texture is done.

use crate::fidelity;
use crate::models::Set;
use crate::scan::Found;
use crate::upscale::{self, Rgba, Upscaler};
use sb4_assets::textures::GameTexture;
use sb4_hd::dds::{self, Format, Texture};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// Records the models, layout and recipe a pack folder is being built with.
const STAMP: &str = "build.txt";

/// How copies are made, beyond the models and the fidelity thresholds the stamp names: raised
/// when that changes, so a pack built the old way starts over. (The layout the game reads is
/// `sb4_hd::PACK_VERSION`.)
/// 2: transparency and font glyph sheets through their own network; drawn art's colour through
/// the faithful one; a refused copy gives way to the other colour network's.
/// 3: a see-through CMPR texel that has a colour keeps it (see [`upscale::filler`]); before,
/// every one was painted black, which showed as dark lines where such a texture repeats on a
/// surface that ignores alpha. Only those textures' copies differ from recipe 2's.
/// 4: every copy's chain goes on below the original's smallest level, down to one texel (see
/// [`hd_levels`]); the levels a recipe 3 copy has are unchanged. A pack built by recipe 2 or 3
/// is brought up to date without starting over (see [`carry_over`]).
/// 5: the copies a review found wrong are left out (see [`crate::reviewed`]); every other copy
/// is as recipe 4 made it.
/// 6: the review's list says of each texture whether it is left out or its copy is made by the
/// other colour network; copies of textures the list does not name are as before.
pub const RECIPE: u32 = 6;

/// A mip level differing from the box-filtered largest level by more than this (mean absolute
/// difference per channel, 0-255) was drawn by hand, and is kept as it is.
const ARBITRARY_MIP: f32 = 6.0;

/// Textures this small, or of one colour, gain nothing; the game keeps the original.
pub fn worth_upscaling(t: &GameTexture, level0: &Rgba) -> bool {
    if t.width <= 8 && t.height <= 8 {
        return false;
    }
    let first = &level0.pixels[..4];
    level0.pixels.chunks_exact(4).any(|p| p != first)
}

/// Half the size, averaging 2x2 texels with colour weighted by alpha.
pub fn down2(img: &Rgba) -> Rgba {
    let (w, h) = ((img.width / 2).max(1), (img.height / 2).max(1));
    let mut pixels = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let mut sum = [0u32; 4];
            let mut weighted = [0u32; 3];
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let sx = (x * 2 + dx).min(img.width - 1);
                let sy = (y * 2 + dy).min(img.height - 1);
                let p = &img.pixels[((sy * img.width + sx) * 4) as usize..][..4];
                for c in 0..4 {
                    sum[c] += p[c] as u32;
                }
                for c in 0..3 {
                    weighted[c] += p[c] as u32 * p[3] as u32;
                }
            }
            for c in 0..3 {
                let v = if sum[3] > 0 { (weighted[c] + sum[3] / 2) / sum[3] } else { (sum[c] + 2) / 4 };
                pixels.push(v as u8);
            }
            pixels.push(((sum[3] + 2) / 4) as u8);
        }
    }
    Rgba { width: w, height: h, pixels }
}

/// Half the size, each channel the plain mean of 2x2 texels: for textures whose alpha is
/// brightness rather than cover (the intensity formats), where weighting colour by it would keep
/// a faint star or glow at full brightness however small it is drawn.
pub fn down2_plain(img: &Rgba) -> Rgba {
    let (w, h) = ((img.width / 2).max(1), (img.height / 2).max(1));
    let mut pixels = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let mut sum = [0u32; 4];
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let sx = (x * 2 + dx).min(img.width - 1);
                let sy = (y * 2 + dy).min(img.height - 1);
                let p = &img.pixels[((sy * img.width + sx) * 4) as usize..][..4];
                for c in 0..4 {
                    sum[c] += p[c] as u32;
                }
            }
            pixels.extend(sum.map(|v| ((v + 2) / 4) as u8));
        }
    }
    Rgba { width: w, height: h, pixels }
}

/// The levels below `last`, each half the one before, down to one texel.
fn small_levels(last: &Rgba, intensity: bool) -> Vec<Rgba> {
    let mut levels: Vec<Rgba> = Vec::new();
    loop {
        let from = levels.last().unwrap_or(last);
        if from.width <= 1 && from.height <= 1 {
            return levels;
        }
        levels.push(if intensity { down2_plain(from) } else { down2(from) });
    }
}

/// The HD mip chain, or None when the copy is refused (see [`fidelity::true_to`]) and the game
/// keeps the original. Level 0 is the upscaled largest level, made true to the original,
/// and level 1 halves it. From the original's size down the levels are the original's own, so
/// surfaces drawn no larger than the console drew them look as they did: each halves the one
/// before, except where the game's level was drawn by hand, which is kept.
/// The chain has two levels more than the original at the top, and below the original's
/// smallest level it goes on down to one texel: the game samples no further than its own
/// levels, but the VR theater's room draws its scenery far smaller than the console ever did,
/// and without smaller levels a sky's stars sparkle as the head moves.
///
/// With `other_network`, the colour is drawn by the other network than the one the build would
/// pick (a review found the picked one's copy wrong, see [`crate::reviewed`]); there is no
/// copy when there is no other network, or the check refuses its copy.
pub fn hd_levels(t: &GameTexture, uses: &[String], level0: &Rgba, up: &Upscaler, other_network: bool) -> Option<Vec<Rgba>> {
    let wrap = (t.wrap_s, t.wrap_t);
    let kind = upscale::kind_of(t, uses, level0);
    let (copy, used) = up.upscale_by(level0, kind, wrap, None);
    let other = || upscale::fallback(used, up.two_colour_nets()).map(|other| up.upscale_by(level0, kind, wrap, Some(other)).0);
    let top = if other_network {
        fidelity::true_to(level0, other()?, kind, wrap).ok()?
    } else {
        match fidelity::true_to(level0, copy, kind, wrap) {
            Ok(top) => top,
            // A copy refused gives way to the other colour network's, if there is one: the
            // faithful network brightens some one-channel textures evenly, which the check
            // counts as redrawn.
            Err(_) => fidelity::true_to(level0, other()?, kind, wrap).ok()?,
        }
    };
    let mut levels = vec![top];
    levels.push(down2(&levels[0]));
    let mut box_filtered = level0.clone();
    for j in 0..t.levels {
        let next = if j == 0 {
            level0.clone()
        } else {
            box_filtered = down2(&box_filtered);
            let own = upscale::decode_level(t, j);
            if fidelity::mean_difference(&box_filtered, &own) > ARBITRARY_MIP {
                own
            } else {
                down2(levels.last().unwrap())
            }
        };
        levels.push(next);
    }
    let small = small_levels(levels.last().unwrap(), kind.intensity);
    levels.extend(small);
    Some(levels)
}

/// One level as BC7 blocks; partial blocks repeat the last row and column.
fn bc7(img: &Rgba) -> Vec<u8> {
    let (pw, ph) = (img.width.div_ceil(4) * 4, img.height.div_ceil(4) * 4);
    let padded;
    let data = if (pw, ph) == (img.width, img.height) {
        &img.pixels
    } else {
        let mut p = Vec::with_capacity((pw * ph * 4) as usize);
        for y in 0..ph {
            let sy = y.min(img.height - 1);
            for x in 0..pw {
                let sx = x.min(img.width - 1);
                p.extend_from_slice(&img.pixels[((sy * img.width + sx) * 4) as usize..][..4]);
            }
        }
        padded = p;
        &padded
    };
    let surface = intel_tex_2::RgbaSurface { data, width: pw, height: ph, stride: pw * 4 };
    let opaque = img.pixels.chunks_exact(4).all(|p| p[3] == 255);
    let settings = if opaque { intel_tex_2::bc7::opaque_slow_settings() } else { intel_tex_2::bc7::alpha_slow_settings() };
    intel_tex_2::bc7::compress_blocks(&settings, &surface)
}

pub fn encode(levels: &[Rgba]) -> Texture {
    Texture { format: Format::Bc7, width: levels[0].width, height: levels[0].height, levels: levels.iter().map(bc7).collect() }
}

pub fn file_for(pack: &Path, key: u64) -> PathBuf {
    pack.join(sb4_hd::file_name(key))
}

/// An empty file recording that the texture's copy was refused and left out, so a resumed or
/// repeated build does not upscale it again.
pub fn left_out_marker(pack: &Path, key: u64) -> PathBuf {
    pack.join(format!("{key:016x}.original"))
}

/// Whether an earlier build for this model and layout already dealt with the texture.
pub fn done(pack: &Path, key: u64) -> bool {
    file_for(pack, key).is_file() || left_out_marker(pack, key).is_file()
}

fn write_atomically(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("dds.tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

/// Clears a pack folder that was built with another model, layout or fidelity pass, and stamps it
/// with this one.
fn prepare(pack: &Path, stamp: &str) -> Result<(), String> {
    std::fs::create_dir_all(pack).map_err(|e| format!("{}: {e}", pack.display()))?;
    let stamp_path = pack.join(STAMP);
    let current = std::fs::read_to_string(&stamp_path).unwrap_or_default();
    if current != stamp {
        let mut removed = 0;
        for entry in std::fs::read_dir(pack).map_err(|e| e.to_string())?.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.ends_with(".dds") || name.ends_with(".dds.tmp") || name.ends_with(".original") || name == sb4_hd::MANIFEST {
                std::fs::remove_file(entry.path()).map_err(|e| format!("{name}: {e}"))?;
                removed += 1;
            }
        }
        if removed > 0 {
            eprintln!("[hd-pack] the pack was built with another model or layout; removed {removed} files");
        }
        std::fs::write(&stamp_path, stamp).map_err(|e| e.to_string())?;
    }
    Ok(())
}

struct Job {
    key: u64,
    levels: Vec<Rgba>,
}

pub struct Summary {
    pub written: usize,
    pub kept: usize,
    pub skipped: usize,
    /// Copies refused (redrawn, of noise, or found wrong by a review), so the game keeps the
    /// originals.
    pub redrawn: usize,
}

fn minutes(seconds: f64) -> String {
    if seconds < 90.0 { format!("{seconds:.0} s") } else { format!("{:.0} min", seconds / 60.0) }
}

/// What `build.txt` holds for a pack built with this layout, model and fidelity pass; a pack
/// folder holding anything else starts over.
pub fn stamp(models: &Set) -> String {
    let mut text = format!("version = {}\nrecipe = {RECIPE}\n", sb4_hd::PACK_VERSION);
    for (role, m) in [("model", models.surface), ("drawn_model", models.drawn), ("alpha_model", models.alpha)] {
        text += &format!("{role} = \"{}\"\n{role}_sha256 = \"{}\"\n", m.id, m.sha256);
    }
    text + &format!("grainier = {}\nfidelity = \"{}\"\n", upscale::GRAINIER, fidelity::settings())
}

/// What `build.txt` holds for a pack built the same way by recipe `recipe`.
fn stamp_of_recipe(models: &Set, recipe: u32) -> String {
    stamp(models).replacen(&format!("recipe = {RECIPE}\n"), &format!("recipe = {recipe}\n"), 1)
}

/// Whether recipe 3 makes this texture's copy differently from recipe 2: CMPR textures with
/// see-through texels, and no others.
pub fn remade_since_recipe_2(t: &GameTexture) -> bool {
    t.format == sb4_gx::texture::format::CMPR && upscale::decode_level(t, 0).pixels.chunks_exact(4).any(|p| p[3] == 0)
}

/// Gives a copy written by recipe 2 or 3 the levels recipe 4 adds below its smallest, made from
/// that smallest level as the build makes them. Whether anything was added.
fn add_small_levels(path: &Path, intensity: bool) -> Result<bool, String> {
    let named = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
    let bytes = std::fs::read(path).map_err(|e| named(&e))?;
    let mut texture = dds::read(&bytes).ok_or_else(|| named(&"not a pack file"))?;
    let last = texture.levels.len().saturating_sub(1);
    let (width, height) = texture.level_dims(last);
    if texture.format != Format::Bc7 || (width <= 1 && height <= 1) {
        return Ok(false);
    }
    let pixels = dds::level_rgba(&texture, last).ok_or_else(|| named(&"its smallest level could not be read"))?;
    let small = small_levels(&Rgba { width, height, pixels }, intensity);
    texture.levels.extend(small.iter().map(bc7));
    write_atomically(path, &dds::write(&texture)).map_err(|e| named(&e))?;
    Ok(true)
}

/// What [`carry_over`] did to an older pack.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Carried {
    /// Copies removed, to be made anew by the build that follows.
    pub removed: usize,
    /// Copies given the levels below their smallest.
    pub extended: usize,
    /// Copies taken out because a review found them wrong (see [`crate::reviewed`]).
    pub reviewed: usize,
}

/// Brings a pack built by an earlier recipe (2 to 5), otherwise the same way, up to this one
/// without starting over:
/// - the copies the review says to leave out are taken out (the game keeps its originals);
/// - the copies it says to make with the other colour network are removed, to be made anew by
///   the build that follows, and so are the copies recipe 3 makes differently in a recipe 2 pack;
/// - a texture marked left out that the review does not say to leave out is tried again (the
///   list has changed since recipe 5: some textures came off it, some now try the other
///   network);
/// - every other copy is kept, and one from before recipe 4 is given the small levels that
///   recipe adds.
///
/// `found` is every texture in the game, whatever part of them that build is for. None when the
/// pack is not such a pack (the build then keeps it or starts it over as before).
pub fn carry_over(found: &[Found], pack: &Path, models: &Set) -> Result<Option<Carried>, String> {
    let stamp_path = pack.join(STAMP);
    let current = std::fs::read_to_string(&stamp_path).unwrap_or_default();
    let from = (2..RECIPE).find(|&recipe| !current.is_empty() && current == stamp_of_recipe(models, recipe));
    let (Some(from), 6) = (from, RECIPE) else { return Ok(None) };
    // The manifest goes first: without it the pack counts as unfinished until the build ends.
    let manifest = pack.join(sb4_hd::MANIFEST);
    if manifest.is_file() {
        std::fs::remove_file(&manifest).map_err(|e| format!("{}: {e}", manifest.display()))?;
    }
    let remove = |path: &Path| std::fs::remove_file(path).map_err(|e| format!("{}: {e}", path.display()));
    let mut carried = Carried::default();
    for f in found {
        let (path, marker) = (file_for(pack, f.key), left_out_marker(pack, f.key));
        match crate::reviewed::action(f.key) {
            Some(crate::reviewed::Action::Leave) => {
                if path.is_file() {
                    remove(&path)?;
                    carried.reviewed += 1;
                }
                std::fs::write(&marker, b"").map_err(|e| format!("{}: {e}", marker.display()))?;
                continue;
            }
            // Made anew, by the other network.
            Some(crate::reviewed::Action::Other) => {
                for path in [path, marker] {
                    if path.is_file() {
                        remove(&path)?;
                        carried.removed += 1;
                    }
                }
                continue;
            }
            None => {}
        }
        if from == 2 && remade_since_recipe_2(&f.texture) {
            for path in [path, marker] {
                if path.is_file() {
                    remove(&path)?;
                    carried.removed += 1;
                }
            }
            continue;
        }
        // Left out by recipe 5's list, or by the check: tried again.
        if from == 5 && marker.is_file() && !path.is_file() {
            remove(&marker)?;
            carried.removed += 1;
        }
        if from < 4 && path.is_file() {
            // I4 and I8: one value for colour and alpha alike (see `upscale::kind_of`).
            match add_small_levels(&path, matches!(f.texture.format, 0 | 1)) {
                Ok(true) => carried.extended += 1,
                Ok(false) => {}
                // A file that is no pack file (cut short, or put there by something else) does not
                // hold the pack up: it goes, and the build that follows makes the copy anew.
                Err(e) => {
                    eprintln!("[hd-pack] {e}; the copy is made anew");
                    remove(&path)?;
                    carried.removed += 1;
                }
            }
        }
    }
    // The stamp last: stopped before it, the next build does this again (a copy that has its
    // small levels already is left as it is).
    std::fs::write(&stamp_path, stamp(models)).map_err(|e| format!("{}: {e}", stamp_path.display()))?;
    Ok(Some(carried))
}

/// The layout version in a pack folder's `build.txt`, if any.
pub fn built_version(pack: &Path) -> Option<u32> {
    let text = std::fs::read_to_string(pack.join(STAMP)).ok()?;
    text.lines().find_map(|l| l.strip_prefix("version = ")?.trim().parse().ok())
}

/// Builds the pack in `pack` for every texture in `found`.
pub fn build(found: &[Found], up: &Upscaler, pack: &Path, models: &Set) -> Result<Summary, String> {
    let stamp = stamp(models);
    prepare(pack, &stamp)?;
    let _ = std::fs::remove_file(pack.join(sb4_hd::MANIFEST));

    // What is left to do.
    let mut todo = Vec::new();
    let mut summary = Summary { written: 0, kept: 0, skipped: 0, redrawn: 0 };
    for f in found {
        // The review's list wins over a copy made before the texture was put on it.
        if crate::reviewed::left_out(f.key) && file_for(pack, f.key).is_file() {
            let path = file_for(pack, f.key);
            std::fs::remove_file(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let marker = left_out_marker(pack, f.key);
            std::fs::write(&marker, b"").map_err(|e| format!("{}: {e}", marker.display()))?;
        }
        if file_for(pack, f.key).is_file() {
            summary.kept += 1;
        } else if left_out_marker(pack, f.key).is_file() {
            summary.redrawn += 1;
        } else {
            todo.push(f);
        }
    }
    let total_texels: u64 = todo.iter().map(|f| f.texture.width as u64 * f.texture.height as u64).sum();
    eprintln!(
        "[hd-pack] {} textures to upscale ({:.1} M texels), {} already done",
        todo.len(),
        total_texels as f64 / 1e6,
        summary.kept
    );

    // Compression and writing run on the processor while the next texture upscales on the GPU.
    let (sender, receiver) = mpsc::sync_channel::<Job>(16);
    let receiver = Arc::new(Mutex::new(receiver));
    let workers = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(2, 24);
    let failure: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let handles: Vec<_> = (0..workers)
        .map(|_| {
            let receiver = Arc::clone(&receiver);
            let failure = Arc::clone(&failure);
            let pack = pack.to_path_buf();
            std::thread::spawn(move || {
                loop {
                    let job = match receiver.lock().unwrap().recv() {
                        Ok(job) => job,
                        Err(_) => return,
                    };
                    let bytes = dds::write(&encode(&job.levels));
                    let path = file_for(&pack, job.key);
                    if let Err(e) = write_atomically(&path, &bytes) {
                        failure.lock().unwrap().get_or_insert(format!("{}: {e}", path.display()));
                    }
                }
            })
        })
        .collect();

    let started = Instant::now();
    let mut last_report = Instant::now();
    let mut texels_done = 0u64;
    for (i, f) in todo.iter().enumerate() {
        if let Some(e) = failure.lock().unwrap().clone() {
            drop(sender);
            return Err(e);
        }
        let t = &f.texture;
        let level0 = upscale::decode_level(t, 0);
        if !worth_upscaling(t, &level0) {
            summary.skipped += 1;
        } else if crate::reviewed::left_out(f.key) {
            // A review found this texture's copy wrong: the game keeps the original.
            let marker = left_out_marker(pack, f.key);
            std::fs::write(&marker, b"").map_err(|e| format!("{}: {e}", marker.display()))?;
            summary.redrawn += 1;
        } else if let Some(levels) = hd_levels(t, &f.uses, &level0, up, crate::reviewed::other_network(f.key)) {
            sender.send(Job { key: f.key, levels }).map_err(|_| "the compression threads stopped")?;
            summary.written += 1;
        } else {
            let marker = left_out_marker(pack, f.key);
            std::fs::write(&marker, b"").map_err(|e| format!("{}: {e}", marker.display()))?;
            summary.redrawn += 1;
        }
        texels_done += t.width as u64 * t.height as u64;
        if last_report.elapsed().as_secs_f64() >= 5.0 || i + 1 == todo.len() {
            last_report = Instant::now();
            let elapsed = started.elapsed().as_secs_f64();
            let left = if texels_done > 0 { elapsed * (total_texels - texels_done) as f64 / texels_done as f64 } else { 0.0 };
            eprintln!(
                "[hd-pack] {}/{} textures, {:.1}/{:.1} M texels, {} so far, about {} left",
                i + 1,
                todo.len(),
                texels_done as f64 / 1e6,
                total_texels as f64 / 1e6,
                minutes(elapsed),
                minutes(left)
            );
        }
    }
    drop(sender);
    for h in handles {
        h.join().map_err(|_| "a compression thread panicked")?;
    }
    if let Some(e) = failure.lock().unwrap().clone() {
        return Err(e);
    }
    let manifest = sb4_hd::Manifest {
        version: sb4_hd::PACK_VERSION,
        model: models.label(),
        textures: summary.written + summary.kept,
    };
    std::fs::write(pack.join(sb4_hd::MANIFEST), manifest.to_text()).map_err(|e| e.to_string())?;
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn down2_weights_colour_by_alpha() {
        // A red opaque texel beside three transparent black ones stays red, a quarter opaque.
        let img = Rgba { width: 2, height: 2, pixels: vec![255, 0, 0, 255, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0] };
        let d = down2(&img);
        assert_eq!((d.width, d.height), (1, 1));
        assert_eq!(d.pixels, vec![255, 0, 0, 64]);
        // Odd sizes repeat the last column.
        let img = Rgba { width: 3, height: 1, pixels: [10u8, 10, 10, 255].repeat(3) };
        assert_eq!(down2(&img).width, 1);
    }

    /// An 8x8 CMPR texture of one colour; with `see_through`, its first texel is see-through.
    fn cmpr(see_through: bool, shade: u8) -> GameTexture {
        // Four sub-blocks of two equal colours: index 0 is the colour, index 3 see-through.
        let mut data = Vec::new();
        for _ in 0..4 {
            data.extend_from_slice(&[shade, 0x1F, shade, 0x1F, 0, 0, 0, 0]);
        }
        if see_through {
            data[4] = 0b11_00_00_00;
        }
        GameTexture {
            source: "ObjectData/Test.arc:Test.bdl".into(),
            name: "Test".into(),
            format: sb4_gx::texture::format::CMPR,
            width: 8,
            height: 8,
            levels: 1,
            wrap_s: sb4_assets::textures::Wrap::Repeat,
            wrap_t: sb4_assets::textures::Wrap::Repeat,
            data,
            palette: None,
        }
    }

    fn models() -> Set {
        let find = |id| crate::models::find(id).unwrap();
        Set { surface: find(crate::models::DEFAULT), drawn: find(crate::models::DEFAULT_DRAWN), alpha: find(crate::models::DEFAULT_ALPHA) }
    }

    #[test]
    fn only_cmpr_textures_with_see_through_texels_are_remade() {
        assert!(remade_since_recipe_2(&cmpr(true, 0x12)));
        assert!(!remade_since_recipe_2(&cmpr(false, 0x12)));
        // Another format's see-through texels were never painted black.
        let mut other = cmpr(true, 0x12);
        other.format = sb4_gx::texture::format::RGB5A3;
        other.data = vec![0; 8 * 8 * 2];
        assert!(!remade_since_recipe_2(&other));
    }

    /// A copy as recipes 2 and 3 wrote one for an 8x8 texture of one level: 32x32, 16x16 and the
    /// original's 8x8.
    fn older_copy(shade: u8) -> Vec<u8> {
        let level = |side: u32| Rgba { width: side, height: side, pixels: [shade, 40, 90, 255].repeat((side * side) as usize) };
        dds::write(&encode(&[level(32), level(16), level(8)]))
    }

    #[test]
    fn an_older_pack_is_brought_up_to_date_without_starting_over() {
        let pack = std::env::temp_dir().join(format!("sb4-hd-pack-carry-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pack);
        std::fs::create_dir_all(&pack).unwrap();
        let models = models();
        // Four textures: see-through with a copy, see-through left out, opaque with a copy,
        // opaque left out.
        let found: Vec<Found> = [(1u64, true), (2, true), (3, false), (4, false)]
            .into_iter()
            .map(|(key, clear)| Found { key, texture: cmpr(clear, key as u8), uses: Vec::new() })
            .collect();
        let write_all = |stamp_text: &str| {
            for path in [file_for(&pack, 1), file_for(&pack, 3)] {
                std::fs::write(path, older_copy(200)).unwrap();
            }
            for path in [left_out_marker(&pack, 2), left_out_marker(&pack, 4), pack.join(sb4_hd::MANIFEST)] {
                std::fs::write(path, b"x").unwrap();
            }
            std::fs::write(pack.join(STAMP), stamp_text).unwrap();
        };
        let levels = |key: u64| dds::read(&std::fs::read(file_for(&pack, key)).unwrap()).unwrap().levels.len();
        let recipe_2 = stamp_of_recipe(&models, 2);
        assert_ne!(recipe_2, stamp(&models));

        // From recipe 2: the see-through ones are made anew, the others kept and given their
        // small levels (32, 16, 8, then 4, 2 and 1).
        write_all(&recipe_2);
        assert_eq!(carry_over(&found, &pack, &models), Ok(Some(Carried { removed: 2, extended: 1, reviewed: 0 })));
        assert!(!file_for(&pack, 1).exists() && !left_out_marker(&pack, 2).exists(), "the see-through ones are made anew");
        assert!(left_out_marker(&pack, 4).exists(), "a copy left out stays left out");
        assert_eq!(levels(3), 6);
        assert!(!pack.join(sb4_hd::MANIFEST).exists(), "unfinished until the build ends");
        assert_eq!(std::fs::read_to_string(pack.join(STAMP)).unwrap(), stamp(&models));
        // The levels it had are untouched, and the new ones are the same colour.
        let kept = dds::read(&std::fs::read(file_for(&pack, 3)).unwrap()).unwrap();
        assert_eq!(kept.levels[..3], dds::read(&older_copy(200)).unwrap().levels[..]);
        let smallest = dds::level_rgba(&kept, 5).unwrap();
        assert!(smallest.iter().zip([200u8, 40, 90, 255]).all(|(a, b)| a.abs_diff(b) <= 2), "{smallest:?}");

        // Up to date: left alone.
        std::fs::write(pack.join(sb4_hd::MANIFEST), b"x").unwrap();
        assert_eq!(carry_over(&found, &pack, &models), Ok(None));
        assert!(pack.join(sb4_hd::MANIFEST).exists());

        // From recipe 3: nothing is made anew, every copy gets its small levels.
        write_all(&stamp_of_recipe(&models, 3));
        assert_eq!(carry_over(&found, &pack, &models), Ok(Some(Carried { removed: 0, extended: 2, reviewed: 0 })));
        assert_eq!((levels(1), levels(3)), (6, 6));
        assert!(left_out_marker(&pack, 2).exists());
        // Stopped before the stamp was written and run again: copies already extended stay.
        std::fs::write(pack.join(STAMP), stamp_of_recipe(&models, 3)).unwrap();
        assert_eq!(carry_over(&found, &pack, &models), Ok(Some(Carried::default())));
        assert_eq!(levels(1), 6);

        // From recipe 4, with a texture a review found wrong: its copy is taken out and marked
        // left out, and nothing else is touched.
        // 02a2cd8928b88d36 is on the list as left out, 0161a4658b2231e9 as made by the other network.
        let (listed, other) = (0x02a2_cd89_28b8_8d36, 0x0161_a465_8b22_31e9);
        assert!(crate::reviewed::left_out(listed) && crate::reviewed::other_network(other));
        let mut with_listed: Vec<Found> = vec![Found { key: listed, texture: cmpr(false, 9), uses: Vec::new() }];
        with_listed.extend([3u64, 4].into_iter().map(|key| Found { key, texture: cmpr(false, key as u8), uses: Vec::new() }));
        write_all(&stamp_of_recipe(&models, 4));
        std::fs::write(file_for(&pack, listed), older_copy(90)).unwrap();
        assert_eq!(carry_over(&with_listed, &pack, &models), Ok(Some(Carried { removed: 0, extended: 0, reviewed: 1 })));
        assert!(!file_for(&pack, listed).exists() && left_out_marker(&pack, listed).exists());
        assert_eq!(levels(3), 3, "a recipe 4 copy is left as it is");
        assert!(left_out_marker(&pack, 4).exists(), "a recipe 4 pack's left-out textures stay left out");
        assert_eq!(std::fs::read_to_string(pack.join(STAMP)).unwrap(), stamp(&models));
        let _ = std::fs::remove_file(left_out_marker(&pack, listed));

        // From recipe 5: a texture the list now gives to the other network is made anew, whether
        // it was left out or had a copy; one left out that the list does not say to leave out
        // is tried again; one the list says to leave out stays out.
        let mut with_other = with_listed;
        with_other.push(Found { key: other, texture: cmpr(false, 7), uses: Vec::new() });
        write_all(&stamp_of_recipe(&models, 5));
        for marker in [listed, other] {
            std::fs::write(left_out_marker(&pack, marker), b"").unwrap();
        }
        assert_eq!(carry_over(&with_other, &pack, &models), Ok(Some(Carried { removed: 2, extended: 0, reviewed: 0 })));
        assert!(!left_out_marker(&pack, other).exists() && !file_for(&pack, other).exists(), "to be made by the other network");
        assert!(!left_out_marker(&pack, 4).exists(), "tried again");
        assert!(left_out_marker(&pack, listed).exists() && file_for(&pack, 3).exists());
        let _ = std::fs::remove_file(left_out_marker(&pack, listed));

        // A file that is no pack file does not stop it: it is removed, to be made anew.
        write_all(&stamp_of_recipe(&models, 3));
        std::fs::write(file_for(&pack, 3), b"not a pack file").unwrap();
        assert_eq!(carry_over(&found, &pack, &models), Ok(Some(Carried { removed: 1, extended: 1, reviewed: 0 })));
        assert!(!file_for(&pack, 3).exists() && levels(1) == 6);
        assert_eq!(std::fs::read_to_string(pack.join(STAMP)).unwrap(), stamp(&models));

        // Built another way (other thresholds, say): not carried over; the build starts it over.
        write_all(&recipe_2.replace("grainier = ", "grainier = 9"));
        assert_eq!(carry_over(&found, &pack, &models), Ok(None));
        assert!(file_for(&pack, 1).exists() && pack.join(sb4_hd::MANIFEST).exists());
        assert_eq!(levels(1), 3);
        // No pack yet.
        let _ = std::fs::remove_dir_all(&pack);
        assert_eq!(carry_over(&found, &pack, &models), Ok(None));
    }

    #[test]
    fn a_copys_chain_goes_down_to_one_texel() {
        // Cover-weighted for pictures, a plain mean where alpha is brightness.
        let mut texels = vec![0u8; 4 * 2 * 4];
        texels[..4].copy_from_slice(&[200, 0, 0, 255]);
        let small = small_levels(&Rgba { width: 4, height: 2, pixels: texels.clone() }, false);
        assert_eq!(small.iter().map(|l| (l.width, l.height)).collect::<Vec<_>>(), [(2, 1), (1, 1)]);
        assert_eq!(small[1].pixels, [200, 0, 0, 32]);
        let mut star = vec![0u8; 2 * 2 * 4];
        star[..4].fill(255);
        assert_eq!(small_levels(&Rgba { width: 2, height: 2, pixels: star }, true)[0].pixels, [64, 64, 64, 64]);
        assert!(small_levels(&Rgba { width: 1, height: 1, pixels: vec![1, 2, 3, 4] }, false).is_empty());
    }

    #[test]
    fn bc7_round_trips_a_flat_colour() {
        let img = Rgba { width: 6, height: 5, pixels: [200u8, 100, 50, 255].repeat(30) };
        let t = encode(&[img.clone()]);
        assert_eq!(t.levels[0].len(), 2 * 2 * 16);
        let back = dds::level_rgba(&dds::read(&dds::write(&t)).unwrap(), 0).unwrap();
        assert!(back.iter().zip(&img.pixels).all(|(a, b)| a.abs_diff(*b) <= 2), "{back:?}");
    }
}
