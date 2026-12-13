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
/// surface that ignores alpha. Only those textures' copies differ from recipe 2's (see
/// [`carry_over`]).
pub const RECIPE: u32 = 3;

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

/// The HD mip chain, or None when the copy is refused (see [`fidelity::true_to`]) and the game
/// keeps the original. Level 0 is the upscaled largest level, made true to the original,
/// and level 1 halves it. From the original's size down the levels are the original's own, so
/// surfaces drawn no larger than the console drew them look as they did: each halves the one
/// before, except where the game's level was drawn by hand, which is kept.
/// The chain has two levels more than the original (the new top ones).
pub fn hd_levels(t: &GameTexture, uses: &[String], level0: &Rgba, up: &Upscaler) -> Option<Vec<Rgba>> {
    let wrap = (t.wrap_s, t.wrap_t);
    let kind = upscale::kind_of(t, uses, level0);
    let (copy, used) = up.upscale_by(level0, kind, wrap, None);
    let top = match fidelity::true_to(level0, copy, kind, wrap) {
        Ok(top) => top,
        // A copy refused gives way to the other colour network's, if there is one: the faithful
        // network brightens some one-channel textures evenly, which the check counts as redrawn.
        Err(_) => {
            let other = upscale::fallback(used, up.two_colour_nets())?;
            fidelity::true_to(level0, up.upscale_by(level0, kind, wrap, Some(other)).0, kind, wrap).ok()?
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
    /// Copies refused (redrawn, or of noise), so the game keeps the originals.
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

/// Brings a pack built by recipe 2, otherwise the same way, up to this recipe without starting
/// over: the copies the recipe makes differently are removed, to be made anew by the build that
/// follows, and every other copy stays. `found` is every texture in the game, whatever part of
/// them that build is for. Gives how many copies were removed, or None when the pack is not such
/// a pack (the build then keeps it or starts it over as before).
pub fn carry_over(found: &[Found], pack: &Path, models: &Set) -> Result<Option<usize>, String> {
    let stamp_path = pack.join(STAMP);
    let current = std::fs::read_to_string(&stamp_path).unwrap_or_default();
    if RECIPE != 3 || current.is_empty() || current != stamp_of_recipe(models, 2) {
        return Ok(None);
    }
    // The manifest goes first: without it the pack counts as unfinished until the build ends.
    let manifest = pack.join(sb4_hd::MANIFEST);
    if manifest.is_file() {
        std::fs::remove_file(&manifest).map_err(|e| format!("{}: {e}", manifest.display()))?;
    }
    let mut removed = 0;
    for f in found.iter().filter(|f| remade_since_recipe_2(&f.texture)) {
        for path in [file_for(pack, f.key), left_out_marker(pack, f.key)] {
            if path.is_file() {
                std::fs::remove_file(&path).map_err(|e| format!("{}: {e}", path.display()))?;
                removed += 1;
            }
        }
    }
    // The stamp last: stopped before it, the next build does this again.
    std::fs::write(&stamp_path, stamp(models)).map_err(|e| format!("{}: {e}", stamp_path.display()))?;
    Ok(Some(removed))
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
        } else if let Some(levels) = hd_levels(t, &f.uses, &level0, up) {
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

    #[test]
    fn a_recipe_2_pack_keeps_every_copy_but_the_remade_ones() {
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
            for path in [file_for(&pack, 1), left_out_marker(&pack, 2), file_for(&pack, 3), left_out_marker(&pack, 4), pack.join(sb4_hd::MANIFEST)] {
                std::fs::write(path, b"x").unwrap();
            }
            std::fs::write(pack.join(STAMP), stamp_text).unwrap();
        };
        let recipe_2 = stamp_of_recipe(&models, 2);
        assert_ne!(recipe_2, stamp(&models));
        write_all(&recipe_2);
        assert_eq!(carry_over(&found, &pack, &models), Ok(Some(2)));
        assert!(!file_for(&pack, 1).exists() && !left_out_marker(&pack, 2).exists(), "the see-through ones are made anew");
        assert!(file_for(&pack, 3).exists() && left_out_marker(&pack, 4).exists(), "the others are kept");
        assert!(!pack.join(sb4_hd::MANIFEST).exists(), "unfinished until the build ends");
        assert_eq!(std::fs::read_to_string(pack.join(STAMP)).unwrap(), stamp(&models));
        // Up to date: left alone.
        std::fs::write(pack.join(sb4_hd::MANIFEST), b"x").unwrap();
        assert_eq!(carry_over(&found, &pack, &models), Ok(None));
        assert!(pack.join(sb4_hd::MANIFEST).exists());
        // Built another way (other thresholds, say): not carried over; the build starts it over.
        write_all(&recipe_2.replace("grainier = ", "grainier = 9"));
        assert_eq!(carry_over(&found, &pack, &models), Ok(None));
        assert!(file_for(&pack, 1).exists() && pack.join(sb4_hd::MANIFEST).exists());
        // No pack yet.
        let _ = std::fs::remove_dir_all(&pack);
        assert_eq!(carry_over(&found, &pack, &models), Ok(None));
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
