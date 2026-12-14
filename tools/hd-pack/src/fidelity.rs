//! Keeping each HD copy true to its original. The network can shift a colour a little, smooth
//! fine grain or dither away as if it were compression noise, or redraw a soft or noisy texture
//! as something else. Brought back to the original's size, a faithful copy matches the original:
//! this measures how far a copy strays there and puts back what it lost.
//!
//! The thresholds were set by looking at every copy near them in the PBRify V4 pack
//! (`sb4-hd-pack audit --sheets`, on a pack built before this pass existed). A pack records them
//! in its `build.txt` and starts over when they change; a change to how this works otherwise
//! needs [`crate::pack::RECIPE`] raised.

use crate::pack::down2;
use crate::upscale::{bilinear, filler, wrap_index, Alpha, Kind, Rgba};
use sb4_assets::textures::Wrap;

/// A copy that, at the original's size, differs from it by this much more than the original
/// simply magnified does (mean per channel, 0-255) was redrawn: the game keeps the original.
pub const REDRAWN: f32 = 5.75;

/// A copy keeping less than this share of the original's fine detail gets it back.
pub const GRAIN_LOST: f32 = 0.75;

/// A texture whose fine detail is at least this (0-255) and at least [`NOISE_SHARE`] of all its
/// variation is noise from texel to texel (noise and density maps, sparkle fields). A network can
/// only invent something else there, so the game keeps the original.
pub const NOISE_DETAIL: f32 = 25.0;
pub const NOISE_SHARE: f32 = 0.8;

/// Around a texel, a summed weight of seen texels below this scales its correction down in
/// proportion, to nothing with nothing seen. A fully seen texel next to it, even diagonally,
/// weighs more.
const SEEN: f32 = 0.05;

/// Fine differences up to this (0-255) are compression noise the network was right to remove;
/// from here to twice this they come back in proportion, and in full beyond.
const NOISE: f32 = 2.0;

/// How a copy compares with its original, at the original's size.
pub struct Measure {
    /// The original's fine detail (see [`fine_detail`]), 0-255.
    pub detail: f32,
    /// The copy's fine detail as a share of the original's simply magnified (which loses some
    /// of it the same way): 1 is as much, 0 none, more is sharper.
    pub kept: f32,
    /// Mean difference of every channel, 0-255.
    pub difference: f32,
    /// `difference` less that of the original simply magnified, which any enlargement has.
    pub excess: f32,
    /// The original's fine detail as a share of all its variation (see [`spread`]).
    pub noise: f32,
    /// How much of a cut-out shape the copy lost or filled (see [`shape_lost`]), 0-1.
    pub shape: f32,
    /// How much steeper the copy of a soft picture is than the picture (see [`hardened`]).
    pub hard: f32,
}

/// Of a texture cut out by its alpha (all but solid or clear, and some of both), how much of the
/// shape the copy changed: the texels it shows the other way round nearly whole, as a share of the
/// solid or the clear ones, whichever are fewer. 0 for any other texture. A network that takes
/// the thin bars of a grating for noise drops every other one, which the mean difference of the
/// whole texture does not show.
pub fn shape_lost(original: &Rgba, copy: &Rgba) -> f32 {
    let small = down4(copy);
    if (small.width, small.height) != (original.width, original.height) {
        return 0.0;
    }
    let alpha = |img: &Rgba| img.pixels.chunks_exact(4).map(|p| p[3]).collect::<Vec<_>>();
    let (from, to) = (alpha(original), alpha(&small));
    let solid = from.iter().filter(|&&a| a >= 240).count();
    let clear = from.iter().filter(|&&a| a <= 15).count();
    if (solid + clear) * 100 < from.len() * 90 || solid.min(clear) * 100 < from.len() {
        return 0.0;
    }
    let turned = from.iter().zip(&to).filter(|&(&a, &b)| a >= 240 && b < 64 || a <= 15 && b > 191).count();
    turned as f32 / solid.min(clear) as f32
}

