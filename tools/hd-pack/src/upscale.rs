//! Upscaling one texture level: decode it as the console shows it, pad it the way it repeats,
//! run the networks over it (in tiles when it is large), and put colour and alpha back together.
//!
//! Three networks share the work. One made for alpha channels draws transparency, and the letter
//! shapes of font sheets, keeping cut-out edges smooth. Colour is drawn by one of two: a network
//! for material surfaces, which adds convincing detail to rock, soil, wood and the like but draws
//! the hard edges of painted art ragged, and a faithful one, which keeps painted art (faces, eyes,
//! icons, lettering, glows) clean but invents grain on some surfaces. Interface pictures, fonts and
//! particle effects take the faithful one; a model's texture takes it too unless its copy comes
//! out much grainier than the surface network's (see [`GRAINIER`]).

use crate::nets::Net;
use burn::tensor::{Device, Tensor, TensorData};
use sb4_assets::textures::{GameTexture, Wrap};

/// 8-bit RGBA pixels, rows top to bottom.
#[derive(Clone)]
pub struct Rgba {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl Rgba {
    fn at(&self, x: u32, y: u32) -> [u8; 4] {
        let i = (y * self.width + x) as usize * 4;
        self.pixels[i..i + 4].try_into().unwrap()
    }
}

/// One stored level of a texture, decoded to RGBA as the console's GPU sees it.
pub fn decode_level(t: &GameTexture, level: u32) -> Rgba {
    let (w, h) = ((t.width >> level).max(1), (t.height >> level).max(1));
    let mut offset = 0usize;
    for l in 0..level {
        offset += sb4_gx::texture::level_size(t.format, (t.width >> l).max(1), (t.height >> l).max(1)) as usize;
    }
    let size = sb4_gx::texture::level_size(t.format, w, h) as usize;
    let src = t.data.get(offset..offset + size).unwrap_or(&[]);
    let (palette, tlut) = t.palette.as_ref().map(|p| (p.entries.as_slice(), p.format)).unwrap_or((&[], 0));
    let mut pixels = Vec::with_capacity(w as usize * h as usize * 4);
    sb4_gx::texture::decode_level(t.format, w, h, src, palette, tlut, &mut pixels);
    pixels.resize(w as usize * h as usize * 4, 0);
    Rgba { width: w, height: h, pixels }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Alpha {
    /// Every texel is fully opaque.
    Opaque,
    /// Only fully transparent and fully opaque texels: kept sharp.
    Binary,
    /// Any other alpha.
    Smooth,
}

/// What a texture's texels hold, which decides how its channels are upscaled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kind {
    /// Red, green and blue are always equal (the intensity formats).
    pub gray: bool,
    /// Alpha equals the intensity (I4, I8): one value per texel.
    pub intensity: bool,
    pub alpha: Alpha,
    /// CMPR, whose see-through texels keep a colour of their own (see [`filler`]).
    pub cmpr: bool,
    /// A font's glyph sheet in an intensity format: letter shapes the game draws as masks, some
    /// text styles turning their soft edges into outlines. Every channel goes through the
    /// transparency network.
    pub glyphs: bool,
    /// Drawn art by where it comes from: interface pictures, fonts and particle effects. Its
    /// colour goes through the faithful network.
    pub drawn: bool,
}

/// On a model's texture, the faithful network's copy is used unless it holds this many times the
/// fine detail of the surface network's copy (mean difference of each texel's brightness from its
/// 3x3 neighbourhood, over texels the original shows): then it invented grain on a surface, where
/// the surface network draws material detail better. Set from blind side-by-side judgements of
/// both copies of 276 of the game's textures, where it picked the better copy three times in four.
pub const GRAINIER: f32 = 1.5;

/// The network that drew a copy's colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Colour {
    /// The network for material surfaces.
    Surface,
    /// The faithful network for drawn art.
    Drawn,
    /// The transparency network, for font glyph sheets.
    Glyphs,
}

