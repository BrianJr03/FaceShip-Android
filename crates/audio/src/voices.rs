//! One-shot sounds played over the game's own, such as the settings menu's ticks and blips.
//!
//! They are mixed into the output after the game's samples have been brought to the device's
//! rate, so they take the same master volume and never touch the game's queue.

use crate::resample::Frame;
use std::sync::Arc;

/// Most sounds heard at once, and most waiting to start. Another one is dropped.
pub const MAX_VOICES: usize = 8;

/// A sound waiting to be played: mono samples (-1.0 to 1.0) recorded at `rate` frames a second.
pub struct OneShot {
    pub samples: Arc<[f32]>,
    pub rate: f32,
    pub gain: f32,
}

struct Voice {
    sound: OneShot,
    position: f64,
    /// Frames of the sound to move on for each device frame.
    step: f64,
}

#[derive(Default)]
pub struct Voices {
    playing: Vec<Voice>,
}

/// Where the sum of the game's sound and what is played over it is bent so that it never reaches
/// full scale: below it nothing changes, above it the level approaches 1.0 smoothly.
const KNEE: f32 = 0.8;

pub(crate) fn limit(x: f32) -> f32 {
    let over = x.abs() - KNEE;
    if over <= 0.0 { x } else { (KNEE + (1.0 - KNEE) * (over / (1.0 - KNEE)).tanh()).copysign(x) }
}

impl Voices {
    /// Starts `sound` for a device that plays `device_rate` frames a second; a sound that cannot
    /// be played (empty, no rate) or comes when all voices are taken is dropped.
    pub fn start(&mut self, sound: OneShot, device_rate: u32) {
        let playable = sound.samples.len() > 1 && sound.rate.is_finite() && sound.rate > 0.0 && sound.gain.is_finite() && device_rate > 0;
        if playable && self.playing.len() < MAX_VOICES {
            let step = sound.rate as f64 / device_rate as f64;
            self.playing.push(Voice { sound, position: 0.0, step });
        }
    }

    pub fn is_empty(&self) -> bool {
        self.playing.is_empty()
    }

    /// Adds every voice to `out`, scaled by `volume`, and ends those that have played out.
    pub fn mix(&mut self, out: &mut [Frame], volume: f32) {
        if self.playing.is_empty() {
            return;
        }
        for frame in out.iter_mut() {
            let mut sum = 0.0;
            for voice in &mut self.playing {
                let samples = &voice.sound.samples;
                let i = voice.position as usize;
                if i + 1 < samples.len() {
                    let t = (voice.position - i as f64) as f32;
                    sum += (samples[i] + (samples[i + 1] - samples[i]) * t) * voice.sound.gain;
                }
                voice.position += voice.step;
            }
            *frame = [limit(frame[0] + sum * volume), limit(frame[1] + sum * volume)];
        }
        self.playing.retain(|v| (v.position as usize) + 1 < v.sound.samples.len());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(len: usize, level: f32, rate: f32, gain: f32) -> OneShot {
        OneShot { samples: vec![level; len].into(), rate, gain }
    }

    #[test]
    fn a_sound_is_added_to_the_game_scaled_by_gain_and_volume_then_ends() {
        let mut voices = Voices::default();
        voices.start(tone(100, 0.5, 48_000.0, 0.5), 48_000);
        let mut out = vec![[0.1, -0.1]; 150];
        voices.mix(&mut out, 0.5);
        // 0.5 * gain 0.5 * volume 0.5 over the game's 0.1.
        assert!((out[10][0] - 0.225).abs() < 1e-6 && (out[10][1] - 0.025).abs() < 1e-6, "{:?}", out[10]);
        assert_eq!(out[120], [0.1, -0.1], "after the sound the game is left as it was");
        assert!(voices.playing.is_empty());
    }

    #[test]
    fn a_sound_is_played_at_the_pitch_it_was_recorded_at() {
        let mut voices = Voices::default();
        let ramp: Arc<[f32]> = (0..100).map(|i| i as f32 / 100.0).collect();
        // Recorded at half the device's rate: each sample lasts two device frames.
        voices.start(OneShot { samples: ramp, rate: 24_000.0, gain: 1.0 }, 48_000);
        let mut out = vec![[0.0; 2]; 40];
        voices.mix(&mut out, 1.0);
        for (n, frame) in out.iter().enumerate() {
            assert!((frame[0] - n as f32 / 200.0).abs() < 1e-5, "frame {n}: {frame:?}");
        }
    }

    #[test]
    fn only_so_many_play_at_once_and_unplayable_sounds_are_dropped() {
        let mut voices = Voices::default();
        for _ in 0..MAX_VOICES + 5 {
            voices.start(tone(1000, 0.01, 48_000.0, 1.0), 48_000);
        }
        assert_eq!(voices.playing.len(), MAX_VOICES);
        let mut voices = Voices::default();
        voices.start(tone(1, 0.5, 48_000.0, 1.0), 48_000);
        voices.start(tone(100, 0.5, 0.0, 1.0), 48_000);
        voices.start(tone(100, 0.5, f32::NAN, 1.0), 48_000);
        voices.start(tone(100, 0.5, 48_000.0, f32::NAN), 48_000);
        voices.start(tone(100, 0.5, 48_000.0, 1.0), 0);
        assert!(voices.playing.is_empty());
    }

    #[test]
    fn loud_game_sound_and_sounds_together_never_reach_full_scale() {
        let mut voices = Voices::default();
        for _ in 0..MAX_VOICES {
            voices.start(tone(100, 1.0, 48_000.0, 1.0), 48_000);
        }
        let mut out = vec![[0.95, 0.5]; 100];
        voices.mix(&mut out, 1.0);
        assert!(out.iter().all(|f| f.iter().all(|s| s.abs() <= 1.0)));
        assert!(out[50][0] > 0.95 && out[50][1] > 0.99, "{:?}", out[50]);
        // Below the knee nothing is bent, and the bend has no step.
        assert_eq!(limit(0.5), 0.5);
        assert_eq!(limit(-0.8), -0.8);
        assert!((limit(0.8001) - 0.8).abs() < 1e-3);
        assert!(limit(-30.0) >= -1.0 && limit(30.0) <= 1.0);
    }
}