/// Of a soft picture (a glow, a highlight: no step between neighbouring texels over 90), how much
/// steeper its copy's steepest place is: 1 for as soft, 4 where a ramp became an edge from one
/// texel to the next. 0 for any other texture.
pub fn hardened(original: &Rgba, copy: &Rgba) -> f32 {
    let steepest = |img: &Rgba| {
        let (w, h) = (img.width as usize, img.height as usize);
        let mut steps = Vec::with_capacity(2 * w * h);
        for y in 0..h {
            for x in 0..w {
                let at = |x: usize, y: usize| &img.pixels[(y * w + x) * 4..(y * w + x) * 4 + 4];
                let step = |p: &[u8], q: &[u8]| (0..4).map(|c| p[c].abs_diff(q[c])).max().unwrap_or(0);
                if x + 1 < w {
                    steps.push(step(at(x, y), at(x + 1, y)));
                }
                if y + 1 < h {
                    steps.push(step(at(x, y), at(x, y + 1)));
                }
            }
        }
        // (Not the very steepest few, which may be an odd texel.)
        steps.sort_unstable();
        steps.get(steps.len().saturating_sub(9)).copied().unwrap_or(0) as f32
    };
    let own = steepest(original);
    if !(4.0..=90.0).contains(&own) { 0.0 } else { 4.0 * steepest(copy) / own }
}

/// The thresholds, as a pack's `build.txt` records them.
pub fn settings() -> String {
    format!("redrawn {REDRAWN}, grain lost {GRAIN_LOST}, noise {NOISE_DETAIL} {NOISE_SHARE}, fine {NOISE}, seen {SEEN}")
}

/// Why the build keeps a texture's original instead of its copy, if it does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The original is noise from texel to texel.
    Noise,
    /// The copy strays too far from the original.
    Redrawn,
    /// The copy is not four times the original's size (a network of another scale).
    Size,
}

impl Measure {
    pub fn refusal(&self) -> Option<Refusal> {
        if self.detail >= NOISE_DETAIL && self.noise >= NOISE_SHARE {
            Some(Refusal::Noise)
        } else if self.excess > REDRAWN {
            Some(Refusal::Redrawn)
        } else {
            None
        }
    }
}

/// A quarter the size, each texel the mean of 4x4 (colour weighted by alpha).
pub fn down4(img: &Rgba) -> Rgba {
    down2(&down2(img))
}

/// Mean absolute difference over every channel of two images of the same size.
pub fn mean_difference(a: &Rgba, b: &Rgba) -> f32 {
    if (a.width, a.height) != (b.width, b.height) {
        return f32::INFINITY;
    }
    let total: u64 = a.pixels.iter().zip(&b.pixels).map(|(x, y)| x.abs_diff(*y) as u64).sum();
    total as f32 / a.pixels.len().max(1) as f32
}

/// How far, on average, each texel's brightness and alpha stand out from the mean of the 3x3
/// texels around it (edges repeated). Brightness counts as much as the texel is opaque, so
/// colour under clear texels does not count.
pub fn fine_detail(img: &Rgba) -> f32 {
    let (w, h) = (img.width as i64, img.height as i64);
    if w < 3 || h < 3 {
        return 0.0;
    }
    let texel = |x: i64, y: i64| {
        let i = (y.clamp(0, h - 1) * w + x.clamp(0, w - 1)) as usize * 4;
        let p = &img.pixels[i..i + 4];
        let a = p[3] as f32 / 255.0;
        (a * (0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32), p[3] as f32)
    };
    let mut total = 0.0f64;
    for y in 0..h {
        for x in 0..w {
            let (mut sum_l, mut sum_a) = (0.0f32, 0.0f32);
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let (l, a) = texel(x + dx, y + dy);
                    sum_l += l;
                    sum_a += a;
                }
            }
            let (l, a) = texel(x, y);
            total += ((l - sum_l / 9.0).abs() + (a - sum_a / 9.0).abs()) as f64;
        }
    }
    (total / (w * h) as f64) as f32
}

/// How far, on average, each texel's brightness and alpha (as in [`fine_detail`]) lie from
/// their means over the whole texture.
pub fn spread(img: &Rgba) -> f32 {
    let n = (img.pixels.len() / 4).max(1) as f64;
    let values: Vec<(f64, f64)> = img
        .pixels
        .chunks_exact(4)
        .map(|p| {
            let a = p[3] as f64 / 255.0;
            (a * (0.299 * p[0] as f64 + 0.587 * p[1] as f64 + 0.114 * p[2] as f64), p[3] as f64)
        })
        .collect();
    let (mean_l, mean_a) = values.iter().fold((0.0, 0.0), |(l, a), v| (l + v.0 / n, a + v.1 / n));
    values.iter().map(|(l, a)| (l - mean_l).abs() + (a - mean_a).abs()).sum::<f64>() as f32 / n as f32
}