/// The network to try when the faithfulness check refuses a copy whose colour `used` drew, if
/// any: the other colour network, when there are two. Glyph sheets have only theirs.
pub fn fallback(used: Colour, two_colour_nets: bool) -> Option<Colour> {
    match used {
        Colour::Surface if two_colour_nets => Some(Colour::Drawn),
        Colour::Drawn if two_colour_nets => Some(Colour::Surface),
        _ => None,
    }
}

/// Whether the faithful copy, with `drawn` fine detail, invented grain where the surface copy has
/// `surface`. With nothing to tell them apart (no detail in either) the faithful copy stays.
fn grainier(drawn: f32, surface: f32) -> bool {
    drawn > 0.0 && drawn >= GRAINIER * surface
}

/// How to upscale `t`, decoded as `img`. `uses` lists every place the game holds the same
/// texture (the scan keeps one copy of each); it counts as drawn art if any of them is.
pub fn kind_of(t: &GameTexture, uses: &[String], img: &Rgba) -> Kind {
    let format = t.format;
    let px = img.pixels.chunks_exact(4);
    let gray = px.clone().all(|p| p[0] == p[1] && p[1] == p[2]);
    let intensity = matches!(format, 0 | 1);
    let alpha = if intensity {
        Alpha::Smooth
    } else if px.clone().all(|p| p[3] == 255) {
        Alpha::Opaque
    } else if px.clone().all(|p| p[3] == 0 || p[3] == 255) {
        Alpha::Binary
    } else {
        Alpha::Smooth
    };
    // I4, I8, IA4 and IA8 sheets of a .brfnt; its colour formats hold pictures (button icons).
    let held_in = |text: &str| t.source.contains(text) || t.name.contains(text) || uses.iter().any(|u| u.contains(text));
    let font = held_in(".brfnt");
    let glyphs = format <= 3 && font;
    let drawn = font || held_in("LayoutData/") || held_in("ParticleData/");
    Kind { gray, intensity, alpha, cmpr: format == 14, glyphs, drawn }
}

/// Mean difference of each texel's brightness (0-255) from the mean of its 3x3 neighbourhood,
/// over the texels marked `seen`: how much fine detail an image holds.
fn fine_detail(lum: &[f32], w: usize, h: usize, seen: &[bool]) -> f32 {
    let (mut sum, mut n) = (0.0f64, 0u64);
    for y in 0..h {
        for x in 0..w {
            if !seen[y * w + x] {
                continue;
            }
            let mut around = 0.0f32;
            for dy in -1i64..=1 {
                for dx in -1i64..=1 {
                    let sx = (x as i64 + dx).clamp(0, w as i64 - 1) as usize;
                    let sy = (y as i64 + dy).clamp(0, h as i64 - 1) as usize;
                    around += lum[sy * w + sx];
                }
            }
            sum += (lum[y * w + x] - around / 9.0).abs() as f64;
            n += 1;
        }
    }
    if n == 0 { 0.0 } else { (sum / n as f64) as f32 }
}

/// Which source texel a position outside `0..n` reads, the way the texture repeats.
pub fn wrap_index(i: i64, n: i64, wrap: Wrap) -> i64 {
    match wrap {
        Wrap::Clamp => i.clamp(0, n - 1),
        Wrap::Repeat => i.rem_euclid(n),
        Wrap::Mirror => {
            let m = i.rem_euclid(2 * n);
            if m < n { m } else { 2 * n - 1 - m }
        }
    }
}

/// Whether a texel is filler: see-through and black. A CMPR block's see-through texel has the
/// colour half-way between the block's two (see `sb4_gx::texture`), and a surface that ignores
/// alpha shows it: many of the game's opaque textures have such texels, a one-texel border of
/// them most often, in the surface's own colour. Painted black they show as dark lines wherever
/// the texture repeats. Only a black one holds no colour of the picture's.
pub fn filler(texel: &[u8]) -> bool {
    texel[3] == 0 && texel[..3] == [0, 0, 0]
}

