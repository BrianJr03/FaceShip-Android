//! The Wii Remote's speaker played by a Steam Controller of 2026, from the haptics in its grips,
//! which play sound as a small speaker does: the game's remote sounds come from the controller
//! in the player's hands, as they came from the remote on the console, instead of the PC's
//! speakers.
//!
//! The controller takes sound as HID output report `0x88`: 31 mu-law samples for each grip, at
//! 8000 a second (format 8, one report every 3.875 ms) or 4000 (format 9, every 7.75 ms), once
//! report `0x86` has put each grip (channels 2 and 5) in that mode; the mode is given again every
//! 3 s while sound plays, and taken back after it stops. Found by RenHDrum
//! (<https://github.com/trzz1214/RenHDrum>, `src/valve/grip.rs`, MIT or Apache-2.0), whose layout
//! this follows; heard on a controller on its cable (Dec 2026): tones from 100 Hz to 3.5 kHz,
//! chords and the remote's chimes all come through clearly.
//!
//! RenHDrum gives the puck 4000 a second, enough for vibration but not for the remote's sounds,
//! which are mostly between 2.5 and 3 kHz (its star bits' shot: 72% of its power there): at 4000
//! they came out muffled, and shifted down to fit, wrong. The puck takes format 8 too: it passes
//! at most 250 reports a second (each write waits 4 ms), 3% short of the 258 the format wants,
//! and the controller plays that without a crackle (heard through the puck, Dec 2026: a steady
//! tone, the star bits). The game then waits on its speaker a little more, as for a slow remote
//! (`speaker_backlog`). Only Bluetooth, untried, is left at 4000.
//!
//! The game sends its remote sounds as 16-bit samples at 6000 a second, 40 at a time, and
//! nothing while the remote is quiet. They are queued here and played on a thread of the
//! controller's own, which keeps the reports' pace: nothing plays until a little is queued (as
//! for the PC's speakers), and a gap longer than [`IDLE`] ends the sound.

use std::collections::VecDeque;
use std::ffi::{CString, c_char, c_int};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// SDL's `SDL_hid_device`, only ever held by pointer.
#[repr(C)]
pub(crate) struct HidDevice {
    _opaque: [u8; 0],
}

/// SDL's functions the thread needs, taken from the gamepads' own (`crate::sdl`).
#[derive(Clone, Copy)]
pub(crate) struct HidFunctions {
    pub open_path: unsafe extern "C" fn(*const c_char) -> *mut HidDevice,
    pub write: unsafe extern "C" fn(*mut HidDevice, *const u8, usize) -> c_int,
    pub close: unsafe extern "C" fn(*mut HidDevice) -> c_int,
}

/// Samples each grip takes in one report.
const SAMPLES: usize = 31;
/// The grips' channels, for the mode report.
const CHANNELS: [u8; 2] = [2, 5];
/// The mode report's operations.
const MODE_OFF: u8 = 1;
const MODE_ON: u8 = 2;
/// How often the mode is given again while sound plays.
const MODE_AGAIN: Duration = Duration::from_secs(3);
/// Sound to have queued before playing (as for the PC's speakers, `sb4_audio::speaker`): the
/// game's packets come every 6.7 ms but sometimes 14 ms apart.
const START: Duration = Duration::from_millis(27);
/// The most kept queued before the oldest is dropped, so that the sound is never late.
const LIMIT: Duration = Duration::from_millis(80);
/// With nothing more sent for this long the sound is over: the grips' mode is taken back.
const IDLE: Duration = Duration::from_millis(100);
/// How loud: the game mixes the remote's sounds up to about 0.8 of full scale at its speaker
/// volume's top, 0.55 at its default; the grips are quiet beside a speaker, so they get more,
/// bent short of full scale.
const LEVEL: f32 = 1.6;
/// Input samples the interpolation reaches on either side of the point it computes.
const HALF: usize = 8;
/// The Wii Remote's motor, played on the grips under the remote's sounds: one steady wave at
/// `RUMBLE_HZ` (the tone the player chose among those tried), at `RUMBLE_LEVEL` of full scale at
/// full strength, rising and falling over about `RUMBLE_EASE`. Given as the trackpads' own
/// tones, restarted every tenth of a second, it felt loose and rattly; as one wave it is not.
const RUMBLE_HZ: f32 = 160.0;
const RUMBLE_LEVEL: f32 = 0.6;
const RUMBLE_EASE: f32 = 0.008;

