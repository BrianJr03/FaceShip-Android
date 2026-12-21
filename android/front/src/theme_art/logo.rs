//! The title logo, found and put together as the launcher's `build_logo` does
//! (`crates/look/src/assets.rs`): from the logo archive's layout, every visible picture pane at
//! its place, or the archive's largest color picture when it has no usable layout. The pieces are
//! drawn into one still picture, glows added as light (as they look on a dark background).

use std::path::Path;

use sb4_formats::archive::Archive;
use sb4_formats::{Image, brlyt, gxtex};

use super::{as_mask, decode_pictures, languages, names_in, open_archive};

/// Words in the logo archive's name, best first.
const LOGO_WORDS: [&str; 2] = ["titlelogo", "logo"];
/// Smaller textures are fillers for flashes and fades.
const MIN_PIECE_SIDE: u32 = 16;
/// Glows after the main picture larger than this are animated sweeps, left out.
const MAX_STILL_GLOW: f32 = 40.0;
/// The launcher's glow strengths (`ui/theme.rs`): small glows, and blooms larger than the logo.
const GLOW_STRENGTH: f32 = 0.42;
const BLOOM_STRENGTH: f32 = 0.13;

struct LogoPiece {
    image: Image,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    tint: [u8; 3],
    alpha: f32,
    glow: bool,
}

/// The logo, no side over `max_side`.
pub(super) fn find(files: &Path, max_side: u32) -> Option<Image> {
    logo_archives(files).into_iter().find_map(|rel| {
        let archive = open_archive(files, &rel)?;
        from_layout(&archive)
            .and_then(|(pieces, bounds)| compose(&pieces, bounds, max_side))
            .or_else(|| largest_picture(&archive))
    })
}

/// Layout archives whose name has a logo word, best match first (the launcher's `logo_archives`).
fn logo_archives(files: &Path) -> Vec<String> {
    let mut folders: Vec<String> = languages(files).iter().map(|lang| format!("LocalizeData/{lang}/LayoutData")).collect();
    folders.push("LayoutData".into());
    folders.push("Font".into());
    let mut out = Vec::new();
    for word in LOGO_WORDS {
        for folder in &folders {
            for name in names_in(&files.join(folder), false) {
                let lower = name.to_ascii_lowercase();
                let rel = format!("{folder}/{name}");
                if (lower.ends_with(".arc") || lower.ends_with(".szs")) && lower.contains(word) && !out.contains(&rel) {
                    out.push(rel);
                }
            }
        }
    }
    out
}

fn is_color(format: u32) -> bool {
    matches!(
        format,
        gxtex::RGB565 | gxtex::RGB5A3 | gxtex::RGBA8 | gxtex::CI4 | gxtex::CI8 | gxtex::CI14X2 | gxtex::CMPR
    )
}

fn largest_picture(archive: &Archive) -> Option<Image> {
    archive
        .files
        .iter()
        .flat_map(|file| decode_pictures(archive.bytes(file), file.name()))
        .max_by_key(|image| (is_color(image.format), image.pixel_count()))
}

