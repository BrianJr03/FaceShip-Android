//! HDR output: the numbers, worked out here as `shaders/present.wgsl` works them out on the GPU,
//! so that tests and dumped pictures can be checked against them.
//!
//! The game's picture is a display signal: its colours are the gamma-encoded values a television
//! shows, and white is as bright as the picture gets. With HDR on the render target keeps more
//! than white: its colour channels hold the signal divided by [`HEADROOM`], so where the game
//! adds light to light (its own bloom, glows drawn over bright things, sparkles over a sun) the
//! sum is kept instead of being cut off at white. Everything up to white is the signal the game
//! always made, and is shown as an SDR screen shows it, with white at the paper-white setting;
//! what is over white goes on up the same curve, and is eased into the screen's peak.

/// What the render target's colour channels are divided by while HDR is on: a signal of up to
/// eight times white fits. Through the display's gamma that is 97 times paper white's
/// brightness, more than any screen's peak over any paper white.
pub const HEADROOM: f32 = 8.0;

/// The display gamma the game's signal is decoded with: a television's, not sRGB's piecewise
/// curve, which lifts the darkest shades (the grey blacks Windows gives SDR programs in HDR).
pub const GAMMA: f32 = 2.2;

/// The brightest a PQ signal can say, in nits.
pub const PQ_MAX: f32 = 10_000.0;

/// How the signal becomes light: the settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tone {
    /// The brightness of the signal's white (the interface, a white wall in the game), in nits.
    pub paper: f32,
    /// The brightest the screen shows, in nits.
    pub peak: f32,
    /// Lifts (above 0) or crushes (below) the darkest shades, as a share of paper white added
    /// at black: see [`Tone::black_level`].
    pub black: f32,
}

/// The shades a black-level change reaches: up to this share of paper white's brightness.
const BLACK_REACH: f32 = 0.1;

impl Tone {
    /// With the peak no lower than paper white, and both within what PQ can say.
    pub fn new(paper: f32, peak: f32, black: f32) -> Tone {
        let paper = if paper.is_finite() { paper.clamp(1.0, PQ_MAX) } else { 200.0 };
        let peak = if peak.is_finite() { peak.clamp(paper, PQ_MAX) } else { paper };
        let black = if black.is_finite() { black.clamp(-BLACK_REACH, BLACK_REACH) } else { 0.0 };
        Tone { paper, peak, black }
    }

    /// The black-level setting's step `steps` (-50 to 50) as a share of paper white.
    pub fn black_from_steps(steps: i32) -> f32 {
        steps.clamp(-50, 50) as f32 * 0.0002
    }

    /// Brightness `l` (1 = paper white) with the black level applied: the setting is added at
    /// black and fades out to nothing at a tenth of paper white, so only shadows move.
    pub fn black_level(&self, l: f32) -> f32 {
        let fade = (1.0 - l / BLACK_REACH).max(0.0);
        (l + self.black * fade * fade).max(0.0)
    }

    /// The brightness, in nits, shown for `nits` of the signal: as it is up to paper white, and
    /// above it eased towards the peak, which it never passes.
    pub fn shoulder(&self, nits: f32) -> f32 {
        let room = self.peak - self.paper;
        if nits <= self.paper || room <= 0.0 {
            return nits.min(self.peak);
        }
        self.paper + room * (1.0 - (-(nits - self.paper) / room).exp())
    }

    /// The light, in nits a channel (BT.709 primaries), shown for the signal `rgb` (gamma
    /// encoded, 1 = white). The channels keep their proportions: the brightest one is eased
    /// into the peak and the others follow it.
    pub fn nits(&self, rgb: [f32; 3]) -> [f32; 3] {
        let linear = rgb.map(|v| self.black_level(v.max(0.0).powf(GAMMA)) * self.paper);
        let most = linear[0].max(linear[1]).max(linear[2]);
        if most <= self.paper {
            return linear;
        }
        let k = self.shoulder(most) / most;
        linear.map(|v| v * k)
    }

