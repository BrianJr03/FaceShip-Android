//! HDR output: the numbers, worked out here as `shaders/present.wgsl` works them out on the GPU,
//! so that tests and dumped pictures can be checked against them.
//!
//! The game's picture is a display signal: its colours are the gamma-encoded values a television
//! shows, and white is as bright as the picture gets. With HDR on the render target keeps more
//! than white: its colour channels hold the signal divided by [`HEADROOM`], so where the game
//! adds light to light (its own bloom, glows drawn over bright things, sparkles over a sun) the
//! sum is kept instead of being cut off at white.
//!
//! The picture is made of two things that are shown differently ([`Tone`]):
//!
//! - The world (the 3D scene, its sky and its effects). Its brightness is set by the midpoint: at
//!   1 its white is HDR's reference white, 203 nits, and its middle grey 37 nits. Its colours are
//!   the console's; the brightest of them (from half of white up) are raised by the highlights
//!   setting, and the light the game adds over white goes on up from there; all of it is eased
//!   into the screen's peak, which nothing passes.
//! - The game's own interface (its HUD, menus, text and fades: what it draws flat after the
//!   world), and the port's (the settings menu). It is shown as an SDR screen would show it, with
//!   white at paper white, and is never raised.
//!
//! The renderer tells them apart by a coverage of the interface it keeps per pixel (see
//! `Renderer::hud_kind`): where the interface covers part of a pixel, the two are mixed.

/// What the render target's colour channels are divided by while HDR is on: a signal of up to
/// eight times white fits. Through the display's gamma that is 97 times white's brightness.
pub const HEADROOM: f32 = 8.0;

/// The display gamma the game's signal is decoded with: a television's, not sRGB's piecewise
/// curve, which lifts the darkest shades (the grey blacks Windows gives SDR programs in HDR).
pub const GAMMA: f32 = 2.2;

/// The brightest a PQ signal can say, in nits.
pub const PQ_MAX: f32 = 10_000.0;

/// HDR's reference white (ITU-R BT.2408), in nits: the world's white at midpoint 1.
pub const REFERENCE_WHITE: f32 = 203.0;

/// The weights of BT.709 linear light's channels in its luminance.
pub const LUMA: [f32; 3] = [0.2126, 0.7152, 0.0722];

/// Where the highlights setting begins to raise the world's colours: at half of white's
/// luminance (a grey signal of 0.73). Everything darker is shown exactly as the console's.
pub const HIGHLIGHTS_FROM: f32 = 0.5;

/// How the signal becomes light: the settings, made safe ([`Tone::new`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tone {
    /// The brightest the picture is ever shown, in nits ("max brightness").
    pub peak: f32,
    /// The brightness of the interface's white, in nits ("paper white"). Never above `peak`.
    pub paper: f32,
    /// How bright the world is: 1 puts its white at [`REFERENCE_WHITE`] ("midpoint").
    pub midpoint: f32,
    /// How much the world's brightest colours are raised, 0 (none: the console's picture) to 1
    /// (white surfaces at twice the world's white).
    pub highlights: f32,
    /// More colour in the world, 0 (the console's colours) to 1 (half as much again).
    pub saturation: f32,
}

impl Default for Tone {
    fn default() -> Tone {
        Tone::new(1000.0, REFERENCE_WHITE, 1.0, 0.4, 0.0)
    }
}

impl Tone {
    /// The settings, each made safe: a peak from 80 to 10,000 nits (1000 if not a number), paper
    /// white from 1 nit to the peak, a midpoint from 0.05 to 5, highlights and saturation 0 to 1.
    pub fn new(peak: f32, paper: f32, midpoint: f32, highlights: f32, saturation: f32) -> Tone {
        let peak = if peak.is_finite() { peak.clamp(80.0, PQ_MAX) } else { 1000.0 };
        let paper = if paper.is_finite() { paper.clamp(1.0, peak) } else { REFERENCE_WHITE.min(peak) };
        let midpoint = if midpoint.is_finite() { midpoint.clamp(0.05, 5.0) } else { 1.0 };
        let unit = |v: f32| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
        Tone { peak, paper, midpoint, highlights: unit(highlights), saturation: unit(saturation) }
    }