/// Compares `copy`, four times `original`'s size, with `original`.
pub fn measure(original: &Rgba, copy: &Rgba, wrap: (Wrap, Wrap)) -> Measure {
    let small = down4(copy);
    let plain = down4(&bilinear(original, 4, wrap));
    let detail = fine_detail(original);
    let magnified = fine_detail(&plain);
    let kept = if magnified > 0.0 { fine_detail(&small) / magnified } else { 1.0 };
    let difference = mean_difference(original, &small);
    let spread = spread(original);
    Measure {
        detail,
        kept,
        difference,
        excess: difference - mean_difference(original, &plain),
        noise: if spread > 0.0 { detail / spread } else { 0.0 },
        shape: shape_lost(original, copy),
        hard: hardened(original, copy),
    }
}

/// `copy` made true to `original`: what it changed over areas (colour, brightness, alpha) is
/// put back everywhere, and where it smoothed away the original's fine detail, that comes back
/// too. Err when the copy is refused (see [`Measure::refusal`]): the game then keeps the original.
pub fn true_to(original: &Rgba, copy: Rgba, kind: Kind, wrap: (Wrap, Wrap)) -> Result<Rgba, Refusal> {
    let (w, h) = (original.width as usize, original.height as usize);
    if (copy.width as usize, copy.height as usize) != (w * 4, h * 4) {
        return Err(Refusal::Size);
    }
    let m = measure(original, &copy, wrap);
    if let Some(refusal) = m.refusal() {
        return Err(refusal);
    }
    // Alpha that is only clear or opaque stays as sharp as the network drew it.
    let fix_alpha = kind.alpha == Alpha::Smooth;
    let small = down4(&copy);
    // What the copy misses, per texel and channel, and how much each difference counts: a colour
    // counts as much as it is seen in both (where either is clear, the colour is anyone's).
    let mut missing = vec![0.0f32; w * h * 4];
    let mut weight = vec![0.0f32; w * h * 4];
    for (i, (m, wt)) in missing.chunks_exact_mut(4).zip(weight.chunks_exact_mut(4)).enumerate() {
        let (o, s) = (&original.pixels[i * 4..i * 4 + 4], &small.pixels[i * 4..i * 4 + 4]);
        let alpha = o[3] as f32 - s[3] as f32;
        if kind.intensity {
            // One value per texel, shown as colour and alpha alike (always smooth alpha).
            m.fill(alpha);
            wt.fill(1.0);
            continue;
        }
        let seen = o[3].min(s[3]) as f32 / 255.0;
        for c in 0..3 {
            m[c] = o[c] as f32 - s[c] as f32;
            wt[c] = seen;
        }
        if fix_alpha {
            m[3] = alpha;
            wt[3] = 1.0;
        }
    }
    // Over areas: the weighted mean of the differences around each texel, fading out where
    // little around it is seen (a lone, nearly clear texel does not set a colour on its own).
    let weighted: Vec<f32> = missing.iter().zip(&weight).map(|(m, w)| m * w).collect();
    let (sum, total) = (smooth(&weighted, w, h, wrap), smooth(&weight, w, h, wrap));
    let mut add: Vec<f32> =
        sum.iter().zip(&total).map(|(s, t)| if *t > 1e-6 { s / t * (t / SEEN).min(1.0) } else { 0.0 }).collect();
    if m.kept < GRAIN_LOST {
        // The fine part too, beyond compression noise.
        for ((a, &all), &wt) in add.iter_mut().zip(&missing).zip(&weight) {
            let fine = all - *a;
            *a += wt * fine * ((fine.abs() - NOISE) / NOISE).clamp(0.0, 1.0);
        }
    }
    let add = magnify(&add, w, h, wrap);
    let mut out = copy;
    for (i, (p, d)) in out.pixels.chunks_exact_mut(4).zip(add.chunks_exact(4)).enumerate() {
        if p[3] == 0 && !fix_alpha {
            continue;
        }
        for c in 0..4 {
            p[c] = (p[c] as f32 + d[c]).round().clamp(0.0, 255.0) as u8;
        }
        // A texel made see-through over the original's filler is black, as the game has it.
        let under = ((i / (w * 4)) / 4 * w + (i % (w * 4)) / 4) * 4;
        if kind.cmpr && p[3] == 0 && filler(&original.pixels[under..under + 4]) {
            p[..3].fill(0);
        }
    }
    Ok(out)
}