/// How hard the motor runs now, 0 to 1 (an `f32`'s bits).
static RUMBLE: AtomicU32 = AtomicU32::new(0);

fn rumble() -> f32 {
    f32::from_bits(RUMBLE.load(Ordering::Relaxed))
}

/// Runs the remote's motor on the controller's grips at `level` (0 is off, 1 full strength).
pub(crate) fn set_rumble(level: f32) {
    let level = level.clamp(0.0, 1.0);
    if RUMBLE.swap(level.to_bits(), Ordering::Relaxed) != level.to_bits() && level > 0.0 {
        SHARED.more.notify_one();
    }
}

/// What the game sends, waiting to be played.
struct Queue {
    /// Samples at `rate` a second, scaled to -1..1, with what is played from them.
    samples: VecDeque<f32>,
    rate: u32,
    /// When the game last sent some.
    last: Option<Instant>,
    /// The remote (0 the first player's, 1 the second's) whose sounds the controller plays, while
    /// one is open whose grips can, and the player wants them there.
    remote: Option<u32>,
    wanted: bool,
}

struct Shared {
    queue: Mutex<Queue>,
    more: Condvar,
}

static SHARED: Shared = Shared {
    queue: Mutex::new(Queue {
        samples: VecDeque::new(),
        rate: 6000,
        last: None,
        remote: None,
        wanted: false,
    }),
    more: Condvar::new(),
};

fn queue() -> std::sync::MutexGuard<'static, Queue> {
    SHARED.queue.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether the player wants the remote's sounds from the controller (the setting, and the
/// gamepad in use): told at each read of the controller.
pub fn set_wanted(wanted: bool) {
    let mut queue = queue();
    if queue.wanted != wanted {
        queue.wanted = wanted;
        queue.samples.clear();
    }
}

/// The controller plays remote `remote`'s sounds, or none does.
pub(crate) fn set_remote(remote: Option<u32>) {
    let mut queue = queue();
    if queue.remote != remote {
        queue.remote = remote;
        queue.samples.clear();
    }
}

/// Plays samples the game sends to remote `remote`'s speaker (mono, `rate` a second, each times
/// `gain`) from the controller, if it plays that remote's sounds: true if it takes them, so the
/// PC's speakers do not play them too.
pub fn push(remote: u32, samples: &[i16], rate: u32, gain: f32) -> bool {
    let mut queue = queue();
    if !queue.wanted || queue.remote != Some(remote) || rate == 0 {
        return false;
    }
    queue.rate = rate;
    queue
        .samples
        .extend(samples.iter().map(|&s| s as f32 / 32768.0 * gain));
    let limit = (LIMIT.as_secs_f64() * rate as f64) as usize;
    let over = queue.samples.len().saturating_sub(limit);
    queue.samples.drain(..over);
    queue.last = Some(Instant::now());
    drop(queue);
    SHARED.more.notify_one();
    true
}

/// How many of remote `remote`'s samples wait to be played by the controller, if it plays them.
pub fn backlog(remote: u32) -> Option<usize> {
    let queue = queue();
    (queue.wanted && queue.remote == Some(remote)).then_some(queue.samples.len())
}

/// Stops remote `remote`'s sound (its speaker was switched off or muted).
pub fn clear(remote: u32) {
    let mut queue = queue();
    if queue.remote == Some(remote) {
        queue.samples.clear();
    }
}

/// mu-law, as G.711 has it (RenHDrum's `mulaw_encode`).
fn mulaw(sample: f32) -> u8 {
    const BIAS: i32 = 33;
    const CLIP: i32 = 8159;
    const SEG_END: [i32; 8] = [0x3F, 0x7F, 0xFF, 0x1FF, 0x3FF, 0x7FF, 0xFFF, 0x1FFF];
    let pcm = (sample.clamp(-1.0, 1.0) * 32767.0) as i32;
    let (magnitude, mask) = if pcm < 0 {
        ((-pcm) >> 2, 0x7Fu8)
    } else {
        (pcm >> 2, 0xFFu8)
    };
    let magnitude = (magnitude + BIAS).min(CLIP);
    match SEG_END.iter().position(|&end| magnitude <= end) {
        Some(seg) => (((seg as u8) << 4) | ((magnitude >> (seg + 1)) & 0xF) as u8) ^ mask,
        None => 0x7F ^ mask,
    }
}