/// Fills the colour of filler texels (see [`filler`]) from their neighbours, so a network does
/// not draw dark fringes from colours nobody sees. See-through texels with a colour keep it.
fn bleed(img: &Rgba) -> Rgba {
    let (w, h) = (img.width as i64, img.height as i64);
    let mut out = img.clone();
    let mut filled: Vec<bool> = img.pixels.chunks_exact(4).map(|p| !filler(p)).collect();
    if !filled.iter().any(|&f| f) {
        return out;
    }
    loop {
        let mut next = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) as usize;
                if filled[i] {
                    continue;
                }
                let (mut sum, mut n) = ([0u32; 3], 0u32);
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        let (nx, ny) = (x + dx, y + dy);
                        if nx < 0 || ny < 0 || nx >= w || ny >= h {
                            continue;
                        }
                        let j = (ny * w + nx) as usize;
                        if filled[j] {
                            for c in 0..3 {
                                sum[c] += out.pixels[j * 4 + c] as u32;
                            }
                            n += 1;
                        }
                    }
                }
                if n > 0 {
                    next.push((i, [(sum[0] / n) as u8, (sum[1] / n) as u8, (sum[2] / n) as u8]));
                }
            }
        }
        if next.is_empty() {
            return out;
        }
        for (i, c) in next {
            out.pixels[i * 4..i * 4 + 3].copy_from_slice(&c);
            filled[i] = true;
        }
    }
}

/// The tile input sizes used: every tile is grown to the smallest that holds it.
const BUCKETS: [u32; 5] = [64, 96, 160, 288, 544];

fn bucket(side: u32) -> u32 {
    BUCKETS.into_iter().find(|&b| b >= side).unwrap_or(side.div_ceil(32) * 32)
}

pub struct Upscaler<'a> {
    /// The network for the colour of material surfaces.
    pub net: &'a Net,
    /// The faithful network for the colour of drawn art (see the module notes).
    pub drawn_net: &'a Net,
    /// The network for transparency and glyph sheets. All three upscale by the same amount.
    pub alpha_net: &'a Net,
    pub device: &'a Device,
    /// Texels of context around each tile, taken the way the texture repeats.
    pub pad: u32,
    /// Largest tile side, before padding.
    pub tile: u32,
}

