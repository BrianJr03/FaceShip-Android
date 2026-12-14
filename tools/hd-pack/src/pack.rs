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

/// Lists how each copy in a pack folder came to be made (see [`Made`]).
pub const MADE: &str = "made.txt";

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
/// 7: every texture with a picture in it gets a copy. Copies are made from the texture with its
/// dither and rounding taken out, start from its smooth enlargement, take strong lines from the
/// faithful network and finer detail only where every network agrees, and are held to what the
/// original supports (see [`crate::clean`] and [`Upscaler::make`]); a copy the check would
/// have refused is made gentler or smooth instead, and the review's list says which textures
/// are made that way from the start. Every copy differs from recipe 6's: an older pack starts over.
pub const RECIPE: u32 = 7;

/// A copy no texel of which differs from the original drawn larger by more than this (0-255)
/// shows nothing the original does not, and is left out: flat fills, even gradients.
pub const SAME_PICTURE: u8 = 2;

/// A mip level differing from the box-filtered largest level by more than this (mean absolute
/// difference per channel, 0-255) was drawn by hand, and is kept as it is.
const ARBITRARY_MIP: f32 = 6.0;

/// A texture of one colour gains nothing; the game keeps the original.
pub fn worth_upscaling(_t: &GameTexture, level0: &Rgba) -> bool {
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

/// How a texture's copy came to be made (see [`top_level`]), from the most the networks may
/// add to the least.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Made {
    /// By the networks.
    Network,
    /// By the networks, held closer to the smooth enlargement: the review's list says so, or
    /// the networks' own copy strayed too far from the original.
    Gentle,
    /// The smooth enlargement: the list says so, the texture is noise from texel to texel
    /// (where a network can only invent something else), or the gentle copy strayed too.
    Smooth,
    /// No copy: it would show nothing the original drawn larger does not.
    Same,
}

impl Made {
    fn parse(word: &str) -> Option<Made> {
        [Made::Network, Made::Gentle, Made::Smooth, Made::Same].into_iter().find(|m| format!("{m:?}") == word)
    }

    /// The way to make a copy that comes out like this one.
    fn how(self) -> upscale::Make {
        match self {
            Made::Network => upscale::Make::Network,
            Made::Gentle => upscale::Make::Gentle,
            Made::Smooth | Made::Same => upscale::Make::Smooth,
        }
    }
}

/// The textures that belong together and are made the same way: the frames of one animation,
/// the sheets of one font, the faces of one eye. They are the ones of one file, format and size
/// whose names differ only in the number they end with. A frame the networks may sharpen
/// beside one held smooth would flicker as the animation runs.
pub fn group_of(t: &GameTexture) -> (String, String, u32, u32, u32) {
    // `Name12`, `Name.3`, `Sheet.brfnt#7`, and `steam03_ia` (the particles' names end with what
    // their texels hold): the name without its last run of digits.
    let (stem, kind) = match t.name.rfind('_') {
        Some(at) if (1..=3).contains(&(t.name.len() - at - 1)) && t.name[at + 1..].chars().all(|c| c.is_ascii_lowercase()) => t.name.split_at(at),
        _ => (t.name.as_str(), ""),
    };
    let name = stem.trim_end_matches(|c: char| c.is_ascii_digit());
    let name = if name.len() == stem.len() { name } else { name.trim_end_matches(['.', '#', '_']) };
    (t.source.clone(), format!("{name}{kind}"), t.format, t.width, t.height)
}

/// How the list (`reviewed.txt`) has a texture's copy made: its own word or, for one of a
/// group, the gentlest word on any of the group (see [`group_of`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    /// The list names neither it nor its group: by the networks.
    Network,
    Gentle,
    Smooth,
    /// No copy: the game reads it as numbers.
    Leave,
}

impl Asked {
    fn parse(word: &str) -> Option<Asked> {
        [Asked::Network, Asked::Gentle, Asked::Smooth, Asked::Leave].into_iter().find(|a| format!("{a:?}") == word)
    }