/// Bent short of full scale above 0.8, so that a loud sound is not cut flat.
fn limit(x: f32) -> f32 {
    const KNEE: f32 = 0.8;
    let over = x.abs() - KNEE;
    if over <= 0.0 {
        x
    } else {
        (KNEE + (1.0 - KNEE) * (over / (1.0 - KNEE)).tanh()).copysign(x)
    }
}

/// The game's samples at the grips' rate: a windowed sinc, its cut below both rates' highest
/// tone (through the puck, 4000 a second, the remote's highest tones at 2.7 to 2.9 kHz cannot
/// be played, and are left out rather than folded down into others).
struct Resampler {
    /// Samples taken from the queue, the first `HALF` behind the point reached.
    window: VecDeque<f32>,
    /// Where the next output sample falls, in input samples from the window's start.
    at: f64,
}

impl Resampler {
    fn new() -> Resampler {
        Resampler {
            window: std::iter::repeat_n(0.0, HALF).collect(),
            at: HALF as f64 - 1.0,
        }
    }

    /// The next `out.len()` samples at `out_rate`, taking from `queue` (at `in_rate`) what they
    /// need; silence where it has run dry.
    fn fill(&mut self, out: &mut [f32], queue: &mut VecDeque<f32>, in_rate: u32, out_rate: u32) {
        let step = in_rate as f64 / out_rate as f64;
        let cut = 0.45 * (out_rate as f64 / in_rate as f64).min(1.0);
        for sample in out.iter_mut() {
            let base = self.at.floor() as usize;
            while self.window.len() < base + HALF + 1 {
                self.window.push_back(queue.pop_front().unwrap_or(0.0));
            }
            let mut sum = 0.0;
            for k in base + 1 - HALF..=base + HALF {
                let x = k as f64 - self.at;
                let sinc = if x == 0.0 {
                    1.0
                } else {
                    (std::f64::consts::PI * 2.0 * cut * x).sin()
                        / (std::f64::consts::PI * x)
                        / (2.0 * cut)
                };
                let hann = 0.5 + 0.5 * (std::f64::consts::PI * x / (HALF as f64 + 1.0)).cos();
                sum += self.window[k] as f64 * 2.0 * cut * sinc * hann;
            }
            *sample = sum as f32;
            self.at += step;
            while self.at >= HALF as f64 {
                self.window.pop_front();
                self.at -= 1.0;
            }
        }
    }
}