/// The layout's pieces and the bounds of the solid ones (left, top, right, bottom), as the
/// launcher's `logo_from_layout`.
fn from_layout(archive: &Archive) -> Option<(Vec<LogoPiece>, [f32; 4])> {
    let layout = archive.with_extension("brlyt").find_map(|file| brlyt::decode(archive.bytes(file)))?;
    let mut pieces = Vec::new();
    for pane in &layout.pictures {
        if !pane.visible || pane.alpha < 0.02 || pane.textures.len() != 1 {
            continue;
        }
        // The Japanese release's sub-title panes are in every region's file; the game hides them.
        if pane.name.contains("Jp") {
            continue;
        }
        let Some(file) = archive.find_suffix(&format!("/{}", pane.textures[0])) else {
            continue;
        };
        let Some(image) = decode_pictures(archive.bytes(file), file.name()).into_iter().next() else {
            continue;
        };
        if image.width < MIN_PIECE_SIDE || image.height < MIN_PIECE_SIDE {
            continue;
        }
        let glow = !is_color(image.format) && !matches!(image.format, gxtex::IA4 | gxtex::IA8);
        pieces.push(LogoPiece {
            image: as_mask(image),
            x: pane.x,
            y: pane.y,
            width: pane.width,
            height: pane.height,
            tint: [pane.white[0], pane.white[1], pane.white[2]],
            alpha: pane.alpha,
            glow,
        });
    }
    let main = pieces
        .iter()
        .enumerate()
        .filter(|(_, p)| !p.glow)
        .max_by(|a, b| (a.1.width * a.1.height).abs().total_cmp(&(b.1.width * b.1.height).abs()))
        .map(|(i, _)| i)?;
    let mut index = 0;
    pieces.retain(|p| {
        let keep = !(p.glow && index > main && p.width.abs().max(p.height.abs()) > MAX_STILL_GLOW);
        index += 1;
        keep
    });
    let mut bounds = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for p in pieces.iter().filter(|p| !p.glow) {
        bounds[0] = bounds[0].min(p.x - p.width.abs() * 0.5);
        bounds[1] = bounds[1].min(p.y - p.height.abs() * 0.5);
        bounds[2] = bounds[2].max(p.x + p.width.abs() * 0.5);
        bounds[3] = bounds[3].max(p.y + p.height.abs() * 0.5);
    }
    Some((pieces, bounds))
}

/// Draws the pieces into one picture of the solid pieces' bounds, at layout size or smaller.
fn compose(pieces: &[LogoPiece], [left, top, right, bottom]: [f32; 4], max_side: u32) -> Option<Image> {
    let (bw, bh) = (right - left, bottom - top);
    if !(bw >= 1.0 && bh >= 1.0) {
        return None;
    }
    let scale = (max_side as f32 / bw.max(bh)).min(1.0);
    let (w, h) = (((bw * scale).round() as u32).max(1), ((bh * scale).round() as u32).max(1));
    // Premultiplied, 0 to 1.
    let mut canvas = vec![[0f32; 4]; w as usize * h as usize];
    for p in pieces {
        draw(&mut canvas, w, h, p, [left, top], scale, [bw, bh]);
    }
    let rgba = canvas
        .iter()
        .flat_map(|[r, g, b, a]| {
            if *a <= 0.0 {
                return [0, 0, 0, 0];
            }
            let channel = |c: f32| ((c / a).clamp(0.0, 1.0) * 255.0).round() as u8;
            [channel(*r), channel(*g), channel(*b), (a.clamp(0.0, 1.0) * 255.0).round() as u8]
        })
        .collect();
    Some(Image { name: String::new(), width: w, height: h, rgba, format: gxtex::RGBA8, hd: None })
}

fn draw(canvas: &mut [[f32; 4]], w: u32, h: u32, p: &LogoPiece, origin: [f32; 2], scale: f32, logo: [f32; 2]) {
    let (pw, ph) = (p.width.abs() * scale, p.height.abs() * scale);
    if pw <= 0.0 || ph <= 0.0 {
        return;
    }
    let x0 = (p.x - origin[0]) * scale - pw * 0.5;
    let y0 = (p.y - origin[1]) * scale - ph * 0.5;
    let strength = match p.glow {
        false => 1.0,
        true if p.width.abs() > logo[0] || p.height.abs() > logo[1] => BLOOM_STRENGTH,
        true => GLOW_STRENGTH,
    };
    let tint = p.tint.map(|c| c as f32 / 255.0);
    let opacity = p.alpha.clamp(0.0, 1.0) * strength;
    let (from_x, to_x) = (x0.floor().max(0.0) as u32, ((x0 + pw).ceil().max(0.0) as u32).min(w));
    let (from_y, to_y) = (y0.floor().max(0.0) as u32, ((y0 + ph).ceil().max(0.0) as u32).min(h));
    for y in from_y..to_y {
        let mut v = (y as f32 + 0.5 - y0) / ph;
        if !(0.0..1.0).contains(&v) {
            continue;
        }
        if p.height < 0.0 {
            v = 1.0 - v;
        }
        for x in from_x..to_x {
            let mut u = (x as f32 + 0.5 - x0) / pw;
            if !(0.0..1.0).contains(&u) {
                continue;
            }
            if p.width < 0.0 {
                u = 1.0 - u;
            }
            let [r, g, b, a] = sample(&p.image, u, v);
            let light = [r * tint[0] * opacity, g * tint[1] * opacity, b * tint[2] * opacity];
            let dst = &mut canvas[(y * w + x) as usize];
            if p.glow {
                // Added light: on a black background it reads the same as the launcher's blend.
                for c in 0..3 {
                    dst[c] += light[c];
                }
                dst[3] = (dst[3] + light[0].max(light[1]).max(light[2])).min(1.0);
            } else {
                let cover = a * opacity;
                for c in 0..3 {
                    dst[c] = light[c] + dst[c] * (1.0 - cover);
                }
                dst[3] = cover + dst[3] * (1.0 - cover);
            }
            for c in 0..3 {
                dst[c] = dst[c].min(dst[3]);
            }
        }
    }
}