    /// The way to start making the copy; none for a texture left as it is.
    fn how(self) -> Option<upscale::Make> {
        match self {
            Asked::Network => Some(upscale::Make::Network),
            Asked::Gentle => Some(upscale::Make::Gentle),
            Asked::Smooth => Some(upscale::Make::Smooth),
            Asked::Leave => None,
        }
    }
}

/// What the list asks for each of `found`, by key. `listed` is the list's word on a key
/// ([`crate::reviewed::action`]).
pub fn asked(found: &[Found], listed: &dyn Fn(u64) -> Option<crate::reviewed::Action>) -> std::collections::HashMap<u64, Asked> {
    use crate::reviewed::Action;
    // The gentlest word on any texture of each group.
    let mut groups: std::collections::HashMap<_, Asked> = std::collections::HashMap::new();
    for f in found {
        let word = match listed(f.key) {
            Some(Action::Smooth) => Asked::Smooth,
            Some(Action::Gentle) => Asked::Gentle,
            _ => continue,
        };
        let entry = groups.entry(group_of(&f.texture)).or_insert(word);
        if word == Asked::Smooth {
            *entry = word;
        }
    }
    found
        .iter()
        .map(|f| {
            let word = match listed(f.key) {
                Some(Action::Leave) => Asked::Leave,
                _ => groups.get(&group_of(&f.texture)).copied().unwrap_or(Asked::Network),
            };
            (f.key, word)
        })
        .collect()
}

/// What a pack folder's `made.txt` says of each texture it has dealt with: how its copy came
/// out and what the list asked for it then (not in lines written before that was recorded).
/// The last word on a texture counts.
pub fn read_made(pack: &Path) -> std::collections::HashMap<u64, (Made, Option<Asked>)> {
    std::fs::read_to_string(pack.join(MADE))
        .unwrap_or_default()
        .lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let key = u64::from_str_radix(words.next()?, 16).ok()?;
            Some((key, (Made::parse(words.next()?)?, words.next().and_then(Asked::parse))))
        })
        .collect()
}

/// The textures of `found` that the pack has dealt with another way than the list asks now
/// (`asked`, see [`asked`]): their entry in `reviewed.txt` was added, changed or removed since.
/// A copy from before the list's word was recorded counts when it cannot have come from that
/// word: asked smooth and not smooth, asked gentle and drawn by the networks unheld, or asked
/// to be left and there. (A gentle or smooth one the list does not name may have come out so
/// by itself, and stays.)
pub fn changed(found: &[Found], pack: &Path, asked: &std::collections::HashMap<u64, Asked>) -> Vec<u64> {
    let made = read_made(pack);
    found
        .iter()
        .filter(|f| {
            let (Some(&(made, recorded)), Some(&now)) = (made.get(&f.key), asked.get(&f.key)) else { return false };
            let copy = file_for(pack, f.key).is_file();
            match recorded {
                Some(then) => then != now && (copy || left_out_marker(pack, f.key).is_file()),
                None => copy && matches!((now, made), (Asked::Smooth, Made::Network | Made::Gentle) | (Asked::Gentle, Made::Network) | (Asked::Leave, _)),
            }
        })
        .map(|f| f.key)
        .collect()
}