    /// The signal (gamma encoded, 1 = white) that [`Tone::nits`] would show as `nits` if nothing
    /// eased it: what the interface is laid over, in the units it is drawn in.
    pub fn signal(&self, nits: [f32; 3]) -> [f32; 3] {
        nits.map(|n| (n.max(0.0) / self.paper).powf(1.0 / GAMMA))
    }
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

/// What goes to an HDR10 swapchain for the signal `rgb`: PQ of its light in BT.2020 primaries.
pub fn hdr10(tone: &Tone, rgb: [f32; 3]) -> [f32; 3] {
    bt2020(tone.nits(rgb)).map(pq)
}

/// What goes to an scRGB swapchain for the signal `rgb`: its light in BT.709 primaries, 1 for
/// each 80 nits.
pub fn scrgb(tone: &Tone, rgb: [f32; 3]) -> [f32; 3] {
    tone.nits(rgb).map(|n| n / 80.0)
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

    #[test]
    fn white_is_paper_white_and_nothing_passes_the_peak() {
        let tone = Tone::new(200.0, 1000.0, 0.0);
        // Up to white the signal is shown as an SDR screen of that brightness shows it.
        assert!(close(tone.nits([1.0; 3])[0], 200.0, 0.01));
        assert!(close(tone.nits([0.5; 3])[0], 200.0 * 0.5f32.powf(2.2), 0.01));
        assert_eq!(tone.nits([0.0; 3]), [0.0; 3]);
        // Over white it goes on up, never past the peak, and never down.
        let mut last = 200.0;
        for step in 1..=70 {
            let v = 1.0 + step as f32 * 0.1;
            let n = tone.nits([v; 3])[0];
            // (Close under the peak the steps are finer than a float tells apart.)
            assert!((n > last || n > 999.0) && n >= last - 0.001 && n <= 1000.0, "{v}: {n} after {last}");
            last = n;
        }
        assert!(last > 990.0, "the whole range is used: {last}");
        // No kink at white: just over it is just over paper white.
        assert!(close(tone.nits([1.001; 3])[0], 200.0 * 1.001f32.powf(2.2), 0.01));
        // The brightest channel is eased, the others keep their share of it.
        let [r, g, b] = tone.nits([3.0, 1.5, 0.0]);
        let [r0, g0, _] = [3.0f32.powf(2.2) * 200.0, 1.5f32.powf(2.2) * 200.0, 0.0];
        assert!(r <= 1000.0 && close(g / r, g0 / r0, 1e-4) && b == 0.0);
    }

    #[test]
    fn a_peak_under_paper_white_is_paper_white() {
        let tone = Tone::new(480.0, 400.0, 0.0);
        assert_eq!((tone.paper, tone.peak), (480.0, 480.0));
        assert!(close(tone.nits([2.0; 3])[0], 480.0, 0.01));
        assert_eq!(Tone::new(f32::NAN, f32::NAN, f32::NAN), Tone { paper: 200.0, peak: 200.0, black: 0.0 });
    }

    #[test]
    fn the_black_level_moves_shadows_only() {
        let lifted = Tone::new(200.0, 1000.0, Tone::black_from_steps(10));
        let crushed = Tone::new(200.0, 1000.0, Tone::black_from_steps(-10));
        assert!(close(lifted.nits([0.0; 3])[0], 0.4, 1e-4));
        assert_eq!(crushed.nits([0.0; 3])[0], 0.0);
        assert_eq!(crushed.nits([0.03; 3])[0], 0.0);
        // From a tenth of paper white up, nothing changes.
        for v in [0.36, 0.5, 1.0, 2.0] {
            let plain = Tone::new(200.0, 1000.0, 0.0).nits([v; 3])[0];
            assert_eq!(lifted.nits([v; 3])[0], plain);
            assert_eq!(crushed.nits([v; 3])[0], plain);
        }
        // And brighter shades stay brighter.
        let mut last = -1.0;
        for step in 0..=40 {
            let n = lifted.nits([step as f32 * 0.01; 3])[0];
            assert!(n > last);
            last = n;
        }
        assert_eq!(Tone::black_from_steps(500), Tone::black_from_steps(50));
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
        let tone = Tone::new(203.0, 1000.0, 0.0);
        // HDR10: white at 203 nits is 58% of the signal (code 594 of 1023), in all three channels.
        let white = hdr10(&tone, [1.0; 3]);
        assert!(white.iter().all(|c| close(c * 1023.0, 594.0, 1.0)), "{white:?}");
        // scRGB: 203 / 80.
        assert!(close(scrgb(&tone, [1.0; 3])[1], 2.5375, 1e-4));
        // The signal the interface is laid over, back from nits.
        assert!(close(tone.signal([203.0; 3])[0], 1.0, 1e-5));
        assert!(close(tone.signal(tone.nits([0.4; 3]))[2], 0.4, 1e-5));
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
