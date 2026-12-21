//! The Galaxy theme's pictures, read from the player's own extracted game at run time: the same
//! places `crates/look/src/assets.rs` takes the launcher's logo, backdrop and interface pieces
//! from (that crate pulls in egui, so its paths are repeated here, not linked). Nothing is
//! written here; the app saves what it gets in its own no-backup folder.

use std::path::{Path, PathBuf};

use sb4_formats::archive::Archive;
use sb4_formats::{Image, bti, gxtex, tpl};

mod logo;

/// Largest archive opened, as the launcher's own limit, so a stray stream is never read whole.
const MAX_ARCHIVE_BYTES: u64 = 48 << 20;
/// Largest side the app may ask for.
pub const MAX_SIDE_LIMIT: u32 = 2048;
/// Largest picture decoded, in pixels (the game has none near it).
const MAX_PIXELS: u64 = 4096 * 4096;

/// Language folders under `LocalizeData`, most preferred first (as the launcher's).
const PREFERRED_LANGUAGES: [&str; 3] = ["UsEnglish", "EuEnglish", "English"];
/// Folders the top of an extracted game has; two of them tell the `files` folder.
const KNOWN_FOLDERS: [&str; 4] = ["AudioRes", "LayoutData", "ObjectData", "StageData"];

/// One picture the theme uses, by the name the app asks for it with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Piece {
    Logo,
    Backdrop,
    StarPointer,
    StarIcon,
    Ship,
}

impl Piece {
    pub fn from_name(name: &str) -> Option<Piece> {
        Some(match name {
            "logo" => Piece::Logo,
            "backdrop" => Piece::Backdrop,
            "star_pointer" => Piece::StarPointer,
            "star_icon" => Piece::StarIcon,
            "ship" => Piece::Ship,
            _ => return None,
        })
    }

    /// Archive under `files/`, file inside it, and picture index. None for the logo, which is
    /// searched for (see [`logo`]).
    fn place(self) -> Option<(&'static str, &'static str, usize)> {
        Some(match self {
            Piece::Logo => return None,
            Piece::Backdrop => ("ObjectData/GalaxySky.arc", "GalaxySky.bdl", 0),
            Piece::StarPointer => ("LayoutData/DPDPointer.arc", "timg/HandPointerStarP.tpl", 0),
            Piece::StarIcon => ("LayoutData/StarCounter.arc", "timg/ImIconStar.tpl", 0),
            Piece::Ship => ("ObjectData/StaffRollDecorateFaceShip.arc", "StaffRollDecorateFaceShip.bdl", 1),
        })
    }
}

/// A picture ready to save: 8-bit RGBA, not premultiplied, rows top to bottom.
#[derive(Clone, Debug, PartialEq)]
pub struct Art {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// `piece` from the game extracted in `extracted`, no side longer than `max_side`. `Ok(None)`
/// when the game has no such picture (or it can't be read); `Err` for a request that is wrong.
pub fn extract(extracted: &Path, piece: &str, max_side: u32) -> Result<Option<Art>, String> {
    let piece = Piece::from_name(piece).ok_or_else(|| format!("no theme piece named {piece}"))?;
    if max_side == 0 || max_side > MAX_SIDE_LIMIT {
        return Err(format!("{max_side} is not a side from 1 to {MAX_SIDE_LIMIT}"));
    }
    let Some(files) = files_dir(extracted) else {
        return Ok(None);
    };
    let image = match piece.place() {
        Some((archive, inner, index)) => picture(&files, archive, inner, index).map(as_mask),
        None => logo::find(&files, max_side),
    };
    Ok(image.and_then(|image| fit(image, max_side)))
}

/// The game's `files` folder: under `extracted`, under its `DATA` (Dolphin), or `extracted` itself.
fn files_dir(extracted: &Path) -> Option<PathBuf> {
    let looks_like_files = |d: &Path| KNOWN_FOLDERS.iter().filter(|f| d.join(f).is_dir()).count() >= 2;
    [extracted.join("files"), extracted.join("DATA").join("files"), extracted.to_path_buf()]
        .into_iter()
        .find(|d| looks_like_files(d))
}

/// The language folders under `LocalizeData`, most preferred first, then the rest by name.
fn languages(files: &Path) -> Vec<String> {
    let mut out = names_in(&files.join("LocalizeData"), true);
    out.sort_by_key(|lang| {
        let rank = PREFERRED_LANGUAGES.iter().position(|p| p == lang).unwrap_or(PREFERRED_LANGUAGES.len());
        (rank, lang.to_ascii_lowercase())
    });
    out
}

/// File or folder names directly in `dir`, sorted ignoring case.
fn names_in(dir: &Path, folders: bool) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir() == folders))
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    out.sort_by_key(|n| n.to_ascii_lowercase());
    out
}