    /// The world's white, in nits, before its highlights are raised.
    pub fn world_white(&self) -> f32 {
        REFERENCE_WHITE * self.midpoint
    }

    /// How strongly the world's highlights are raised: 4 times the setting (so that at 1 white is
    /// raised to twice the world's white), times how much room there is between the world's
    /// white and the peak (none with less than 1.5 times, all of it from 3 times), so a dim
    /// screen shows the console's picture rather than squeezing it.
    pub fn strength(&self) -> f32 {
        let room = self.peak / self.world_white();
        4.0 * self.highlights * ((room - 1.5) / 1.5).clamp(0.0, 1.0)
    }

    /// The world's luminance `y` (1 = white) with its highlights raised: as it is up to
    /// [`HIGHLIGHTS_FROM`], then raised more the nearer it is to white (by a quarter of the
    /// strength at white), and over white by the strength more for each white more. The curve
    /// is smooth (its slope is 1 where it begins and the strength plus 1 at white, from either
    /// side) and only ever rises.
    pub fn expand(&self, y: f32) -> f32 {
        let q = self.strength();
        if y <= HIGHLIGHTS_FROM {
            y
        } else if y <= 1.0 {
            y + q * (y - HIGHLIGHTS_FROM) * (y - HIGHLIGHTS_FROM)
        } else {
            y + q * 0.25 + q * (y - 1.0)
        }
    }

    /// Where the easing into the peak begins, in nits: at the world's white as raised, but no
    /// lower than 40% of the peak and no higher than 85% of it.
    pub fn knee(&self) -> f32 {
        (self.world_white() * self.expand(1.0)).clamp(0.4 * self.peak, 0.85 * self.peak)
    }

    /// The brightest channel's `nits` eased into the peak: as it is up to the knee, then ever
    /// closer to the peak, which it never passes (the slope at the knee is 1, so there is no
    /// kink).
    pub fn ease(&self, nits: f32) -> f32 {
        let knee = self.knee();
        if nits <= knee {
            return nits;
        }
        let room = self.peak - knee;
        (knee + room * (1.0 - (-(nits - knee) / room).exp())).min(self.peak)
    }

    /// The world's light, in nits a channel (BT.709 primaries), for the signal `rgb` (gamma
    /// encoded, 1 = white, up to [`HEADROOM`]).
    pub fn world(&self, rgb: [f32; 3]) -> [f32; 3] {
        let mut c = rgb.map(|v| sane(v).min(HEADROOM).powf(GAMMA));
        if self.saturation > 0.0 {
            // Away from grey, as far as the setting says and the channels stay positive; the
            // luminance stays as it was.
            let y = luma(c);
            let least = c[0].min(c[1]).min(c[2]);
            let mut f = 1.0 + 0.5 * self.saturation;
            if least < y {
                f = f.min(y / (y - least));
            }
            c = c.map(|v| (y + f * (v - y)).max(0.0));
        }
        // The highlights: all three channels by the same factor, so the colour stays the same.
        let y = luma(c);
        let gain = if y > 1e-6 { self.expand(y) / y } else { 1.0 };
        let white = self.world_white();
        let n = c.map(|v| v * gain * white);
        // Into the peak, by the brightest channel, the others in proportion.
        let most = n[0].max(n[1]).max(n[2]);
        if most > self.knee() { n.map(|v| (v * (self.ease(most) / most)).min(self.peak)) } else { n }
    }

    /// The interface's light, in nits a channel, for the signal `rgb`: as an SDR screen shows it,
    /// white at paper white.
    pub fn interface(&self, rgb: [f32; 3]) -> [f32; 3] {
        rgb.map(|v| sane(v).min(1.0).powf(GAMMA) * self.paper)
    }

    /// The light shown for the signal `rgb` where the interface covers `cover` (0 to 1) of the
    /// pixel: the two mixed.
    pub fn nits(&self, rgb: [f32; 3], cover: f32) -> [f32; 3] {
        let cover = sane(cover).min(1.0);
        let (w, i) = (self.world(rgb), self.interface(rgb));
        [0, 1, 2].map(|c| w[c] + (i[c] - w[c]) * cover)
    }