/// The thread that plays one controller's grips, while it is open.
pub(crate) struct Player {
    running: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Player {
    /// Starts playing the controller at HID `path` (opened again, for the thread alone), at 8000
    /// samples a second if `full` (on its cable or through its puck), else 4000 (over Bluetooth).
    pub(crate) fn start(path: CString, full: bool, hid: HidFunctions) -> Option<Player> {
        let running = Arc::new(AtomicBool::new(true));
        let theirs = running.clone();
        let thread = std::thread::Builder::new()
            .name("sb4-pad-speaker".into())
            .spawn(move || play(&path, full, hid, &theirs))
            .ok()?;
        Some(Player {
            running,
            thread: Some(thread),
        })
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Relaxed);
        SHARED.more.notify_all();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn play(path: &CString, full: bool, hid: HidFunctions, running: &AtomicBool) {
    let device = unsafe { (hid.open_path)(path.as_ptr()) };
    if device.is_null() {
        return;
    }
    let write = |report: &[u8]| unsafe { (hid.write)(device, report.as_ptr(), report.len()) } > 0;
    let (format, out_rate) = if full {
        (8u8, 8000u32)
    } else {
        (9u8, 4000u32)
    };
    let period = Duration::from_secs_f64(SAMPLES as f64 / out_rate as f64);
    let mode = |op: u8| {
        CHANNELS
            .iter()
            .all(|&channel| write(&[0x86, op, channel, format]))
    };
    let mut out = [0f32; SAMPLES];
    while running.load(Ordering::Relaxed) {
        // Waits until enough is queued to start.
        {
            let mut queue = queue();
            loop {
                if !running.load(Ordering::Relaxed) {
                    break;
                }
                let start = (START.as_secs_f64() * queue.rate as f64) as usize;
                if queue.wanted && queue.samples.len() >= start || rumble() > 0.0 {
                    break;
                }
                queue = SHARED
                    .more
                    .wait_timeout(queue, Duration::from_millis(250))
                    .unwrap_or_else(|e| e.into_inner())
                    .0;
            }
        }
        if !running.load(Ordering::Relaxed) {
            break;
        }
        mode(MODE_ON);
        let mut mode_given = Instant::now();
        let mut resampler = Resampler::new();
        let mut next = Instant::now();
        let mut fade = 0usize;
        let (mut phase, mut swing) = (0f32, 0f32);
        let ease = 1.0 - (-1.0 / (RUMBLE_EASE * out_rate as f32)).exp();
        loop {
            let silent = {
                let mut queue = queue();
                let rate = queue.rate;
                let quiet = queue.last.is_none_or(|last| last.elapsed() >= IDLE) || !queue.wanted;
                resampler.fill(&mut out, &mut queue.samples, rate, out_rate);
                quiet && queue.samples.is_empty()
            };
            // The motor's wave under the sound.
            let target = rumble() * RUMBLE_LEVEL;
            for sample in out.iter_mut() {
                swing += (target - swing) * ease;
                phase = (phase + std::f32::consts::TAU * RUMBLE_HZ / out_rate as f32)
                    % std::f32::consts::TAU;
                *sample = *sample * LEVEL + swing * phase.sin();
            }
            if silent && target == 0.0 && swing < 1e-3 || !running.load(Ordering::Relaxed) {
                break;
            }
            let mut report = [0xFFu8; 64];
            report[0] = 0x88;
            report[1] = SAMPLES as u8;
            for (i, &sample) in out.iter().enumerate() {
                // (A short fade in, so a sound that starts loud does not click.)
                let gain = (fade as f32 / 48.0).min(1.0);
                fade += 1;
                let code = mulaw(limit(sample * gain));
                report[2 + i] = code;
                report[2 + SAMPLES + i] = code;
            }
            if !write(&report) || mode_given.elapsed() >= MODE_AGAIN {
                mode(MODE_ON);
                mode_given = Instant::now();
            }
            next += period;
            let now = Instant::now();
            if next > now {
                std::thread::sleep(next - now);
            } else if now - next > period * 4 {
                // (Fallen far behind, as after a stall: the pace starts again from now.)
                next = now;
            }
        }
        // A few silent reports, then the grips' mode is taken back.
        let mut silent = [0xFFu8; 64];
        silent[0] = 0x88;
        silent[1] = SAMPLES as u8;
        for _ in 0..4 {
            write(&silent);
            std::thread::sleep(period);
        }
        mode(MODE_OFF);
    }
    unsafe { (hid.close)(device) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mu_law_matches_g711() {
        assert_eq!(mulaw(0.0), 0xFF);
        assert_eq!(mulaw(1.0), 0x80);
        assert_eq!(mulaw(-1.0), 0x00);
        assert_eq!(mulaw(1000.0 / 32767.0), 0xCE);
        assert_eq!(mulaw(-1000.0 / 32767.0), 0x4E);
    }

    #[test]
    fn a_tone_comes_through_the_resampling_at_its_level() {
        // 1 kHz at 6000 a second, played at 8000: the same tone, at the same level, after the
        // filter has filled.
        let mut queue: VecDeque<f32> = (0..6000)
            .map(|i| (std::f32::consts::TAU * 1000.0 * i as f32 / 6000.0).sin() * 0.5)
            .collect();
        let mut resampler = Resampler::new();
        let mut out = vec![0f32; 4000];
        resampler.fill(&mut out, &mut queue, 6000, 8000);
        let peak = out[100..].iter().fold(0f32, |m, v| m.max(v.abs()));
        assert!((peak - 0.5).abs() < 0.03, "peak {peak}");
        // Zero crossings: 1000 Hz over the half second is about 1000 of them.
        let crossings = out[100..]
            .windows(2)
            .filter(|w| (w[0] < 0.0) != (w[1] < 0.0))
            .count();
        assert!(
            (crossings as i32 - (3900 * 2 / 8)).abs() < 10,
            "{crossings}"
        );
    }

    #[test]
    fn over_bluetooth_a_tone_too_high_for_it_is_left_out() {
        let mut queue: VecDeque<f32> = (0..6000)
            .map(|i| (std::f32::consts::TAU * 2800.0 * i as f32 / 6000.0).sin() * 0.5)
            .collect();
        let mut resampler = Resampler::new();
        let mut out = vec![0f32; 2000];
        resampler.fill(&mut out, &mut queue, 6000, 4000);
        let peak = out[100..].iter().fold(0f32, |m, v| m.max(v.abs()));
        assert!(peak < 0.1, "peak {peak}");
    }
}