fn open_archive(files: &Path, rel: &str) -> Option<Archive> {
    let path = files.join(rel);
    if std::fs::metadata(&path).ok()?.len() > MAX_ARCHIVE_BYTES {
        return None;
    }
    Archive::open(std::fs::read(&path).ok()?)
}

/// Every whole picture in one file of an archive, by its type (as the launcher's).
fn decode_pictures(bytes: &[u8], name: &str) -> Vec<Image> {
    let lower = name.to_ascii_lowercase();
    let pictures = if lower.ends_with(".tpl") {
        tpl::decode(bytes, name)
    } else if lower.ends_with(".bti") {
        bti::decode(bytes, name).into_iter().collect()
    } else if lower.ends_with(".bdl") || lower.ends_with(".bmd") {
        bti::decode_model_textures(bytes, name)
    } else {
        Vec::new()
    };
    pictures.into_iter().filter(is_whole).collect()
}

fn picture(files: &Path, archive: &str, inner: &str, index: usize) -> Option<Image> {
    let archive = open_archive(files, archive)?;
    let file = archive.find_suffix(inner)?;
    decode_pictures(archive.bytes(file), file.name()).into_iter().nth(index)
}

fn is_whole(image: &Image) -> bool {
    let pixels = image.pixel_count();
    pixels > 0 && pixels <= MAX_PIXELS && image.rgba.len() as u64 == pixels * 4
}

/// A single-channel picture as white with that channel as opacity, as the launcher draws them.
fn as_mask(mut image: Image) -> Image {
    if matches!(image.format, gxtex::I4 | gxtex::I8) {
        for px in image.rgba.as_chunks_mut::<4>().0 {
            px[0] = 255;
            px[1] = 255;
            px[2] = 255;
        }
    }
    image
}

/// The picture shrunk so neither side is over `max_side`, each pixel the average of the ones it
/// covers (weighted by opacity, so transparent edges don't darken).
fn fit(image: Image, max_side: u32) -> Option<Art> {
    let (w, h) = (image.width, image.height);
    let longest = w.max(h);
    if longest <= max_side {
        return Some(Art { width: w, height: h, rgba: image.rgba });
    }
    let scaled = |side: u32| ((side as u64 * max_side as u64 + longest as u64 / 2) / longest as u64).max(1) as u32;
    let (nw, nh) = (scaled(w), scaled(h));
    let mut out = Vec::with_capacity(nw as usize * nh as usize * 4);
    for dy in 0..nh {
        let (y0, y1) = span(dy, nh, h);
        for dx in 0..nw {
            let (x0, x1) = span(dx, nw, w);
            let mut sum = [0u64; 4];
            for y in y0..y1 {
                let row = y as usize * w as usize;
                for x in x0..x1 {
                    let px = image.rgba.get((row + x as usize) * 4..(row + x as usize) * 4 + 4)?;
                    let a = px[3] as u64;
                    sum[0] += px[0] as u64 * a;
                    sum[1] += px[1] as u64 * a;
                    sum[2] += px[2] as u64 * a;
                    sum[3] += a;
                }
            }
            let count = ((x1 - x0) * (y1 - y0)) as u64;
            if sum[3] == 0 {
                out.extend_from_slice(&[0, 0, 0, 0]);
            } else {
                let color = |c: u64| ((c + sum[3] / 2) / sum[3]).min(255) as u8;
                out.extend_from_slice(&[color(sum[0]), color(sum[1]), color(sum[2]), ((sum[3] + count / 2) / count) as u8]);
            }
        }
    }
    Some(Art { width: nw, height: nh, rgba: out })
}