    /// The signal (gamma encoded, 1 = paper white) of `nits`: the units the port's own interface
    /// is laid over the picture in.
    pub fn signal(&self, nits: [f32; 3]) -> [f32; 3] {
        nits.map(|n| (n.max(0.0) / self.paper).powf(1.0 / GAMMA))
    }

    /// A frame's average light as the HDR metadata says it (MaxFALL), in nits: the brighter of
    /// the interface's white and the world's raised white, at most the peak.
    pub fn average(&self) -> f32 {
        self.paper.max(self.world_white() * self.expand(1.0)).min(self.peak)
    }
}

/// `v`, or 0 where it is not a number or below 0.
fn sane(v: f32) -> f32 {
    if v.is_nan() { 0.0 } else { v.max(0.0) }
}

/// The luminance of BT.709 linear light.
pub fn luma(c: [f32; 3]) -> f32 {
    LUMA[0] * c[0] + LUMA[1] * c[1] + LUMA[2] * c[2]
}

/// BT.709 primaries to BT.2020's (linear light).
pub fn bt2020(rgb: [f32; 3]) -> [f32; 3] {
    const M: [[f32; 3]; 3] = [[0.627_404, 0.329_283, 0.043_313], [0.069_097, 0.919_540, 0.011_362], [0.016_391, 0.088_013, 0.895_595]];
    M.map(|row| row[0] * rgb[0] + row[1] * rgb[1] + row[2] * rgb[2])
}

/// BT.2020 primaries back to BT.709's.
pub fn bt709(rgb: [f32; 3]) -> [f32; 3] {
    const M: [[f32; 3]; 3] = [[1.660_491, -0.587_641, -0.072_850], [-0.124_550, 1.132_900, -0.008_349], [-0.018_151, -0.100_579, 1.118_730]];
    M.map(|row| row[0] * rgb[0] + row[1] * rgb[1] + row[2] * rgb[2])
}

const M1: f32 = 2610.0 / 16384.0;
const M2: f32 = 2523.0 / 4096.0 * 128.0;
const C1: f32 = 3424.0 / 4096.0;
const C2: f32 = 2413.0 / 4096.0 * 32.0;
const C3: f32 = 2392.0 / 4096.0 * 32.0;

/// SMPTE ST 2084 (PQ): the signal, 0 to 1, for `nits`.
pub fn pq(nits: f32) -> f32 {
    let y = (nits / PQ_MAX).clamp(0.0, 1.0).powf(M1);
    ((C1 + C2 * y) / (1.0 + C3 * y)).powf(M2)
}

/// The nits a PQ signal (0 to 1) says.
pub fn pq_nits(signal: f32) -> f32 {
    let e = signal.clamp(0.0, 1.0).powf(1.0 / M2);
    PQ_MAX * ((e - C1).max(0.0) / (C2 - C3 * e)).powf(1.0 / M1)
}

/// What goes to an HDR10 swapchain for the signal `rgb` with the interface covering `cover` of the
/// pixel: PQ of its light in BT.2020 primaries.
pub fn hdr10(tone: &Tone, rgb: [f32; 3], cover: f32) -> [f32; 3] {
    bt2020(tone.nits(rgb, cover)).map(pq)
}

/// What goes to an scRGB swapchain for the same: its light in BT.709 primaries, 1 for each 80
/// nits.
pub fn scrgb(tone: &Tone, rgb: [f32; 3], cover: f32) -> [f32; 3] {
    tone.nits(rgb, cover).map(|n| n / 80.0)
}

/// Jimenez's interleaved gradient noise at pixel (`x`, `y`), 0 to 1: what the present pass
/// dithers with, so that a 16-bit picture does not band in a 10-bit or 8-bit signal.
pub fn noise(x: f32, y: f32) -> f32 {
    (52.982_918_9 * (0.067_110_56 * x + 0.005_837_15 * y).fract()).fract()
}