/// A 3x3 binomial blur of four-channel values, edges as the texture repeats.
fn smooth(v: &[f32], w: usize, h: usize, wrap: (Wrap, Wrap)) -> Vec<f32> {
    let pass = |v: &[f32], horizontal: bool| {
        let mut out = vec![0.0f32; v.len()];
        for y in 0..h {
            for x in 0..w {
                for (offset, weight) in [(-1i64, 0.25f32), (0, 0.5), (1, 0.25)] {
                    let (sx, sy) = if horizontal {
                        (wrap_index(x as i64 + offset, w as i64, wrap.0) as usize, y)
                    } else {
                        (x, wrap_index(y as i64 + offset, h as i64, wrap.1) as usize)
                    };
                    for c in 0..4 {
                        out[(y * w + x) * 4 + c] += weight * v[(sy * w + sx) * 4 + c];
                    }
                }
            }
        }
        out
    };
    pass(&pass(v, true), false)
}

/// Four-channel values four times larger, bilinearly, edges as the texture repeats.
fn magnify(v: &[f32], w: usize, h: usize, wrap: (Wrap, Wrap)) -> Vec<f32> {
    let mut out = Vec::with_capacity(v.len() * 16);
    for oy in 0..h * 4 {
        let fy = (oy as f32 + 0.5) / 4.0 - 0.5;
        let y0 = fy.floor();
        let ty = fy - y0;
        let ya = wrap_index(y0 as i64, h as i64, wrap.1) as usize;
        let yb = wrap_index(y0 as i64 + 1, h as i64, wrap.1) as usize;
        for ox in 0..w * 4 {
            let fx = (ox as f32 + 0.5) / 4.0 - 0.5;
            let x0 = fx.floor();
            let tx = fx - x0;
            let xa = wrap_index(x0 as i64, w as i64, wrap.0) as usize;
            let xb = wrap_index(x0 as i64 + 1, w as i64, wrap.0) as usize;
            for c in 0..4 {
                let at = |x: usize, y: usize| v[(y * w + x) * 4 + c];
                let top = at(xa, ya) * (1.0 - tx) + at(xb, ya) * tx;
                let bottom = at(xa, yb) * (1.0 - tx) + at(xb, yb) * tx;
                out.push(top * (1.0 - ty) + bottom * ty);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPEAT: (Wrap, Wrap) = (Wrap::Repeat, Wrap::Repeat);
    const OPAQUE: Kind = Kind { gray: false, intensity: false, alpha: Alpha::Opaque, cmpr: false, glyphs: false, drawn: false };

    /// A 16x16 opaque texture: a mid colour with a fine checker of +-`grain`.
    fn grainy(grain: i32) -> Rgba {
        let mut pixels = Vec::new();
        for y in 0..16 {
            for x in 0..16 {
                let v = (128 + if (x + y) % 2 == 0 { grain } else { -grain }) as u8;
                pixels.extend_from_slice(&[v, v / 2, 64, 255]);
            }
        }
        Rgba { width: 16, height: 16, pixels }
    }

    fn flat(width: u32, height: u32, p: [u8; 4]) -> Rgba {
        Rgba { width, height, pixels: p.repeat((width * height) as usize) }
    }

    #[test]
    fn a_faithful_copy_is_left_alone() {
        let original = flat(8, 8, [10, 200, 30, 255]);
        let copy = flat(32, 32, [10, 200, 30, 255]);
        let out = true_to(&original, copy.clone(), OPAQUE, REPEAT).unwrap();
        assert_eq!(out.pixels, copy.pixels);
    }

    #[test]
    fn noise_keeps_the_original() {
        // Texel-to-texel noise, and a smooth copy of it.
        let mut original = flat(16, 16, [0, 0, 0, 255]);
        for (i, p) in original.pixels.chunks_exact_mut(4).enumerate() {
            let v = ((i * 7919 + 13) % 251) as u8;
            p[..3].fill(v);
        }
        let copy = flat(64, 64, [125, 125, 125, 255]);
        assert_eq!(true_to(&original, copy, OPAQUE, REPEAT).err(), Some(Refusal::Noise));
    }

    #[test]
    fn a_shifted_colour_is_put_back() {
        let original = flat(8, 8, [100, 100, 100, 255]);
        let copy = flat(32, 32, [104, 97, 100, 255]);
        let out = true_to(&original, copy, OPAQUE, REPEAT).unwrap();
        assert!(out.pixels.chunks_exact(4).all(|p| p == [100, 100, 100, 255]));
    }

    #[test]
    fn smoothed_grain_comes_back() {
        let original = grainy(12);
        // The network's copy: the grain's mean colour, flat.
        let copy = flat(64, 64, [128, 64, 64, 255]);
        assert!(measure(&original, &copy, REPEAT).kept < GRAIN_LOST);
        let out = true_to(&original, copy, OPAQUE, REPEAT).unwrap();
        // As much grain as the original simply magnified.
        let kept = measure(&original, &out, REPEAT).kept;
        assert!((0.9..1.1).contains(&kept), "{kept}");
    }

    #[test]
    fn faint_noise_stays_removed() {
        let original = grainy(1);
        let copy = flat(64, 64, [128, 64, 64, 255]);
        let out = true_to(&original, copy.clone(), OPAQUE, REPEAT).unwrap();
        assert_eq!(out.pixels, copy.pixels);
    }

    #[test]
    fn a_redrawn_texture_is_refused() {
        // A dim texture with a faint band, drawn bright and flat.
        let mut original = flat(16, 16, [40, 40, 40, 255]);
        for p in original.pixels.chunks_exact_mut(4).skip(5 * 16).take(6 * 16) {
            p[..3].copy_from_slice(&[60, 60, 60]);
        }
        let copy = flat(64, 64, [250, 250, 250, 255]);
        assert_eq!(true_to(&original, copy, OPAQUE, REPEAT).err(), Some(Refusal::Redrawn));
    }

    #[test]
    fn a_dropped_line_does_not_tint_its_neighbours() {
        // Clear texels, a short opaque red line in column 9 and an opaque blue block from
        // column 10. The network's cut-out alpha dropped the line.
        let red = [200, 50, 50, 255];
        let blue = [50, 50, 200, 255];
        let mut original = flat(16, 16, [0, 0, 0, 0]);
        for y in 0..16 {
            for x in 0..16 {
                let p = &mut original.pixels[(y * 16 + x) * 4..][..4];
                if x == 9 && (6..10).contains(&y) {
                    p.copy_from_slice(&red);
                } else if x >= 10 {
                    p.copy_from_slice(&blue);
                }
            }
        }
        let mut copy = flat(64, 64, [0, 0, 0, 0]);
        for y in 0..64 {
            for x in 40..64 {
                copy.pixels[(y * 64 + x) * 4..][..4].copy_from_slice(&blue);
            }
        }
        let kind = Kind { alpha: Alpha::Binary, cmpr: true, ..OPAQUE };
        let out = true_to(&original, copy.clone(), kind, REPEAT).unwrap();
        for y in 0..64 {
            for x in 40..64 {
                let i = (y * 64 + x) * 4;
                assert_eq!(out.pixels[i..i + 4], copy.pixels[i..i + 4], "at {x},{y}");
            }
        }
    }

    #[test]
    fn only_filler_is_black_under_a_texel_made_see_through() {
        // Smooth alpha over CMPR, all of it see-through: the left half green (a colour of the
        // picture's), the right half filler. The copy has a colour on both halves.
        let mut original = flat(8, 8, [0, 0, 0, 0]);
        let mut copy = flat(32, 32, [6, 6, 6, 0]);
        for y in 0..8 {
            for x in 0..4 {
                original.pixels[(y * 8 + x) * 4..][..4].copy_from_slice(&[74, 170, 24, 0]);
            }
        }
        for y in 0..32 {
            for x in 0..16 {
                copy.pixels[(y * 32 + x) * 4..][..4].copy_from_slice(&[70, 165, 28, 0]);
            }
        }
        let kind = Kind { alpha: Alpha::Smooth, cmpr: true, ..OPAQUE };
        let out = true_to(&original, copy, kind, REPEAT).unwrap();
        for (i, p) in out.pixels.chunks_exact(4).enumerate() {
            let (x, y) = (i % 32, i / 32);
            assert_eq!(p[3], 0);
            if x < 16 {
                assert_eq!(p[..3], [70, 165, 28], "the colour under a see-through texel changed at {x},{y}");
            } else {
                assert_eq!(p[..3], [0, 0, 0], "filler kept a colour at {x},{y}");
            }
        }
    }

    #[test]
    fn a_nearly_clear_texel_alone_changes_little() {
        // Clear everywhere but one texel at alpha 2, whose colour the copy has wrong.
        let mut original = flat(16, 16, [0, 0, 0, 0]);
        original.pixels[(8 * 16 + 8) * 4..][..4].copy_from_slice(&[250, 250, 250, 2]);
        let mut copy = flat(64, 64, [0, 0, 0, 0]);
        for y in 32..36 {
            for x in 32..36 {
                copy.pixels[(y * 64 + x) * 4..][..4].copy_from_slice(&[10, 10, 10, 2]);
            }
        }
        let kind = Kind { alpha: Alpha::Smooth, ..OPAQUE };
        let out = true_to(&original, copy, kind, REPEAT).unwrap();
        let shift = out.pixels.chunks_exact(4).map(|p| p[0]).max().unwrap();
        assert!(shift < 25, "{shift}");
    }

    #[test]
    fn a_small_cut_out_gets_its_whole_correction() {
        // A 2x2 opaque island in clear texels; the copy has its colour 30 too red.
        let mut original = flat(16, 16, [0, 0, 0, 0]);
        let mut copy = flat(64, 64, [0, 0, 0, 0]);
        for y in 7..9 {
            for x in 7..9 {
                original.pixels[(y * 16 + x) * 4..][..4].copy_from_slice(&[100, 100, 100, 255]);
            }
        }
        for y in 28..36 {
            for x in 28..36 {
                copy.pixels[(y * 64 + x) * 4..][..4].copy_from_slice(&[130, 100, 100, 255]);
            }
        }
        let kind = Kind { alpha: Alpha::Binary, ..OPAQUE };
        let out = true_to(&original, copy, kind, REPEAT).unwrap();
        for y in 28..36 {
            for x in 28..36 {
                let red = out.pixels[(y * 64 + x) * 4];
                assert!(red.abs_diff(100) <= 1, "{red} at {x},{y}");
            }
        }
    }

    #[test]
    fn a_grating_that_lost_its_bars_and_a_glow_made_hard_are_told() {
        // Bars two texels wide, eight apart, and a copy without every other one.
        let bars = |scale: u32, every: u32| {
            let pixels = (0..(32 * scale) * (32 * scale)).flat_map(|i| {
                let x = i % (32 * scale) / scale;
                [90, 60, 30, if x % 8 < 2 && (x / 8) % every == 0 { 255 } else { 0 }]
            });
            Rgba { width: 32 * scale, height: 32 * scale, pixels: pixels.collect() }
        };
        assert_eq!(shape_lost(&bars(1, 1), &bars(4, 1)), 0.0);
        assert!((shape_lost(&bars(1, 1), &bars(4, 2)) - 0.5).abs() < 0.01);
        assert_eq!(shape_lost(&flat(32, 32, [1, 2, 3, 255]), &flat(128, 128, [1, 2, 3, 255])), 0.0);
        // A ramp, the same ramp drawn finer, and a step in its place.
        let across = |scale: u32, at: &dyn Fn(f32) -> f32| {
            let w = 32 * scale;
            let pixels = (0..w * w).flat_map(|i| [at((i % w) as f32 / scale as f32) as u8; 4]);
            Rgba { width: w, height: w, pixels: pixels.collect() }
        };
        let (ramp, step) = (|x: f32| 8.0 * x, |x: f32| if x < 16.0 { 60.0 } else { 190.0 });
        assert!(hardened(&across(1, &ramp), &across(4, &ramp)) < 1.6);
        assert!(hardened(&across(1, &ramp), &across(4, &step)) > 4.0);
    }

    #[test]
    fn a_copy_of_another_scale_is_refused() {
        let original = flat(8, 8, [10, 200, 30, 255]);
        let copy = flat(16, 16, [10, 200, 30, 255]);
        assert_eq!(true_to(&original, copy, OPAQUE, REPEAT).err(), Some(Refusal::Size));
    }

    #[test]
    fn sharp_alpha_stays_sharp() {
        let mut original = flat(8, 8, [200, 0, 0, 255]);
        original.pixels[3] = 0;
        let mut copy = flat(32, 32, [200, 0, 0, 255]);
        copy.pixels[3] = 0;
        let kind = Kind { alpha: Alpha::Binary, ..OPAQUE };
        let out = true_to(&original, copy, kind, REPEAT).unwrap();
        assert!(out.pixels.chunks_exact(4).all(|p| p[3] == 0 || p[3] == 255));
    }
}