/// Takes out of the pack what it holds for the textures [`changed`] names, so the build makes
/// them again the way the list asks now. How many there were.
fn forget_changed(found: &[Found], pack: &Path, asked: &std::collections::HashMap<u64, Asked>) -> Result<usize, String> {
    let keys = changed(found, pack, asked);
    for key in &keys {
        for path in [file_for(pack, *key), file_for(pack, sb4_hd::painted_key(*key)), left_out_marker(pack, *key)] {
            if path.is_file() {
                std::fs::remove_file(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            }
        }
    }
    Ok(keys.len())
}

/// Whether `copy` shows nothing that `original` drawn larger does not (see [`SAME_PICTURE`]).
pub fn same_picture(original: &Rgba, copy: &Rgba, wrap: (sb4_assets::textures::Wrap, sb4_assets::textures::Wrap)) -> bool {
    let plain = upscale::bilinear(original, sb4_hd::SCALE, wrap);
    plain.pixels.len() == copy.pixels.len() && plain.pixels.iter().zip(&copy.pixels).all(|(a, b)| a.abs_diff(*b) <= SAME_PICTURE)
}

/// The largest level of a texture's copy and how it was made, starting the way `how` says:
/// the networks' copy unless it strays from the original as a redrawn one does (see
/// [`fidelity::Measure::refusal`]), then a gentle one, then the smooth enlargement, which
/// cannot stray. A texture that is noise from texel to texel goes straight to the smooth one.
/// The networks' copies are made true to the texture with its dither and rounding taken out.
pub fn top_level(level0: &Rgba, kind: upscale::Kind, wrap: (sb4_assets::textures::Wrap, sb4_assets::textures::Wrap), up: &Upscaler, how: upscale::Make) -> (Rgba, Made) {
    use upscale::Make;
    let cleaned = up.cleaned(level0, kind, wrap);
    let noise = {
        let (detail, spread) = (fidelity::fine_detail(level0), fidelity::spread(level0));
        detail >= fidelity::NOISE_DETAIL && spread > 0.0 && detail / spread >= fidelity::NOISE_SHARE
    };
    let steps: &[(Make, Made)] = match how {
        _ if noise => &[],
        Make::Network => &[(Make::Network, Made::Network), (Make::Gentle, Made::Gentle)],
        Make::Gentle => &[(Make::Gentle, Made::Gentle)],
        Make::Smooth => &[],
    };
    for &(make, made) in steps {
        if let Ok(top) = fidelity::true_to(&cleaned, up.make(level0, kind, wrap, make), kind, wrap) {
            return (top, made);
        }
    }
    // The smooth enlargement is the cleaned texture drawn larger and nothing else: it has its
    // colours and brightness already, and putting back what its texels lack of the original's
    // sharpness would only lay a faint grid of ripples over it.
    (up.make(level0, kind, wrap, Make::Smooth), Made::Smooth)
}

/// Whether the texture's mip levels are painted, as the game finds out.
pub fn painted_levels(t: &GameTexture) -> bool {
    let mut rgba = Vec::new();
    for level in 0..t.levels.max(1) {
        rgba.extend_from_slice(&upscale::decode_level(t, level).pixels);
    }
    sb4_gx::texture::PaintedMips::of(&rgba, t.width, t.height, t.levels.max(1)).any()
}

/// The HD mip chain and how its largest level was made, or None with [`Made::Same`] when the
/// copy would show nothing new and the game keeps the original. Level 0 is the upscaled
/// largest level (see [`top_level`]) and level 1 halves it. From the original's size down the
/// levels are the original's own, so
/// surfaces drawn no larger than the console drew them look as they did: each halves the one
/// before, except where the game's level was drawn by hand, which is kept.
/// The chain has two levels more than the original at the top, and below the original's
/// smallest level it goes on down to one texel: the game samples no further than its own
/// levels, but the VR theater's room draws its scenery far smaller than the console ever did,
/// and without smaller levels a sky's stars sparkle as the head moves.
///
/// A texture whose levels are painted gets a second chain as well: a copy of each level.
pub fn hd_levels(t: &GameTexture, uses: &[String], level0: &Rgba, up: &Upscaler, how: upscale::Make) -> (Option<Chains>, Made) {
    let wrap = (t.wrap_s, t.wrap_t);
    let kind = upscale::kind_of(t, uses, level0);
    let (top, made) = top_level(level0, kind, wrap, up, how);
    if same_picture(level0, &top, wrap) {
        return (None, Made::Same);
    }
    // Each level of a texture with painted levels shows something of its own, and the game
    // picks among them as the console does: for that, a second chain with a copy of each,
    // made the way the largest came out (see `sb4_hd::painted_key`).
    // (Made only with `SB4_PAINTED_HD` set, as the game asks for them only then: one of these
    // copies still draws wrong.)
    let painted = (painted_copies() && painted_levels(t)).then(|| {
        let mut levels = vec![top.clone()];
        for j in 1..t.levels {
            levels.push(top_level(&upscale::decode_level(t, j), kind, wrap, up, made.how()).0);
        }
        levels
    });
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
    (Some(Chains { usual: levels, painted }), made)
}

/// The mip chains of a texture's copies (see [`hd_levels`]).
pub struct Chains {
    /// Two levels more than the game's at the top, the game's own from there, down to one texel.
    pub usual: Vec<Rgba>,
    /// For a texture with painted levels: a copy of each of the game's levels.
    pub painted: Option<Vec<Rgba>>,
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
            if name.ends_with(".dds") || name.ends_with(".dds.tmp") || name.ends_with(".original") || name == sb4_hd::MANIFEST || name == MADE {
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
    /// The copy for painted mip levels, when one is made: written first, under its own key
    /// (see `sb4_hd::painted_key`), so the usual copy, which marks the texture done, is never
    /// there without it.
    painted: Option<Vec<Rgba>>,
}

#[derive(Default)]
pub struct Summary {
    /// Copies made now, of which `gentle` and `smooth` came out that way (see [`Made`]).
    pub written: usize,
    pub gentle: usize,
    pub smooth: usize,
    /// Copies made again, gentler, to be like the others of their group (see [`group_of`]).
    pub alike: usize,
    /// Textures made again because the list asks for them another way than when the pack
    /// made them (counted in the others too).
    pub changed: usize,
    /// Copies kept from an earlier run of this build.
    pub kept: usize,
    /// Textures of one colour: nothing to copy.
    pub skipped: usize,
    /// Textures left as they are: their copy would show nothing new, or the game reads their
    /// texels as numbers and the review's list says to leave them.
    pub left: usize,
}

fn minutes(seconds: f64) -> String {
    if seconds < 90.0 { format!("{seconds:.0} s") } else { format!("{:.0} min", seconds / 60.0) }
}

/// What `build.txt` holds for a pack built with this layout, model and fidelity pass; a pack
/// folder holding anything else starts over.
pub fn stamp(models: &Set) -> String {
    let mut text = format!("version = {}\nrecipe = {RECIPE}\n", sb4_hd::PACK_VERSION);
    for (role, m) in [("model", models.surface), ("drawn_model", models.drawn), ("alpha_model", models.alpha), ("agreeing_model", models.agreeing)] {
        text += &format!("{role} = \"{}\"\n{role}_sha256 = \"{}\"\n", m.id, m.sha256);
    }
    text += &format!("treatment = \"{:?}, gentle {}, same {SAME_PICTURE}\"\nfidelity = \"{}\"\n", upscale::TREATMENT, upscale::GENTLE, fidelity::settings());
    // A pack with copies for painted mip levels is another pack: built with the switch on, it
    // starts over, and so does going back.
    if painted_copies() {
        text += "painted = true\n";
    }
    text
}

/// Whether copies for painted mip levels are made too (see [`hd_levels`]): only with
/// `SB4_PAINTED_HD` set, as the game asks for them only then.
pub fn painted_copies() -> bool {
    std::env::var_os("SB4_PAINTED_HD").is_some_and(|v| v != "0")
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

    // How many of the textures are in each group (see `group_of`).
    let mut groups: std::collections::HashMap<_, usize> = std::collections::HashMap::new();
    for f in found {
        *groups.entry(group_of(&f.texture)).or_default() += 1;
    }
    // What the list asks for each; what the pack made another way is made again.
    let asked = asked(found, &crate::reviewed::action);
    let mut summary = Summary { changed: forget_changed(found, pack, &asked)?, ..Summary::default() };

    // What is left to do.
    let mut todo = Vec::new();
    for f in found {
        if file_for(pack, f.key).is_file() {
            summary.kept += 1;
        } else if left_out_marker(pack, f.key).is_file() {
            summary.left += 1;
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
                    let copies = job.painted.iter().map(|levels| (sb4_hd::painted_key(job.key), levels)).chain([(job.key, &job.levels)]);
                    for (key, levels) in copies {
                        let path = file_for(&pack, key);
                        if let Err(e) = write_atomically(&path, &dds::write(&encode(levels))) {
                            failure.lock().unwrap().get_or_insert(format!("{}: {e}", path.display()));
                            break;
                        }
                    }
                }
            })
        })
        .collect();

    let started = Instant::now();
    let mut last_report = Instant::now();
    let mut texels_done = 0u64;
    // How each copy came to be made, added to `made.txt` in the pack as it is made (a build
    // stopped half-way keeps what it found out): the groups are made alike by it.
    let made_path = pack.join(MADE);
    let mut made_log = std::fs::OpenOptions::new().create(true).append(true).open(&made_path).map_err(|e| format!("{}: {e}", made_path.display()))?;
    for (i, f) in todo.iter().enumerate() {
        if let Some(e) = failure.lock().unwrap().clone() {
            drop(sender);
            return Err(e);
        }
        let t = &f.texture;
        let level0 = upscale::decode_level(t, 0);
        let word = asked[&f.key];
        let mut record = |made: Made| {
            use std::io::Write;
            writeln!(made_log, "{:016x} {made:?} {word:?}", f.key).map_err(|e| format!("{}: {e}", made_path.display()))
        };
        if !worth_upscaling(t, &level0) {
            summary.skipped += 1;
        } else {
            // (None: the game reads its texels as numbers, and it keeps the original.)
            match word.how().map(|how| hd_levels(t, &f.uses, &level0, up, how)) {
                Some((Some(chains), made)) => {
                    sender.send(Job { key: f.key, levels: chains.usual, painted: chains.painted }).map_err(|_| "the compression threads stopped")?;
                    summary.written += 1;
                    summary.gentle += usize::from(made == Made::Gentle);
                    summary.smooth += usize::from(made == Made::Smooth);
                    record(made)?;
                }
                _ => {
                    let marker = left_out_marker(pack, f.key);
                    std::fs::write(&marker, b"").map_err(|e| format!("{}: {e}", marker.display()))?;
                    summary.left += 1;
                    record(Made::Same)?;
                }
            }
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
    drop(made_log);
    // Until every group agrees: a copy made again gentle can come out smooth (the check
    // turned the gentle one down too), and the rest of its group then follows it.
    for _ in 0..4 {
        let again = make_groups_alike(found, &groups, &asked, up, pack)?;
        summary.alike += again;
        if again == 0 {
            break;
        }
    }
    if let Some(e) = failure.lock().unwrap().clone() {
        return Err(e);
    }
    let manifest = sb4_hd::Manifest {
        version: sb4_hd::PACK_VERSION,
        model: models.label(),
        // (Counted from the folder: making a group alike can leave one of it without a copy.)
        textures: found.iter().filter(|f| file_for(pack, f.key).is_file()).count(),
    };
    std::fs::write(pack.join(sb4_hd::MANIFEST), manifest.to_text()).map_err(|e| e.to_string())?;
    Ok(summary)
}

/// Makes again, the group's gentlest way, the copies of a group (see [`group_of`]) that came out
/// another way than others of it: the check turned one frame's copy down and not the next's.
/// How many were made again: one pass, and a copy made again can itself come out gentler than
/// asked, so the build repeats it until none is.
fn make_groups_alike(
    found: &[Found],
    groups: &std::collections::HashMap<(String, String, u32, u32, u32), usize>,
    asked: &std::collections::HashMap<u64, Asked>,
    up: &Upscaler,
    pack: &Path,
) -> Result<usize, String> {
    let made: std::collections::HashMap<u64, Made> = read_made(pack).into_iter().map(|(key, (made, _))| (key, made)).collect();
    let mut gentlest: std::collections::HashMap<_, Made> = std::collections::HashMap::new();
    for f in found {
        if let (Some(&m), true) = (made.get(&f.key).filter(|m| **m != Made::Same), file_for(pack, f.key).is_file()) {
            let entry = gentlest.entry(group_of(&f.texture)).or_insert(m);
            *entry = (*entry).max(m);
        }
    }
    let mut again = 0;
    let mut log = String::new();
    for f in found {
        let group = group_of(&f.texture);
        let (Some(&mine), Some(&theirs)) = (made.get(&f.key), gentlest.get(&group)) else { continue };
        if groups[&group] < 2 || mine >= theirs || !file_for(pack, f.key).is_file() {
            continue;
        }
        let level0 = upscale::decode_level(&f.texture, 0);
        let (levels, now) = hd_levels(&f.texture, &f.uses, &level0, up, theirs.how());
        let path = file_for(pack, f.key);
        let painted = file_for(pack, sb4_hd::painted_key(f.key));
        match levels {
            Some(chains) => {
                if let Some(levels) = chains.painted {
                    write_atomically(&painted, &dds::write(&encode(&levels))).map_err(|e| format!("{}: {e}", painted.display()))?;
                }
                write_atomically(&path, &dds::write(&encode(&chains.usual))).map_err(|e| format!("{}: {e}", path.display()))?
            }
            None => {
                let _ = std::fs::remove_file(&painted);
                std::fs::remove_file(&path).map_err(|e| format!("{}: {e}", path.display()))?;
                let marker = left_out_marker(pack, f.key);
                std::fs::write(&marker, b"").map_err(|e| format!("{}: {e}", marker.display()))?;
            }
        }
        log += &format!("{:016x} {now:?} {:?}\n", f.key, asked.get(&f.key).copied().unwrap_or(Asked::Network));
        again += 1;
    }
    if !log.is_empty() {
        use std::io::Write;
        let path = pack.join(MADE);
        let mut file = std::fs::OpenOptions::new().append(true).open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        file.write_all(log.as_bytes()).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(again)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_of_one_animation_are_a_group() {
        let texture = |source: &str, name: &str, width: u32| GameTexture {
            source: source.into(),
            name: name.into(),
            format: 1,
            width,
            height: 32,
            levels: 1,
            wrap_s: sb4_assets::textures::Wrap::Clamp,
            wrap_t: sb4_assets::textures::Wrap::Clamp,
            data: Vec::new(),
            palette: None,
        };
        let a = group_of(&texture("ObjectData/Sea.arc:Sea.bdl", "Wave00", 32));
        assert_eq!(a, group_of(&texture("ObjectData/Sea.arc:Sea.bdl", "Wave13", 32)));
        assert_eq!(group_of(&texture("Font.arc:Menu.brfnt", "Menu.brfnt#0", 32)), group_of(&texture("Font.arc:Menu.brfnt", "Menu.brfnt#12", 32)));
        assert_eq!(group_of(&texture("Eye.arc:Eye.bdl", "Eye.1", 32)), group_of(&texture("Eye.arc:Eye.bdl", "Eye.2", 32)));
        let steam = group_of(&texture("Effect.arc:Particles.jpc", "mr_steam03_ia", 32));
        assert_eq!(steam, group_of(&texture("Effect.arc:Particles.jpc", "mr_steam04_ia", 32)));
        assert_ne!(steam, group_of(&texture("Effect.arc:Particles.jpc", "mr_steam03_i", 32)));
        assert_ne!(steam, group_of(&texture("Effect.arc:Particles.jpc", "mr_smoke03_ia", 32)));
        // Another file, another size or another name is another group.
        assert_ne!(a, group_of(&texture("ObjectData/Lake.arc:Lake.bdl", "Wave00", 32)));
        assert_ne!(a, group_of(&texture("ObjectData/Sea.arc:Sea.bdl", "Wave00", 64)));
        assert_ne!(a, group_of(&texture("ObjectData/Sea.arc:Sea.bdl", "Foam00", 32)));
    }

    fn found(key: u64, name: &str) -> Found {
        let texture = GameTexture {
            source: "ParticleData/Effect.arc:Particles.jpc".into(),
            name: name.into(),
            format: 1,
            width: 32,
            height: 32,
            levels: 1,
            wrap_s: sb4_assets::textures::Wrap::Clamp,
            wrap_t: sb4_assets::textures::Wrap::Clamp,
            data: Vec::new(),
            palette: None,
        };
        Found { key, texture, uses: Vec::new() }
    }

    #[test]
    fn a_changed_list_entry_has_its_texture_made_again_and_no_other() {
        use crate::reviewed::Action;
        let pack = std::env::temp_dir().join(format!("sb4-hd-pack-list-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pack);
        std::fs::create_dir_all(&pack).unwrap();
        // Two frames of one animation, a texture by itself and one left as it is.
        let textures = [found(1, "mr_steam00_ia"), found(2, "mr_steam01_ia"), found(3, "mr_glow_i"), found(4, "mr_ind_wave_i")];
        for key in [1, 2, 3] {
            std::fs::write(file_for(&pack, key), b"copy").unwrap();
        }
        std::fs::write(file_for(&pack, sb4_hd::painted_key(3)), b"copy").unwrap();
        std::fs::write(left_out_marker(&pack, 4), b"").unwrap();
        std::fs::write(
            pack.join(MADE),
            "0000000000000001 Network Network\n0000000000000002 Network Network\n0000000000000003 Gentle Gentle\n0000000000000004 Same Leave\n",
        )
        .unwrap();
        let then = |key: u64| match key {
            3 => Some(Action::Gentle),
            4 => Some(Action::Leave),
            _ => None,
        };
        // The list as the pack was made with: nothing to do.
        assert!(changed(&textures, &pack, &asked(&textures, &then)).is_empty());
        // One frame listed smooth: both frames of the animation, and nothing else.
        let now = |key: u64| if key == 2 { Some(Action::Smooth) } else { then(key) };
        let words = asked(&textures, &now);
        assert_eq!((words[&1], words[&2], words[&3], words[&4]), (Asked::Smooth, Asked::Smooth, Asked::Gentle, Asked::Leave));
        assert_eq!(changed(&textures, &pack, &words), [1, 2]);
        // An entry taken off the list, and a texture no longer left: those two.
        let fewer = |_: u64| None;
        let words = asked(&textures, &fewer);
        assert_eq!(changed(&textures, &pack, &words), [3, 4]);
        // They are taken out of the pack, their painted copy and marker with them.
        assert_eq!(forget_changed(&textures, &pack, &words), Ok(2));
        assert!(!file_for(&pack, 3).exists() && !file_for(&pack, sb4_hd::painted_key(3)).exists() && !left_out_marker(&pack, 4).exists());
        assert!(file_for(&pack, 1).exists() && file_for(&pack, 2).exists());
        assert!(changed(&textures, &pack, &words).is_empty(), "nothing left of them to make again twice");

        // A pack from before the list's word was recorded: only what cannot have come from it.
        for key in [1, 2, 3] {
            std::fs::write(file_for(&pack, key), b"copy").unwrap();
        }
        std::fs::write(pack.join(MADE), "0000000000000001 Network\n0000000000000002 Smooth\n0000000000000003 Gentle\n").unwrap();
        // Nothing listed: a gentle or smooth copy may have come out so by itself.
        assert!(changed(&textures, &pack, &asked(&textures, &fewer)).is_empty());
        // The animation listed gentle: its frame the networks drew unheld; the smooth one will do.
        let gentle = |key: u64| (key == 1).then_some(Action::Gentle);
        assert_eq!(changed(&textures, &pack, &asked(&textures, &gentle)), [1]);
        // The lone one listed smooth, and then to be left.
        let smooth = |key: u64| (key == 3).then_some(Action::Smooth);
        assert_eq!(changed(&textures, &pack, &asked(&textures, &smooth)), [3]);
        let leave = |key: u64| (key == 3).then_some(Action::Leave);
        assert_eq!(changed(&textures, &pack, &asked(&textures, &leave)), [3]);
        let _ = std::fs::remove_dir_all(&pack);
    }

    /// What decides how a copy comes out and is not written into a pack's `build.txt`: a
    /// change to any of it reaches a finished pack only with a new recipe.
    #[test]
    fn what_the_stamp_does_not_name_changes_only_with_the_recipe() {
        let now = (
            RECIPE,
            fidelity::flat_settings(),
            crate::clean::EDGE,
            crate::clean::LINE,
            crate::clean::NOISE,
            upscale::MOST_DITHER,
            ARBITRARY_MIP,
        );
        let recipe_7 = (7, ((4.0, 16.0), 0.03), (12.0 / 255.0, 32.0 / 255.0), (0.45, 0.8), 0.09, 24.0 / 255.0, 6.0);
        assert_eq!(now, recipe_7, "raise pack::RECIPE with these, and this test's values with it");
    }

    #[test]
    fn how_copies_were_made_is_read_back_last_word_first() {
        let pack = std::env::temp_dir().join(format!("sb4-hd-pack-made-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pack);
        std::fs::create_dir_all(&pack).unwrap();
        std::fs::write(pack.join(MADE), "0000000000000001 Network\n00000000000000ff Gentle Gentle\n0000000000000001 Smooth Network\nnot a line\n0000000000000002 Unknown\n").unwrap();
        let made = read_made(&pack);
        assert_eq!(made.len(), 2);
        assert_eq!((made[&1], made[&0xff]), ((Made::Smooth, Some(Asked::Network)), (Made::Gentle, Some(Asked::Gentle))));
        assert!(Made::Network < Made::Gentle && Made::Gentle < Made::Smooth);
        let _ = std::fs::remove_dir_all(&pack);
    }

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

    fn models() -> Set {
        let find = |id| crate::models::find(id).unwrap();
        Set {
            surface: find(crate::models::DEFAULT),
            drawn: find(crate::models::DEFAULT_DRAWN),
            alpha: find(crate::models::DEFAULT_ALPHA),
            agreeing: find(crate::models::DEFAULT_AGREEING),
        }
    }

    #[test]
    fn a_pack_built_another_way_starts_over() {
        let pack = std::env::temp_dir().join(format!("sb4-hd-pack-over-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pack);
        std::fs::create_dir_all(&pack).unwrap();
        let stamp = stamp(&models());
        assert!(stamp.contains("recipe = 7\n") && stamp.contains("agreeing_model = "), "{stamp}");
        // A recipe 6 pack: copies, markers, its list of how they were made and its manifest go.
        let older = stamp.replacen("recipe = 7\n", "recipe = 6\n", 1);
        for name in ["0000000000000001.dds", "0000000000000002.original", MADE, sb4_hd::MANIFEST] {
            std::fs::write(pack.join(name), b"x").unwrap();
        }
        std::fs::write(pack.join("notes.txt"), b"mine").unwrap();
        std::fs::write(pack.join(STAMP), &older).unwrap();
        prepare(&pack, &stamp).unwrap();
        let left: Vec<String> = std::fs::read_dir(&pack).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        assert_eq!(left.len(), 2, "{left:?}");
        assert_eq!(std::fs::read_to_string(pack.join(STAMP)).unwrap(), stamp);
        assert!(pack.join("notes.txt").exists(), "what is not the pack's stays");
        // Built this way: nothing is touched.
        std::fs::write(pack.join("0000000000000001.dds"), b"x").unwrap();
        prepare(&pack, &stamp).unwrap();
        assert!(pack.join("0000000000000001.dds").exists());
        let _ = std::fs::remove_dir_all(&pack);
    }

    #[test]
    fn a_copy_that_shows_nothing_new_is_the_same_picture() {
        use sb4_assets::textures::Wrap;
        let wrap = (Wrap::Clamp, Wrap::Clamp);
        // A ramp across: drawn larger it is the same ramp, to within a 255th or two.
        let ramp = Rgba { width: 8, height: 2, pixels: (0..16).flat_map(|i| [(i % 8 * 30) as u8, 0, 0, 255]).collect() };
        let plain = upscale::bilinear(&ramp, 4, wrap);
        assert!(same_picture(&ramp, &plain, wrap));
        let mut nudged = plain.clone();
        nudged.pixels[40] = nudged.pixels[40].saturating_add(SAME_PICTURE);
        assert!(same_picture(&ramp, &nudged, wrap));
        // A sharper edge somewhere is a new picture.
        let mut sharper = plain.clone();
        sharper.pixels[40] = sharper.pixels[40].saturating_add(SAME_PICTURE + 1);
        assert!(!same_picture(&ramp, &sharper, wrap));
        assert!(!same_picture(&ramp, &ramp, wrap), "not four times the size");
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