/// A half-precision float's value (for reading back an scRGB picture).
pub fn half(bits: u16) -> f32 {
    let sign = if bits & 0x8000 != 0 { -1.0 } else { 1.0 };
    let (e, m) = ((bits >> 10) & 31, f32::from(bits & 1023));
    sign * match e {
        0 => m * 2f32.powi(-24),
        31 => {
            if m == 0.0 {
                f32::INFINITY
            } else {
                f32::NAN
            }
        }
        _ => (1.0 + m / 1024.0) * 2f32.powi(i32::from(e) - 15),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f32, b: f32, within: f32) -> bool {
        (a - b).abs() <= within
    }

    #[test]
    fn pq_says_the_standards_nits_and_comes_back() {
        // Reference points of ST 2084 (code values of the 10-bit full-range signal).
        assert!(close(pq(0.0), 0.0, 1e-6));
        assert!(close(pq(100.0) * 1023.0, 520.0, 0.6), "{}", pq(100.0) * 1023.0);
        assert!(close(pq(1000.0) * 1023.0, 769.0, 0.6), "{}", pq(1000.0) * 1023.0);
        assert!(close(pq(10_000.0), 1.0, 1e-6));
        for nits in [0.01, 0.5, 5.0, 80.0, 203.0, 480.0, 1000.0, 4000.0, 9999.0] {
            let back = pq_nits(pq(nits));
            assert!(close(back, nits, nits * 2e-3 + 1e-4), "{nits} came back as {back}");
        }
    }


    /// The settings the examples are worked out for: a 1000-nit screen, the interface at 240.
    fn usual() -> Tone {
        Tone::new(1000.0, 240.0, 1.0, 0.4, 0.0)
    }

    #[test]
    fn black_is_no_light_and_the_interface_is_at_paper_white() {
        for tone in [usual(), Tone::new(400.0, 100.0, 0.3, 1.0, 1.0), Tone::new(4000.0, 480.0, 3.0, 0.0, 0.5)] {
            assert_eq!(tone.nits([0.0; 3], 0.0), [0.0; 3]);
            assert_eq!(tone.nits([0.0; 3], 1.0), [0.0; 3]);
            let white = tone.nits([1.0; 3], 1.0);
            assert!(white.iter().all(|&n| close(n, tone.paper, 1e-3)), "{white:?}");
            // The interface is never raised, whatever was added to it.
            assert!(tone.nits([8.0; 3], 1.0).iter().all(|&n| close(n, tone.paper, 1e-3)));
        }
    }

    #[test]
    fn the_worked_examples() {
        let tone = usual();
        // The world's white is the reference white; the highlights' strength 1.6 (plenty of
        // room); the easing begins at 40% of the peak.
        assert!(close(tone.world_white(), 203.0, 1e-3));
        assert!(close(tone.strength(), 1.6, 1e-6));
        assert!(close(tone.knee(), 400.0, 1e-3));
        // Middle grey (18% of white's light) is 36.5 nits, as dark things are: untouched.
        assert!(close(tone.world([0.18f32.powf(1.0 / GAMMA); 3])[1], 36.54, 0.01));
        assert!(close(tone.world([0.5; 3])[0], 203.0 * 0.5f32.powf(2.2), 0.01));
        // White is raised two fifths.
        assert!(close(tone.world([1.0; 3])[2], 284.2, 0.01));
        // Twice white's signal (light the game added): 2182 nits raised, eased to 969.
        assert!(close(tone.world([2.0; 3])[0], 969.2, 0.2), "{:?}", tone.world([2.0; 3]));
        // At full highlights, white is twice the world's white.
        assert!(close(Tone::new(1000.0, 240.0, 1.0, 1.0, 0.0).world([1.0; 3])[0], 406.0, 0.01));
        // The most the target holds comes to the peak, not past it.
        let top = tone.world([HEADROOM; 3]);
        assert!(top.iter().all(|&n| n <= 1000.0 && n > 999.0), "{top:?}");
    }

    #[test]
    fn nothing_passes_the_peak_and_brighter_stays_brighter() {
        for peak in [80.0, 200.0, 400.0, 600.0, 1000.0, 3000.0, 10_000.0] {
            for midpoint in [0.05, 0.3, 1.0, 2.0, 5.0] {
                for highlights in [0.0, 0.4, 1.0] {
                    for saturation in [0.0, 1.0] {
                        let tone = Tone::new(peak, 240.0, midpoint, highlights, saturation);
                        let mut last = -1.0;
                        for step in 0..=1600 {
                            let v = step as f32 * HEADROOM / 1600.0;
                            for rgb in [[v; 3], [v, v * 0.5, 0.0], [0.0, 0.0, v], [v, 1.0, 0.2]] {
                                let n = tone.world(rgb);
                                assert!(n.iter().all(|&c| c >= 0.0 && c <= tone.peak), "{tone:?} {rgb:?} {n:?}");
                                assert!(bt2020(n).iter().all(|&c| c <= tone.peak * 1.0001), "{tone:?} {rgb:?}");
                            }
                            let grey = tone.world([v; 3])[0];
                            assert!(grey >= last - 1e-3, "{tone:?} at {v}: {grey} after {last}");
                            last = grey;
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_curves_have_no_kinks() {
        let tone = Tone::new(1000.0, 240.0, 1.0, 1.0, 0.0);
        let slope = |f: &dyn Fn(f32) -> f32, x: f32, h: f32| ((f(x + h) - f(x)) / h, (f(x) - f(x - h)) / h);
        for x in [HIGHLIGHTS_FROM, 1.0] {
            let (right, left) = slope(&|y| tone.expand(y), x, 1e-3);
            assert!(close(right, left, 0.01), "expand at {x}: {left} then {right}");
        }
        let (right, left) = slope(&|n| tone.ease(n), tone.knee(), 0.05);
        assert!(close(right, 1.0, 0.01) && close(left, 1.0, 0.01), "ease at the knee: {left} then {right}");
    }

    #[test]
    fn the_worlds_colours_are_the_consoles() {
        // Without more saturation, light is raised and eased by one factor for all three
        // channels: the chromaticity stays, whatever the brightness.
        let tone = usual();
        for rgb in [[1.0, 0.0, 0.0], [0.9, 0.6, 0.1], [0.2, 0.5, 1.0], [1.5, 1.2, 0.3], [6.0, 2.0, 0.5]] {
            let n = tone.world(rgb);
            let c = rgb.map(|v: f32| v.powf(GAMMA));
            for (i, j) in [(0, 1), (1, 2), (0, 2)] {
                if c[j] > 1e-4 {
                    assert!(close(n[i] / n[j], c[i] / c[j], 1e-3 * (c[i] / c[j]).max(1.0)), "{rgb:?}: {n:?}");
                }
            }
        }
        // A pure red is too dark to be raised: it is the console's red at the world's white.
        assert_eq!(tone.world([1.0, 0.0, 0.0]), [203.0, 0.0, 0.0]);
        // Without highlights, the world is the console's picture with white at the reference.
        let plain = Tone::new(1000.0, 240.0, 1.0, 0.0, 0.0);
        assert!(close(plain.world([1.0; 3])[0], 203.0, 1e-3));
    }

    #[test]
    fn saturation_adds_colour_only() {
        let more = Tone::new(1000.0, 240.0, 1.0, 0.0, 1.0);
        let plain = Tone::new(1000.0, 240.0, 1.0, 0.0, 0.0);
        for rgb in [[0.9, 0.6, 0.1], [0.2, 0.5, 0.9], [1.0, 0.0, 0.0], [0.5; 3]] {
            let (a, b) = (more.world(rgb), plain.world(rgb));
            // The same luminance, no channel below 0, greys stay grey.
            assert!(close(luma(a), luma(b), 1e-3 * luma(b).max(1.0)), "{rgb:?}");
            assert!(a.iter().all(|&c| c >= 0.0));
            if rgb[0] == rgb[1] {
                assert_eq!(a, b);
            }
        }
        // Half as much colour again where there is room for it.
        let (a, b) = (more.world([0.7, 0.6, 0.5]), plain.world([0.7, 0.6, 0.5]));
        assert!(close((a[0] - luma(a)) / (b[0] - luma(b)), 1.5, 1e-3));
    }

    #[test]
    fn a_dim_screen_shows_the_consoles_picture_rather_than_squeezing_it() {
        // Less than one and a half times the world's white of room: nothing is raised.
        let tone = Tone::new(300.0, 200.0, 1.0, 1.0, 0.0);
        assert_eq!(tone.strength(), 0.0);
        assert!(close(tone.world([1.0; 3])[0], 203.0, 1e-3));
        // Paper white over the peak is the peak; the peak's floor and bad numbers.
        let tone = Tone::new(400.0, 480.0, 1.0, 0.4, 0.0);
        assert_eq!(tone.paper, 400.0);
        assert_eq!(Tone::new(f32::NAN, f32::NAN, f32::NAN, f32::NAN, f32::INFINITY), Tone::new(1000.0, 203.0, 1.0, 0.0, 0.0));
        assert_eq!(Tone::new(5.0, 1.0, 0.0, -1.0, -1.0).peak, 80.0);
        // A signal that is not a number shows as black.
        assert_eq!(usual().nits([f32::NAN, f32::NAN, f32::NAN], f32::NAN), [0.0; 3]);
    }

    #[test]
    fn the_interface_mixes_in_by_its_cover() {
        let tone = usual();
        let world = tone.world([0.8; 3]);
        let half = tone.nits([0.8; 3], 0.5);
        let ui = tone.interface([0.8; 3]);
        assert!(close(half[0], (world[0] + ui[0]) / 2.0, 1e-3));
    }

    #[test]
    fn the_two_sets_of_primaries_turn_into_each_other() {
        for rgb in [[1.0, 1.0, 1.0], [1.0, 0.0, 0.0], [0.2, 0.7, 0.1], [0.0, 0.0, 3.0]] {
            let back = bt709(bt2020(rgb));
            for c in 0..3 {
                assert!(close(back[c], rgb[c], 2e-4), "{rgb:?} came back as {back:?}");
            }
        }
        // White stays white.
        let white = bt2020([1.0; 3]);
        assert!(white.iter().all(|c| close(*c, 1.0, 1e-5)));
    }

    #[test]
    fn what_goes_to_the_screen_for_white() {
        let tone = Tone::new(1000.0, 203.0, 1.0, 0.0, 0.0);
        // HDR10: white at 203 nits is 58% of the signal (code 594 of 1023), in all three
        // channels, for the world and the interface alike.
        for cover in [0.0, 1.0] {
            let white = hdr10(&tone, [1.0; 3], cover);
            assert!(white.iter().all(|c| close(c * 1023.0, 594.0, 1.0)), "{white:?}");
        }
        // scRGB: 203 / 80.
        assert!(close(scrgb(&tone, [1.0; 3], 1.0)[1], 2.5375, 1e-4));
        // The signal the port's interface is laid over, back from nits.
        assert!(close(tone.signal([203.0; 3])[0], 1.0, 1e-5));
        assert!(close(tone.signal(tone.nits([0.4; 3], 1.0))[2], 0.4, 1e-5));
    }

    #[test]
    fn halves_read_back() {
        assert_eq!(half(0x3C00), 1.0);
        assert_eq!(half(0xC000), -2.0);
        assert_eq!(half(0x0000), 0.0);
        assert!(close(half(0x4144), 2.6328125, 1e-6));
        assert!(half(0x7C00).is_infinite());
    }

    #[test]
    fn the_noise_is_spread_evenly() {
        let mut sum = 0.0;
        let mut buckets = [0u32; 8];
        for y in 0..64 {
            for x in 0..64 {
                let n = noise(x as f32 + 0.5, y as f32 + 0.5);
                assert!((0.0..1.0).contains(&n));
                sum += n;
                buckets[(n * 8.0) as usize] += 1;
            }
        }
        assert!(close(sum / 4096.0, 0.5, 0.02));
        assert!(buckets.iter().all(|&b| b > 400 && b < 620), "{buckets:?}");
    }
}
