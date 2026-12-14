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
const STAMP: &str = sb4_hd::BUILD_STAMP;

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
    /// No copy: the review's list says to leave it.
    Left,
}

impl Made {
    fn parse(word: &str) -> Option<Made> {
        [Made::Network, Made::Gentle, Made::Smooth, Made::Same, Made::Left].into_iter().find(|m| format!("{m:?}") == word)
    }

    /// The way to make a copy that comes out like this one.
    fn how(self) -> upscale::Make {
        match self {
            Made::Network => upscale::Make::Network,
            Made::Gentle => upscale::Make::Gentle,
            Made::Smooth | Made::Same | Made::Left => upscale::Make::Smooth,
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

/// How the copies in a pack folder came to be made, as its `made.txt` says (the last word on
/// a texture counts).
pub fn read_made(pack: &Path) -> std::collections::HashMap<u64, Made> {
    std::fs::read_to_string(pack.join(MADE))
        .unwrap_or_default()
        .lines()
        .filter_map(|line| {
            let (key, made) = line.split_once(' ')?;
            Some((u64::from_str_radix(key, 16).ok()?, Made::parse(made.trim())?))
        })
        .collect()
}

/// How the review's list says each texture's copy is to be made: the way, or `None` for a
/// texture it says to leave. The list's word on any texture of a group goes for all of it (the
/// gentlest of them); a texture it does not name is made by the networks.
pub fn ways(found: &[Found], action: impl Fn(u64) -> Option<crate::reviewed::Action>) -> std::collections::HashMap<u64, Option<upscale::Make>> {
    use crate::reviewed::Action;
    let mut groups: std::collections::HashMap<_, upscale::Make> = std::collections::HashMap::new();
    for f in found {
        let listed = match action(f.key) {
            Some(Action::Gentle) => upscale::Make::Gentle,
            Some(Action::Smooth) => upscale::Make::Smooth,
            _ => continue,
        };
        let way = groups.entry(group_of(&f.texture)).or_insert(listed);
        if listed == upscale::Make::Smooth {
            *way = listed;
        }
    }
    found
        .iter()
        .map(|f| (f.key, (action(f.key) != Some(Action::Leave)).then(|| groups.get(&group_of(&f.texture)).copied().unwrap_or(upscale::Make::Network))))
        .collect()
}

/// What a texture's copy needs for the list's word on it to hold (see [`stale`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fix {
    /// The list says to leave it, and it has a copy: the game is to keep the original.
    Leave,
    /// Its copy was made less gently than the list says, or it was left and the list now says
    /// to make it: made again.
    Again,
}

/// The textures whose copy in `pack` was made another way than the list says now (see [`ways`]),
/// as `made.txt` records how each was made. A copy made more gently than listed stays: the
/// check may have made it so, and making it again would only end the same way. A texture the
/// list does not name stays as it is, whatever came of it. A copy with no entry in `made.txt` is
/// taken to be made as asked unless the list names it.
pub fn stale(found: &[Found], pack: &Path) -> Vec<(u64, Fix)> {
    let made = read_made(pack);
    let ways = ways(found, crate::reviewed::action);
    found.iter().filter_map(|f| Some((f.key, stale_one(f.key, ways[&f.key], &made, pack)?))).collect()
}

fn stale_one(key: u64, way: Option<upscale::Make>, made: &std::collections::HashMap<u64, Made>, pack: &Path) -> Option<Fix> {
    let (copy, left) = (file_for(pack, key).is_file(), left_out_marker(pack, key).is_file());
    let Some(way) = way else { return copy.then_some(Fix::Leave) };
    let wanted = match way {
        upscale::Make::Network => Made::Network,
        upscale::Make::Gentle => Made::Gentle,
        upscale::Make::Smooth => Made::Smooth,
    };
    let listed = way != upscale::Make::Network;
    let again = match (copy, left, made.get(&key)) {
        (true, _, Some(&m)) => m < wanted,
        (true, _, None) => listed,
        // No copy: left on purpose (the entry then is that of the copy it had), or the copy
        // would show nothing new (the entry says so).
        (false, true, Some(&m)) => m != Made::Same,
        (false, true, None) => listed,
        (false, false, _) => false,
    };
    again.then_some(Fix::Again)
}

/// Puts what `changes` (see [`stale`]) says into the folder, so that the build makes again
/// what it finds without a copy or a marker. Each step leaves a folder the next run still
/// finds the work to do in.
fn fix(pack: &Path, changes: &[(u64, Fix)]) -> Result<(), String> {
    let remove = |path: PathBuf| match std::fs::remove_file(&path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("{}: {e}", path.display())),
        _ => Ok(()),
    };
    for &(key, how) in changes {
        let marker = left_out_marker(pack, key);
        if how == Fix::Leave {
            std::fs::write(&marker, b"").map_err(|e| format!("{}: {e}", marker.display()))?;
        }
        remove(file_for(pack, sb4_hd::painted_key(key)))?;
        remove(file_for(pack, key))?;
        if how == Fix::Again {
            remove(marker)?;
        }
    }
    Ok(())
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
    let painted = (std::env::var_os("SB4_PAINTED_HD").is_some_and(|v| v != "0") && painted_levels(t)).then(|| {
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

/// Takes the lock for building the pack at `pack`, so that two builds do not write over each
/// other's files. It is a file beside the pack folder (`pack.lock`), not in it: a folder with a
/// file open in it cannot be renamed, and the finished pack is renamed into place (see [`place`]).
/// The file stays there; a lock lasts as long as the program that holds it, so a build that is
/// killed leaves none behind. Fails at once, saying so, when another build holds it. The lock
/// goes when the file is dropped.
pub fn lock(pack: &Path) -> Result<std::fs::File, String> {
    let path = sb4_hd::sibling(pack, "lock");
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    let file = std::fs::OpenOptions::new().create(true).write(true).truncate(false).open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(std::fs::TryLockError::WouldBlock) => {
            Err(format!("another build of the HD texture pack is at work in {}; wait until it is done, or stop it, and try again", pack.display()))
        }
        Err(std::fs::TryLockError::Error(e)) => Err(format!("{}: {e}", path.display())),
    }
}

/// Where the pack is to be built. A finished pack is left as it is while a pack built another
/// way (other recipe, layout, models or fidelity) is made beside it, in `<pack>.next`; one built
/// the same way is added to in place. With no finished pack the build is in `pack`.
pub fn place(pack: &Path, stamp: &str) -> PathBuf {
    let built = std::fs::read_to_string(pack.join(STAMP)).unwrap_or_default();
    if sb4_hd::is_complete(pack) && built != stamp { sb4_hd::sibling(pack, "next") } else { pack.to_path_buf() }
}

/// Where the finished pack is moved to while the new one takes its place.
fn old_dir(pack: &Path) -> PathBuf {
    sb4_hd::sibling(pack, "old")
}

/// Puts a finished `<pack>.next` in the place of `pack`, and finishes or repairs what a build
/// that was killed in the middle of that left. Returns what is in the way when the new pack must
/// wait: a running game or launcher with a file of the old one open refuses the rename, and the
/// next build tries again before anything else, without making anything again.
/// The steps are: `pack` becomes `<pack>.old`, `<pack>.next` becomes `pack`, `<pack>.old` is
/// deleted. Cut off after the first, `pack` is missing and the old pack and the finished new one
/// are both there: this puts the new one in place. Cut off after the second, `pack` is the new
/// one and the old one is deleted. The old pack is not deleted before the new one is in place.
pub fn settle(pack: &Path) -> Result<Option<String>, String> {
    settle_with(pack, &|from, to| std::fs::rename(from, to))
}

fn settle_with(pack: &Path, rename: &dyn Fn(&Path, &Path) -> std::io::Result<()>) -> Result<Option<String>, String> {
    let (next, old) = (sb4_hd::sibling(pack, "next"), old_dir(pack));
    let next_done = sb4_hd::is_complete(&next);
    if !pack.exists() && old.exists() && !next_done {
        rename(&old, pack).map_err(|e| format!("{}: {e}", old.display()))?;
    }
    if next_done {
        return swap_with(pack, rename);
    }
    if pack.exists() && old.exists() {
        // What is left of the old pack after a swap.
        if let Err(e) = std::fs::remove_dir_all(&old) {
            eprintln!("[hd-pack] could not delete {}: {e}; the next build will", old.display());
        }
    }
    Ok(None)
}

fn swap_with(pack: &Path, rename: &dyn Fn(&Path, &Path) -> std::io::Result<()>) -> Result<Option<String>, String> {
    let (next, old) = (sb4_hd::sibling(pack, "next"), old_dir(pack));
    let waiting = |why: &dyn std::fmt::Display| {
        Ok(Some(format!(
            "the new HD texture pack is finished in {} but cannot take the place of {} yet ({why}); close the game and the launcher and build again, \
             which puts it in place without making anything again",
            next.display(),
            pack.display()
        )))
    };
    if pack.exists() {
        // Whatever is at `.old` while `pack` is there is left over from before.
        if old.exists() {
            if let Err(e) = std::fs::remove_dir_all(&old) {
                return waiting(&e);
            }
        }
        if let Err(e) = rename(pack, &old) {
            return waiting(&e);
        }
    }
    if let Err(e) = rename(&next, pack) {
        // The old one back; if that fails too, the next build finds it at `.old` and puts the new one in place.
        let _ = rename(&old, pack);
        return waiting(&e);
    }
    if old.exists() {
        if let Err(e) = std::fs::remove_dir_all(&old) {
            eprintln!("[hd-pack] could not delete {}: {e}; the next build will", old.display());
        }
    }
    Ok(None)
}

fn write_atomically(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("dds.tmp");
    // On a full disk, say: what was written of it would only take up more of it.
    std::fs::write(&tmp, bytes).and_then(|()| std::fs::rename(&tmp, path)).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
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
}

#[derive(Default)]
pub struct Summary {
    /// Copies made now, of which `gentle` and `smooth` came out that way (see [`Made`]).
    pub written: usize,
    pub gentle: usize,
    pub smooth: usize,
    /// Copies made again, gentler, to be like the others of their group (see [`group_of`]).
    pub alike: usize,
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
    text + &format!("treatment = \"{:?}, gentle {}, same {SAME_PICTURE}\"\nfidelity = \"{}\"\n", upscale::TREATMENT, upscale::GENTLE, fidelity::settings())
}

/// The layout version in a pack folder's `build.txt`, if any.
pub fn built_version(pack: &Path) -> Option<u32> {
    let text = std::fs::read_to_string(pack.join(STAMP)).ok()?;
    text.lines().find_map(|l| l.strip_prefix("version = ")?.trim().parse().ok())
}

/// Builds the pack in `pack` for every texture in `found`.
pub fn build(found: &[Found], up: &Upscaler, pack: &Path, models: &Set) -> Result<Summary, String> {
    let stamp = stamp(models);
    // (A folder built the same way keeps its manifest while more is made in it: one broken off
    // is shown all the same.)
    prepare(pack, &stamp)?;

    let ways = ways(found, crate::reviewed::action);
    let changes = stale(found, pack);
    if !changes.is_empty() {
        eprintln!("[hd-pack] {} copies were made another way than the review's list says now; making them again", changes.len());
        fix(pack, &changes)?;
    }

    // How many of the textures are in each group (see `group_of`).
    let mut groups: std::collections::HashMap<_, usize> = std::collections::HashMap::new();
    for f in found {
        *groups.entry(group_of(&f.texture)).or_default() += 1;
    }

    // What is left to do.
    let mut todo = Vec::new();
    let mut summary = Summary::default();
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
        if !worth_upscaling(t, &level0) {
            summary.skipped += 1;
        } else {
            // (None: the game reads its texels as numbers, and keeps the original.)
            match ways[&f.key].map(|how| hd_levels(t, &f.uses, &level0, up, how)) {
                Some((Some(chains), made)) => {
                    // (The painted copy first: the usual one marks the texture done.)
                    if let Some(levels) = chains.painted {
                        sender.send(Job { key: sb4_hd::painted_key(f.key), levels }).map_err(|_| "the compression threads stopped")?;
                    }
                    sender.send(Job { key: f.key, levels: chains.usual }).map_err(|_| "the compression threads stopped")?;
                    summary.written += 1;
                    summary.gentle += usize::from(made == Made::Gentle);
                    summary.smooth += usize::from(made == Made::Smooth);
                    {
                        use std::io::Write;
                        writeln!(made_log, "{:016x} {made:?}", f.key).map_err(|e| format!("{}: {e}", made_path.display()))?;
                    }
                }
                other => {
                    let marker = left_out_marker(pack, f.key);
                    std::fs::write(&marker, b"").map_err(|e| format!("{}: {e}", marker.display()))?;
                    summary.left += 1;
                    // Why it has none is recorded: one whose copy would show nothing new is not to
                    // be made again for ever, and one the list leaves is, once it is off the list.
                    let made = other.map_or(Made::Left, |(_, made)| made);
                    use std::io::Write;
                    writeln!(made_log, "{:016x} {made:?}", f.key).map_err(|e| format!("{}: {e}", made_path.display()))?;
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
    summary.alike = make_groups_alike(found, &groups, up, pack)?;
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
/// How many were made again.
fn make_groups_alike(found: &[Found], groups: &std::collections::HashMap<(String, String, u32, u32, u32), usize>, up: &Upscaler, pack: &Path) -> Result<usize, String> {
    let made = read_made(pack);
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
        log += &format!("{:016x} {now:?}\n", f.key);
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

    #[test]
    fn how_copies_were_made_is_read_back_last_word_first() {
        let pack = std::env::temp_dir().join(format!("sb4-hd-pack-made-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pack);
        std::fs::create_dir_all(&pack).unwrap();
        std::fs::write(pack.join(MADE), "0000000000000001 Network\n00000000000000ff Gentle\n0000000000000001 Smooth\nnot a line\n0000000000000002 Unknown\n").unwrap();
        let made = read_made(&pack);
        assert_eq!(made.len(), 2);
        assert_eq!((made[&1], made[&0xff]), (Made::Smooth, Made::Gentle));
        assert!(Made::Network < Made::Gentle && Made::Gentle < Made::Smooth);
        let _ = std::fs::remove_dir_all(&pack);
    }

    fn found(key: u64, name: &str) -> Found {
        let texture = GameTexture {
            source: "Sea.arc:Sea.bdl".into(),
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
    fn the_list_goes_for_a_whole_group_gentlest_last() {
        use crate::reviewed::Action;
        use upscale::Make;
        let found = [found(1, "Wave00"), found(2, "Wave01"), found(3, "Wave02"), found(4, "Foam"), found(5, "Pipe00"), found(6, "Pipe01")];
        let list = |key| match key {
            2 => Some(Action::Gentle),
            3 => Some(Action::Smooth),
            5 => Some(Action::Leave),
            6 => Some(Action::Gentle),
            _ => None,
        };
        let ways = ways(&found, list);
        assert_eq!([1, 2, 3].map(|k| ways[&k]), [Some(Make::Smooth); 3]);
        assert_eq!(ways[&4], Some(Make::Network));
        // One of a group left alone does not leave the others.
        assert_eq!((ways[&5], ways[&6]), (None, Some(Make::Gentle)));
    }

    #[test]
    fn a_change_of_the_list_reaches_the_copies_already_made() {
        use crate::reviewed::Action;
        let pack = std::env::temp_dir().join(format!("sb4-hd-pack-stale-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pack);
        std::fs::create_dir_all(&pack).unwrap();
        let (copy, marker) = (|k| file_for(&pack, k), |k| left_out_marker(&pack, k));
        // Each texture, how its copy or marker stands, and what the build is to do with it.
        let list = |key: u64| match key {
            1 | 9 => Some(Action::Leave),
            2 | 5 | 8 => Some(Action::Smooth),
            3 | 7 | 10 => Some(Action::Gentle),
            // 12 was left by the list and is off it now; 13 was and still is.
            13 => Some(Action::Leave),
            _ => None,
        };
        let textures: Vec<Found> = (1..=13).map(|k| found(k, &format!("T{k}x"))).collect();
        let made = "0000000000000002 Network\n0000000000000003 Smooth\n0000000000000004 Smooth\n0000000000000007 Same\n000000000000000a Gentle\n000000000000000b Gentle\n000000000000000c Left\n000000000000000d Left\n";
        std::fs::write(pack.join(MADE), made).unwrap();
        for k in [1, 2, 3, 4, 5, 6] {
            std::fs::write(copy(k), b"x").unwrap();
        }
        for k in [7, 8, 9, 10, 11, 12, 13] {
            std::fs::write(marker(k), b"").unwrap();
        }
        // The copy of 1 is no longer wanted; 2's was made less gently than listed, and so was 5's
        // (no entry); 3 and 4 came out smoother than listed or than the networks' way, and stay;
        // 6 was never listed and has no entry; 7 shows nothing new; 8 was left and is listed now;
        // 9 stays left; 10 was left after having a copy, and is listed again; 11, off the list,
        // was left after having a copy.
        let ways = ways(&textures, list);
        let changes = |pack: &Path| -> Vec<(u64, Fix)> {
            let made = read_made(pack);
            textures.iter().filter_map(|f| stale_one(f.key, ways[&f.key], &made, pack).map(|fix| (f.key, fix))).collect()
        };
        assert_eq!(changes(&pack), [(1, Fix::Leave), (2, Fix::Again), (5, Fix::Again), (8, Fix::Again), (10, Fix::Again), (11, Fix::Again), (12, Fix::Again)]);
        std::fs::write(file_for(&pack, sb4_hd::painted_key(1)), b"x").unwrap();
        fix(&pack, &changes(&pack)).unwrap();
        assert!(!copy(1).exists() && !file_for(&pack, sb4_hd::painted_key(1)).exists() && marker(1).exists(), "kept as the original");
        assert!(!copy(2).exists() && !marker(8).exists() && !marker(10).exists(), "to be made again, as if never made");
        assert!(copy(3).exists() && copy(4).exists() && marker(7).exists() && marker(9).exists(), "the rest is not touched");
        // Nothing is left to do: what was found is not found again.
        assert!(changes(&pack).is_empty(), "{:?}", changes(&pack));
        let _ = std::fs::remove_dir_all(&pack);
    }

    #[test]
    fn two_builds_in_one_folder_take_turns() {
        let pack = std::env::temp_dir().join(format!("sb4-hd-pack-lock-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pack);
        let first = lock(&pack).unwrap();
        let said = lock(&pack).unwrap_err();
        assert!(said.contains("another build") && said.contains("at work"), "{said}");
        drop(first);
        assert!(lock(&pack).is_ok(), "the lock is let go with the file");
        // The file is beside the pack folder, which can be renamed while it is held.
        let held = lock(&pack).unwrap();
        std::fs::create_dir_all(&pack).unwrap();
        let moved = sb4_hd::sibling(&pack, "old");
        std::fs::rename(&pack, &moved).unwrap();
        assert!(sb4_hd::sibling(&pack, "lock").is_file() && !moved.join("pack.lock").exists());
        drop(held);
        let _ = std::fs::remove_dir_all(&moved);
        let _ = std::fs::remove_file(sb4_hd::sibling(&pack, "lock"));
    }

    /// A pack folder: built as `stamp` says, finished or not, with one copy in it.
    fn pack_of(dir: &Path, stamp: &str, finished: bool) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join(STAMP), stamp).unwrap();
        std::fs::write(dir.join("0000000000000001.dds"), stamp).unwrap();
        if finished {
            std::fs::write(dir.join(sb4_hd::MANIFEST), sb4_hd::Manifest { version: sb4_hd::PACK_VERSION, model: stamp.into(), textures: 1 }.to_text()).unwrap();
        }
    }

    /// Which pack is in `dir`: the stamp it was built with, if it is.
    fn is(dir: &Path) -> Option<String> {
        std::fs::read_to_string(dir.join(STAMP)).ok()
    }

    fn hd_folder(name: &str) -> (PathBuf, PathBuf) {
        let root = std::env::temp_dir().join(format!("sb4-hd-pack-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let pack = root.join("pack");
        (root, pack)
    }

    #[test]
    fn a_pack_built_another_way_is_made_beside_the_finished_one() {
        let (root, pack) = hd_folder("place");
        assert_eq!(place(&pack, "A"), pack, "a first build is in the pack's own folder");
        pack_of(&pack, "A", false);
        assert_eq!(place(&pack, "B"), pack, "one broken off is finished in place");
        pack_of(&pack, "A", true);
        assert_eq!(place(&pack, "A"), pack, "built the same way: added to in place");
        assert_eq!(place(&pack, "B"), root.join("pack.next"));
        // In place, nothing is taken away: not the manifest either. Beside, a stamp that fits
        // is picked up and one that does not is cleared.
        prepare(&pack, "A").unwrap();
        assert!(sb4_hd::is_complete(&pack) && pack.join("0000000000000001.dds").exists());
        let next = root.join("pack.next");
        pack_of(&next, "B", false);
        prepare(&next, "B").unwrap();
        assert!(next.join("0000000000000001.dds").exists());
        prepare(&next, "C").unwrap();
        assert!(!next.join("0000000000000001.dds").exists() && is(&next).as_deref() == Some("C"));
        assert!(is(&pack).as_deref() == Some("A") && sb4_hd::is_complete(&pack), "the finished pack is not touched");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_finished_pack_takes_the_place_of_the_old_one() {
        let (root, pack) = hd_folder("swap");
        let (next, old) = (root.join("pack.next"), root.join("pack.old"));
        pack_of(&pack, "A", true);
        pack_of(&next, "B", false);
        assert_eq!(settle(&pack).unwrap(), None);
        assert_eq!((is(&pack).as_deref(), is(&next)), (Some("A"), Some("B".into())), "not finished: nothing happens");
        pack_of(&next, "B", true);
        assert_eq!(settle(&pack).unwrap(), None);
        assert!(is(&pack).as_deref() == Some("B") && sb4_hd::is_complete(&pack) && !next.exists() && !old.exists());
        assert_eq!(settle(&pack).unwrap(), None, "nothing left to do");

        // A rename refused (a game has a file of the old pack open): both stay, the new one finished.
        pack_of(&next, "C", true);
        let said = settle_with(&pack, &|from, to| if to.ends_with("pack.old") { Err(std::io::ErrorKind::PermissionDenied.into()) } else { std::fs::rename(from, to) }).unwrap().unwrap();
        assert!(said.contains("pack.next") && said.contains("without making anything again"), "{said}");
        assert!(is(&pack).as_deref() == Some("B") && sb4_hd::is_complete(&pack) && sb4_hd::is_complete(&next) && !old.exists());
        // The second rename refused after the first: the old pack goes back.
        let said = settle_with(&pack, &|from, to| if from.ends_with("pack.next") { Err(std::io::ErrorKind::PermissionDenied.into()) } else { std::fs::rename(from, to) }).unwrap();
        assert!(said.is_some() && is(&pack).as_deref() == Some("B") && sb4_hd::is_complete(&next) && !old.exists());
        // The next build does it first thing.
        assert_eq!(settle(&pack).unwrap(), None);
        assert!(is(&pack).as_deref() == Some("C") && !next.exists() && !old.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_swap_cut_off_anywhere_is_put_right_by_the_next_build() {
        // After the first rename: no pack, the old one at `.old`, the finished new one at `.next`.
        let (root, pack) = hd_folder("killed1");
        pack_of(&root.join("pack.old"), "A", true);
        pack_of(&root.join("pack.next"), "B", true);
        assert_eq!(settle(&pack).unwrap(), None);
        assert!(is(&pack).as_deref() == Some("B") && sb4_hd::is_complete(&pack) && !root.join("pack.old").exists() && !root.join("pack.next").exists());
        let _ = std::fs::remove_dir_all(&root);
        // After the second: the new pack in place, the old one still to delete (also half-deleted).
        let (root, pack) = hd_folder("killed2");
        pack_of(&pack, "B", true);
        pack_of(&root.join("pack.old"), "A", false);
        assert_eq!(settle(&pack).unwrap(), None);
        assert!(is(&pack).as_deref() == Some("B") && !root.join("pack.old").exists());
        let _ = std::fs::remove_dir_all(&root);
        // Cut off deleting the old one before the second rename was done cannot happen; but a
        // `.old` left beside a pack and a finished `.next` is cleared first.
        let (root, pack) = hd_folder("killed3");
        pack_of(&pack, "A", true);
        pack_of(&root.join("pack.old"), "Z", true);
        pack_of(&root.join("pack.next"), "B", true);
        assert_eq!(settle(&pack).unwrap(), None);
        assert!(is(&pack).as_deref() == Some("B") && !root.join("pack.old").exists() && !root.join("pack.next").exists());
        let _ = std::fs::remove_dir_all(&root);
        // No pack, the old one at `.old` and no finished new one: the old one goes back.
        let (root, pack) = hd_folder("killed4");
        pack_of(&root.join("pack.old"), "A", true);
        pack_of(&root.join("pack.next"), "B", false);
        assert_eq!(settle(&pack).unwrap(), None);
        assert!(is(&pack).as_deref() == Some("A") && sb4_hd::is_complete(&pack) && !root.join("pack.old").exists());
        assert!(is(&root.join("pack.next")).as_deref() == Some("B"), "the build in progress is kept");
        let _ = std::fs::remove_dir_all(&root);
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