impl Upscaler<'_> {
    /// Runs a network over three planes (`[3, h, w]` values 0..1) and returns `[3, h*s, w*s]`.
    fn run_planes(&self, net: &Net, planes: &[f32], w: u32, h: u32, wrap: (Wrap, Wrap)) -> Vec<f32> {
        let s = net.scale() as u32;
        let (ow, oh) = (w * s, h * s);
        let mut out = vec![0f32; 3 * (ow * oh) as usize];
        let p = self.pad as i64;
        let mut y0 = 0;
        while y0 < h {
            let ch = (h - y0).min(self.tile);
            let mut x0 = 0;
            while x0 < w {
                let cw = (w - x0).min(self.tile);
                // Tile input: the core plus padding, grown on the right and bottom to one of a few
                // sizes, so the networks see few distinct shapes (each new one is tuned once).
                let tw = bucket(cw + 2 * self.pad);
                let th = bucket(ch + 2 * self.pad);
                let mut input = vec![0f32; 3 * (tw * th) as usize];
                for ty in 0..th as i64 {
                    let sy = wrap_index(y0 as i64 + ty - p, h as i64, wrap.1) as usize;
                    for tx in 0..tw as i64 {
                        let sx = wrap_index(x0 as i64 + tx - p, w as i64, wrap.0) as usize;
                        for c in 0..3 {
                            input[c * (tw * th) as usize + (ty as usize) * tw as usize + tx as usize] =
                                planes[c * (w * h) as usize + sy * w as usize + sx];
                        }
                    }
                }
                let x = Tensor::<4>::from_data(TensorData::new(input, [1, 3, th as usize, tw as usize]), self.device);
                let y: Vec<f32> = net.forward(x).into_data().convert::<f32>().try_into_vec::<f32>().expect("f32 output");
                let (yw, yh) = (tw * s, th * s);
                for oy in 0..ch * s {
                    for ox in 0..cw * s {
                        let src = ((oy + self.pad * s) * yw + ox + self.pad * s) as usize;
                        let dst = ((y0 * s + oy) * ow + x0 * s + ox) as usize;
                        for c in 0..3 {
                            out[c * (ow * oh) as usize + dst] = y[c * (yw * yh) as usize + src].clamp(0.0, 1.0);
                        }
                    }
                }
                x0 += cw;
            }
            y0 += ch;
        }
        out
    }

    /// One channel upscaled through a three-channel network (fed as gray, averaged back).
    fn run_gray(&self, net: &Net, plane: &[f32], w: u32, h: u32, wrap: (Wrap, Wrap)) -> Vec<f32> {
        let mut planes = Vec::with_capacity(plane.len() * 3);
        for _ in 0..3 {
            planes.extend_from_slice(plane);
        }
        let out = self.run_planes(net, &planes, w, h, wrap);
        let n = out.len() / 3;
        (0..n).map(|i| (out[i] + out[n + i] + out[2 * n + i]) / 3.0).collect()
    }

    /// The colour planes of `src` (one for gray textures) through `net`, `scale` times larger.
    fn colour(&self, net: &Net, src: &Rgba, gray: bool, wrap: (Wrap, Wrap)) -> Vec<f32> {
        let channel = |c: usize| src.pixels.chunks_exact(4).map(move |p| p[c] as f32 / 255.0);
        if gray {
            self.run_gray(net, &channel(0).collect::<Vec<_>>(), src.width, src.height, wrap)
        } else {
            let planes: Vec<f32> = channel(0).chain(channel(1)).chain(channel(2)).collect();
            self.run_planes(net, &planes, src.width, src.height, wrap)
        }
    }

    /// The texture `scale` times larger on each side.
    pub fn upscale(&self, img: &Rgba, kind: Kind, wrap: (Wrap, Wrap)) -> Rgba {
        self.upscale_by(img, kind, wrap, None).0
    }

    /// Whether there are two colour networks to choose from.
    pub fn two_colour_nets(&self) -> bool {
        !std::ptr::eq(self.net, self.drawn_net)
    }

    /// The texture `scale` times larger on each side, its colour drawn by `colour` or, given
    /// None, by the network that suits it (see the module notes), and which network that was.
    /// Glyph sheets always take the transparency network.
    pub fn upscale_by(&self, img: &Rgba, kind: Kind, wrap: (Wrap, Wrap), colour: Option<Colour>) -> (Rgba, Colour) {
        let (w, h) = (img.width, img.height);
        let s = self.net.scale() as u32;
        let src = if kind.cmpr && kind.alpha != Alpha::Opaque { bleed(img) } else { img.clone() };
        let channel = |c: usize| -> Vec<f32> { src.pixels.chunks_exact(4).map(|p| p[c] as f32 / 255.0).collect() };
        let (ow, oh) = ((w * s) as usize, (h * s) as usize);
        let (on, mut out) = (ow * oh, vec![0u8; ow * oh * 4]);
        let to8 = |v: f32| (v * 255.0).round().clamp(0.0, 255.0) as u8;
        let colour = if kind.glyphs { Some(Colour::Glyphs) } else { colour };
        let (rgb, used) = match colour {
            Some(Colour::Glyphs) => (self.colour(self.alpha_net, &src, kind.gray, wrap), Colour::Glyphs),
            Some(Colour::Surface) => (self.colour(self.net, &src, kind.gray, wrap), Colour::Surface),
            Some(Colour::Drawn) => (self.colour(self.drawn_net, &src, kind.gray, wrap), Colour::Drawn),
            None if kind.drawn || !self.two_colour_nets() => (self.colour(self.drawn_net, &src, kind.gray, wrap), Colour::Drawn),
            None => {
                let surface = self.colour(self.net, &src, kind.gray, wrap);
                let drawn = self.colour(self.drawn_net, &src, kind.gray, wrap);
                // Over the texels the original shows, each covering s x s texels of the copy. An
                // intensity texture's alpha is its brightness, so all of it counts.
                let seen: Vec<bool> = if kind.intensity || kind.alpha == Alpha::Opaque {
                    vec![true; on]
                } else {
                    (0..on).map(|i| img.at((i % ow) as u32 / s, (i / ow) as u32 / s)[3] > 128).collect()
                };
                let lum = |v: &[f32]| -> Vec<f32> {
                    if kind.gray {
                        v.iter().map(|x| x * 255.0).collect()
                    } else {
                        (0..on).map(|i| 255.0 * (0.299 * v[i] + 0.587 * v[on + i] + 0.114 * v[2 * on + i])).collect()
                    }
                };
                if grainier(fine_detail(&lum(&drawn), ow, oh, &seen), fine_detail(&lum(&surface), ow, oh, &seen)) {
                    (surface, Colour::Surface)
                } else {
                    (drawn, Colour::Drawn)
                }
            }
        };
        if kind.gray {
            for i in 0..on {
                out[i * 4..i * 4 + 3].fill(to8(rgb[i]));
                out[i * 4 + 3] = if kind.intensity { to8(rgb[i]) } else { 255 };
            }
        } else {
            for i in 0..on {
                for c in 0..3 {
                    out[i * 4 + c] = to8(rgb[c * on + i]);
                }
                out[i * 4 + 3] = 255;
            }
        }
        if kind.alpha != Alpha::Opaque && !kind.intensity {
            let a = self.run_gray(self.alpha_net, &channel(3), w, h, wrap);
            for i in 0..on {
                let alpha = match kind.alpha {
                    Alpha::Binary => if a[i] >= 0.5 { 255 } else { 0 },
                    _ => to8(a[i]),
                };
                out[i * 4 + 3] = alpha;
                // Filler stays black, as the game has it; a see-through texel with a colour
                // keeps the colour drawn for it.
                if kind.cmpr && alpha == 0 && filler(&img.at((i % ow) as u32 / s, (i / ow) as u32 / s)) {
                    out[i * 4..i * 4 + 3].fill(0);
                }
            }
        }
        (Rgba { width: w * s, height: h * s, pixels: out }, used)
    }
}