/// The source pixels `[from, to)` that target pixel `index` of `target` covers; never empty.
fn span(index: u32, target: u32, source: u32) -> (u32, u32) {
    let from = (index as u64 * source as u64 / target as u64) as u32;
    let to = (((index as u64 + 1) * source as u64 / target as u64) as u32).max(from + 1).min(source);
    (from, to)
}

/// `width` and `height` as big-endian u32s, then the RGBA bytes: what the app's bridge reads.
pub fn to_bytes(art: &Art) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + art.rgba.len());
    out.extend_from_slice(&art.width.to_be_bytes());
    out.extend_from_slice(&art.height.to_be_bytes());
    out.extend_from_slice(&art.rgba);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use sb4_formats::encode::{TextureSpec, model_build, rarc_build, tpl_build, yaz0_encode};

    /// A stand-in game made of flat test colors: nothing from the game.
    pub(super) fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("faceship-front-theme-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for folder in ["files/LayoutData", "files/ObjectData"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
        }
        std::fs::create_dir_all(dir.join("sys")).unwrap();
        dir
    }

    pub(super) fn flat(width: u32, height: u32, px: [u8; 4]) -> Vec<u8> {
        px.iter().copied().cycle().take((width * height * 4) as usize).collect()
    }

    pub(super) fn spec(width: u32, height: u32, format: u32, rgba: &[u8]) -> TextureSpec<'_> {
        TextureSpec { name: "t", width, height, format, rgba }
    }

    pub(super) fn put(dir: &Path, rel: &str, bytes: Vec<u8>) {
        let path = dir.join("files").join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    fn tpl_archive(dir: &Path, rel: &str, inner: &str, width: u32, height: u32, format: u32, px: [u8; 4]) {
        let rgba = flat(width, height, px);
        let tpl = tpl_build(&[spec(width, height, format, &rgba)]);
        put(dir, rel, yaz0_encode(&rarc_build("arc", &[(inner, tpl)])));
    }

    fn game(name: &str) -> PathBuf {
        let dir = scratch(name);
        tpl_archive(&dir, "LocalizeData/UsEnglish/LayoutData/TitleLogo.arc", "timg/Logo.tpl", 64, 32, gxtex::RGBA8, [200, 40, 40, 255]);
        tpl_archive(&dir, "LayoutData/DPDPointer.arc", "timg/HandPointerStarP.tpl", 32, 32, gxtex::RGBA8, [250, 220, 0, 255]);
        tpl_archive(&dir, "LayoutData/StarCounter.arc", "timg/ImIconStar.tpl", 16, 16, gxtex::I8, [128, 128, 128, 255]);
        let sky = flat(64, 64, [10, 20, 90, 255]);
        let other = flat(8, 8, [255, 255, 255, 255]);
        let sky_model = model_build(&[spec(64, 64, gxtex::RGBA8, &sky), spec(8, 8, gxtex::RGBA8, &other)]);
        put(&dir, "ObjectData/GalaxySky.arc", yaz0_encode(&rarc_build("GalaxySky", &[("GalaxySky.bdl", sky_model)])));
        let ship = flat(16, 8, [0, 200, 0, 255]);
        let ship_model = model_build(&[spec(8, 8, gxtex::RGBA8, &other), spec(16, 8, gxtex::RGBA8, &ship)]);
        put(&dir, "ObjectData/StaffRollDecorateFaceShip.arc", rarc_build("Ship", &[("StaffRollDecorateFaceShip.bdl", ship_model)]));
        dir
    }

    #[test]
    fn every_piece_is_found_where_the_launcher_looks() {
        let dir = game("all");
        let logo = extract(&dir, "logo", 512).unwrap().unwrap();
        assert_eq!((logo.width, logo.height), (64, 32));
        assert_eq!(&logo.rgba[..4], &[200, 40, 40, 255]);
        let sky = extract(&dir, "backdrop", 1024).unwrap().unwrap();
        assert_eq!((sky.width, sky.height, &sky.rgba[..4]), (64, 64, &[10, 20, 90, 255][..]));
        let pointer = extract(&dir, "star_pointer", 256).unwrap().unwrap();
        assert_eq!(&pointer.rgba[..4], &[250, 220, 0, 255]);
        // Model texture 1, not 0.
        let ship = extract(&dir, "ship", 256).unwrap().unwrap();
        assert_eq!((ship.width, ship.height, &ship.rgba[..4]), (16, 8, &[0, 200, 0, 255][..]));
    }

    #[test]
    fn an_intensity_picture_becomes_a_white_mask() {
        let dir = game("mask");
        let icon = extract(&dir, "star_icon", 256).unwrap().unwrap();
        assert_eq!(&icon.rgba[..4], &[255, 255, 255, 128]);
    }

    #[test]
    fn pictures_are_shrunk_to_the_largest_side_asked() {
        let dir = game("fit");
        let logo = extract(&dir, "logo", 16).unwrap().unwrap();
        assert_eq!((logo.width, logo.height), (16, 8));
        assert_eq!(logo.rgba.len(), 16 * 8 * 4);
        assert_eq!(&logo.rgba[..4], &[200, 40, 40, 255]);
    }

    #[test]
    fn transparent_pixels_do_not_darken_the_average() {
        let mut rgba = flat(2, 1, [0, 0, 0, 0]);
        rgba[4..8].copy_from_slice(&[255, 255, 255, 255]);
        let image = Image { name: String::new(), width: 2, height: 1, rgba, format: gxtex::RGBA8, hd: None };
        let art = fit(image, 1).unwrap();
        assert_eq!(art.rgba, vec![255, 255, 255, 128]);
    }

    #[test]
    fn the_logo_comes_from_the_preferred_language_then_the_shared_folder() {
        let dir = game("lang");
        tpl_archive(&dir, "LocalizeData/Aaa/LayoutData/TitleLogo.arc", "timg/Logo.tpl", 8, 8, gxtex::RGBA8, [1, 2, 3, 255]);
        assert_eq!(extract(&dir, "logo", 512).unwrap().unwrap().width, 64);
        std::fs::remove_dir_all(dir.join("files/LocalizeData")).unwrap();
        tpl_archive(&dir, "LayoutData/TitleLogo.arc", "timg/Logo.tpl", 8, 8, gxtex::RGBA8, [4, 5, 6, 255]);
        assert_eq!(&extract(&dir, "logo", 512).unwrap().unwrap().rgba[..4], &[4, 5, 6, 255]);
    }

    #[test]
    fn a_missing_or_broken_file_is_none() {
        let dir = scratch("missing");
        assert_eq!(extract(&dir, "logo", 512), Ok(None));
        put(&dir, "ObjectData/GalaxySky.arc", b"RARC but not really".to_vec());
        assert_eq!(extract(&dir, "backdrop", 512), Ok(None));
        put(&dir, "LayoutData/DPDPointer.arc", rarc_build("x", &[("timg/HandPointerStarP.tpl", vec![0; 40])]));
        assert_eq!(extract(&dir, "star_pointer", 512), Ok(None));
        assert_eq!(extract(&dir.join("nowhere"), "ship", 512), Ok(None));
    }

    #[test]
    fn a_wrong_request_is_an_error() {
        let dir = game("wrong");
        assert!(extract(&dir, "../logo", 512).is_err());
        assert!(extract(&dir, "logo", 0).is_err());
        assert!(extract(&dir, "logo", MAX_SIDE_LIMIT + 1).is_err());
    }

    #[test]
    fn the_bridge_bytes_lead_with_the_size() {
        let art = Art { width: 2, height: 1, rgba: vec![1, 2, 3, 4, 5, 6, 7, 8] };
        assert_eq!(to_bytes(&art), vec![0, 0, 0, 2, 0, 0, 0, 1, 1, 2, 3, 4, 5, 6, 7, 8]);
    }
}