/// The picture at (`u`, `v`), 0 to 1 across it, blended from the four nearest pixels:
/// premultiplied, 0 to 1.
fn sample(image: &Image, u: f32, v: f32) -> [f32; 4] {
    let (iw, ih) = (image.width as usize, image.height as usize);
    let fx = (u * iw as f32 - 0.5).clamp(0.0, (iw - 1) as f32);
    let fy = (v * ih as f32 - 0.5).clamp(0.0, (ih - 1) as f32);
    let (x0, y0) = (fx as usize, fy as usize);
    let (x1, y1) = ((x0 + 1).min(iw - 1), (y0 + 1).min(ih - 1));
    let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
    let texel = |x: usize, y: usize| -> [f32; 4] {
        let i = (y * iw + x) * 4;
        let px = &image.rgba[i..i + 4];
        let a = px[3] as f32 / 255.0;
        [px[0] as f32 / 255.0 * a, px[1] as f32 / 255.0 * a, px[2] as f32 / 255.0 * a, a]
    };
    let (a, b, c, d) = (texel(x0, y0), texel(x1, y0), texel(x0, y1), texel(x1, y1));
    let mut out = [0f32; 4];
    for i in 0..4 {
        let top = a[i] + (b[i] - a[i]) * tx;
        let bottom = c[i] + (d[i] - c[i]) * tx;
        out[i] = top + (bottom - top) * ty;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::extract;
    use super::super::tests::{flat, put, scratch, spec};
    use sb4_formats::brlyt::tests::{Item, build as layout_build, pane};
    use sb4_formats::encode::{rarc_build, tpl_build, yaz0_encode};
    use sb4_formats::gxtex;

    fn one(format: u32, width: u32, height: u32, px: [u8; 4]) -> Vec<u8> {
        tpl_build(&[spec(width, height, format, &flat(width, height, px))])
    }

    /// A made-up logo archive in the shape of the one in every game copy: a layout, its pieces,
    /// and no `Logo.tpl`.
    fn layout_archive() -> Vec<u8> {
        let white = [255i16, 255, 255, 255];
        let layout = layout_build(
            &["Main.tpl", "Friend.tpl", "Glow.tpl", "Tiny.tpl"],
            &[(&[0], [0; 4], white), (&[1], [0; 4], white), (&[2], [0; 4], white), (&[3], [0; 4], white)],
            &[
                pane(b"pan1", "Root", 255, (0.0, 0.0), (1.0, 1.0), (608.0, 456.0), 0),
                Item::Open,
                pane(b"pic1", "PicMain", 255, (0.0, 72.0), (1.0, 1.0), (440.0, 216.0), 0),
                pane(b"pic1", "PicFriend", 255, (187.0, 123.0), (1.0, 1.0), (80.0, 80.0), 1),
                pane(b"pic1", "PicSweep", 255, (0.0, 70.0), (1.0, 1.0), (224.0, 48.0), 2),
                pane(b"pic1", "PicTiny", 255, (0.0, 0.0), (1.0, 1.0), (300.0, 300.0), 3),
                pane(b"pic1", "PicNameJp", 255, (0.0, -200.0), (1.0, 1.0), (288.0, 32.0), 1),
                pane(b"pic1", "PicFlash", 0, (0.0, 0.0), (1.0, 1.0), (608.0, 456.0), 0),
                Item::Close,
            ],
        );
        rarc_build(
            "TitleLogo",
            &[
                ("blyt/TitleLogo.brlyt", layout),
                ("timg/Main.tpl", one(gxtex::RGBA8, 64, 32, [200, 40, 40, 255])),
                ("timg/Friend.tpl", one(gxtex::RGBA8, 16, 16, [40, 200, 40, 255])),
                ("timg/Glow.tpl", one(gxtex::I8, 32, 32, [255, 255, 255, 255])),
                ("timg/Tiny.tpl", one(gxtex::RGBA8, 8, 8, [0, 0, 255, 255])),
            ],
        )
    }

    fn pixel(art: &super::super::Art, x: u32, y: u32) -> &[u8] {
        let i = ((y * art.width + x) * 4) as usize;
        &art.rgba[i..i + 4]
    }

    #[test]
    fn the_logo_is_put_together_from_the_shared_archive_layout() {
        let dir = scratch("logo-layout");
        put(&dir, "LayoutData/TitleLogo.arc", yaz0_encode(&layout_archive()));
        let art = extract(&dir, "logo", 512).unwrap().unwrap();
        // Main spans x -220..220, y -180..36 (y down); Friend x 147..227, y -163..-83.
        assert_eq!((art.width, art.height), (447, 216));
        // Main's middle, at (0, -72): red, the sweep glow left out, the tiny filler skipped.
        assert_eq!(pixel(&art, 220, 108), &[200, 40, 40, 255]);
        // Friend's middle, at (187, -123): green on top of Main.
        assert_eq!(pixel(&art, 407, 57), &[40, 200, 40, 255]);
        // Below Main, left of Friend: nothing.
        assert_eq!(pixel(&art, 2, 215)[3], 255);
        assert_eq!(pixel(&art, 446, 215)[3], 0);
    }

    #[test]
    fn the_logo_is_shrunk_to_the_side_asked() {
        let dir = scratch("logo-small");
        put(&dir, "LayoutData/TitleLogo.arc", layout_archive());
        let art = extract(&dir, "logo", 128).unwrap().unwrap();
        assert_eq!((art.width, art.height), (128, 62));
    }

    #[test]
    fn without_a_layout_the_largest_color_picture_is_the_logo() {
        let dir = scratch("logo-largest");
        let archive = rarc_build(
            "TitleLogo",
            &[
                ("timg/MyBase.tpl", one(gxtex::I4, 64, 64, [128, 128, 128, 255])),
                ("timg/MyTitleLogoTico.tpl", one(gxtex::RGBA8, 32, 32, [250, 220, 0, 255])),
            ],
        );
        put(&dir, "LayoutData/TitleLogo.arc", archive);
        let art = extract(&dir, "logo", 512).unwrap().unwrap();
        assert_eq!((art.width, art.height), (32, 32));
        assert_eq!(&art.rgba[..4], &[250, 220, 0, 255]);
    }

    #[test]
    fn a_language_archive_comes_before_the_shared_one() {
        let dir = scratch("logo-lang");
        put(&dir, "LayoutData/TitleLogo.arc", layout_archive());
        let localized = rarc_build("TitleLogo", &[("timg/Logo.tpl", one(gxtex::RGBA8, 64, 16, [1, 2, 3, 255]))]);
        put(&dir, "LocalizeData/UsEnglish/LayoutData/TitleLogo.arc", localized);
        let art = extract(&dir, "logo", 512).unwrap().unwrap();
        assert_eq!((art.width, art.height), (64, 16));
    }
}