/// Bilinear magnification, wrap-aware, as the console's GPU would draw the texture larger.
pub fn bilinear(img: &Rgba, s: u32, wrap: (Wrap, Wrap)) -> Rgba {
    let (w, h) = (img.width, img.height);
    let mut out = Vec::with_capacity((w * s * h * s * 4) as usize);
    for oy in 0..h * s {
        let fy = (oy as f32 + 0.5) / s as f32 - 0.5;
        let y0 = fy.floor();
        let ty = fy - y0;
        for ox in 0..w * s {
            let fx = (ox as f32 + 0.5) / s as f32 - 0.5;
            let x0 = fx.floor();
            let tx = fx - x0;
            let fetch = |dx: i64, dy: i64| {
                let x = wrap_index(x0 as i64 + dx, w as i64, wrap.0) as u32;
                let y = wrap_index(y0 as i64 + dy, h as i64, wrap.1) as u32;
                img.at(x, y)
            };
            let (a, b, c, d) = (fetch(0, 0), fetch(1, 0), fetch(0, 1), fetch(1, 1));
            for k in 0..4 {
                let top = a[k] as f32 * (1.0 - tx) + b[k] as f32 * tx;
                let bot = c[k] as f32 * (1.0 - tx) + d[k] as f32 * tx;
                out.push((top * (1.0 - ty) + bot * ty).round() as u8);
            }
        }
    }
    Rgba { width: w * s, height: h * s, pixels: out }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texture(source: &str, name: &str, format: u32) -> GameTexture {
        GameTexture {
            source: source.into(),
            name: name.into(),
            format,
            width: 4,
            height: 4,
            levels: 1,
            wrap_s: Wrap::Clamp,
            wrap_t: Wrap::Clamp,
            data: Vec::new(),
            palette: None,
        }
    }

    #[test]
    fn drawn_art_and_glyph_sheets_are_told_apart() {
        let img = Rgba { width: 2, height: 1, pixels: vec![10, 20, 30, 255, 40, 50, 60, 255] };
        let font = "LocalizeData/UsEnglish/LayoutData/Font.arc:MessageFont26.brfnt";
        let k = kind_of(&texture(font, "MessageFont26.brfnt#0", 0), &[], &img);
        assert!(k.glyphs && k.drawn);
        // A font's colour sheets (button icons) are drawn art, not glyph masks.
        let k = kind_of(&texture(font, "PictureFont.brfnt#0", 5), &[], &img);
        assert!(!k.glyphs && k.drawn);
        let k = kind_of(&texture("LayoutData/FileSelect.arc:timg/My2PIcon.tpl", "My2PIcon.tpl", 5), &[], &img);
        assert!(!k.glyphs && k.drawn);
        let k = kind_of(&texture("ParticleData/Effect.arc:Particles.jpc", "mr_glow04_ia", 2), &[], &img);
        assert!(k.drawn);
        let model = texture("ObjectData/Mario.arc:Mario.bdl", "MarioEyeBall", 5);
        let k = kind_of(&model, &["ObjectData/Mario.arc:Mario.bdl (MarioEyeBall)".to_string()], &img);
        assert!(!k.glyphs && !k.drawn);
        // The same texture also held by a layout is drawn art, whichever copy the scan kept.
        let shared = ["ObjectData/Mario.arc:Mario.bdl (MarioEyeBall)".to_string(), "LayoutData/Face.arc:timg/Eye.tpl (Eye.tpl)".to_string()];
        assert!(kind_of(&model, &shared, &img).drawn);
    }

    #[test]
    fn only_black_see_through_texels_are_filler() {
        assert!(filler(&[0, 0, 0, 0]));
        assert!(!filler(&[74, 170, 24, 0]), "a see-through texel with the surface's colour");
        assert!(!filler(&[0, 0, 0, 255]), "opaque black");
        assert!(!filler(&[0, 0, 0, 1]));
    }

    #[test]
    fn bleeding_fills_filler_and_keeps_see_through_colours() {
        // A row: opaque red, a see-through green (a colour of the picture's), three of filler.
        let img = Rgba { width: 5, height: 1, pixels: vec![200, 0, 0, 255, 0, 180, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0] };
        let out = bleed(&img);
        assert_eq!(out.pixels[..8], img.pixels[..8], "what has a colour keeps it");
        // The filler takes the colour beside it, texel by texel, and stays see-through.
        for x in 2..5 {
            assert_eq!(out.pixels[x * 4..x * 4 + 4], [0, 180, 0, 0], "texel {x}");
        }
        // Nothing but filler: nothing to spread.
        let blank = Rgba { width: 2, height: 2, pixels: vec![0; 16] };
        assert_eq!(bleed(&blank).pixels, blank.pixels);
    }

    #[test]
    fn fine_detail_counts_only_seen_texels() {
        let (w, h) = (8, 8);
        let flat = vec![100.0f32; w * h];
        let all = vec![true; w * h];
        assert_eq!(fine_detail(&flat, w, h, &all), 0.0);
        let checker: Vec<f32> = (0..w * h).map(|i| if (i % w + i / w) % 2 == 0 { 0.0 } else { 90.0 }).collect();
        let busy = fine_detail(&checker, w, h, &all);
        assert!(busy > 30.0, "{busy}");
        // Grain where nothing is seen does not count.
        let left: Vec<bool> = (0..w * h).map(|i| i % w < 2).collect();
        let mut half = flat.clone();
        for i in 0..w * h {
            if i % w >= 4 {
                half[i] = checker[i];
            }
        }
        assert_eq!(fine_detail(&half, w, h, &left), 0.0);
        assert_eq!(fine_detail(&half, w, h, &vec![false; w * h]), 0.0);
    }

    #[test]
    fn the_faithful_copy_stays_unless_it_is_much_grainier() {
        assert!(!grainier(0.0, 0.0), "nothing to tell them apart");
        assert!(!grainier(1.0, 2.0));
        assert!(!grainier(2.9, 2.0));
        assert!(grainier(3.0, 2.0));
        assert!(grainier(0.5, 0.0), "grain where the surface copy is flat");
    }

    #[test]
    fn a_refused_copy_gives_way_to_the_other_colour_network() {
        assert_eq!(fallback(Colour::Drawn, true), Some(Colour::Surface));
        assert_eq!(fallback(Colour::Surface, true), Some(Colour::Drawn));
        assert_eq!(fallback(Colour::Drawn, false), None, "one colour network: nothing else to try");
        assert_eq!(fallback(Colour::Glyphs, true), None, "glyph sheets have only theirs");
    }
}
