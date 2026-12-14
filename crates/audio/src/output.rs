//! Sound output on the host.
//!
//! The audio interface hands over a block of samples each time its DMA starts a buffer (every
//! 17.5 ms in this game), timed by the console's clock. A dedicated thread feeds the device
//! (WASAPI shared mode, event driven) from a queue of those samples. It keeps the queue near a
//! target length, resampling to the device's rate and leaning up to 0.5 % faster or slower
//! when the queue drifts, so the two clocks never meet in a gap or a pile-up. If the queue runs
//! dry (the game stalled) the sound fades out and resumes once the queue has refilled.
//!
//! The settings menu's interface sounds are added after that, on the same thread
//! ([`Output::play`], [`crate::oneshot`]): they play whatever the game's stream is doing, and
//! take no part in its pacing.

use crate::oneshot::{MAX_VOICES, OneShot, OneShots};
use crate::resample::{Frame, Resampler};
use crate::speaker::Speaker;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug)]
pub struct Settings {
    /// Linear gain, 0 to 1.
    pub volume: f32,
    /// The gain of the sounds played over the game's ([`Output::play`]), 0 to 1, before
    /// `volume`: the effects volume.
    pub effects: f32,
    /// The output device's name as the launcher lists it; empty for the system default.
    pub device: String,
}

/// Samples waiting for the device, at the console's rate.
#[derive(Default)]
pub(crate) struct Queue {
    pub frames: VecDeque<Frame>,
    pub rate: u32,
    /// Size of the last block pushed, in frames.
    pub block: usize,
}

impl Queue {
    /// The most queued input to allow before dropping the oldest: one second.
    fn limit(&self) -> usize {
        self.rate as usize
    }

    pub fn push(&mut self, samples: &[[i16; 2]], rate: u32) {
        if rate != self.rate {
            self.frames.clear();
            self.rate = rate;
        }
        self.block = samples.len();
        self.frames.extend(samples.iter().map(|s| [s[0] as f32 / 32768.0, s[1] as f32 / 32768.0]));
        let excess = self.frames.len().saturating_sub(self.limit());
        self.frames.drain(..excess);
    }

    /// How much to keep queued, in frames: half a block (blocks arrive whole) and 30 ms.
    fn target(&self) -> f64 {
        self.block as f64 * 0.5 + self.rate as f64 * 0.030
    }
}

/// Turns the queue into a steady stream at the device's rate.
pub(crate) struct Feeder {
    resampler: Resampler,
    device_rate: u32,
    /// The gain now, and the one it is on its way to (see [`Feeder::set_volume`]).
    volume: f32,
    wanted_volume: f32,
    /// False while (re)filling the queue after start or a gap.
    playing: bool,
    /// Queue length, smoothed over about half a second.
    average: f64,
    /// Frames of fade-out left after a gap, and the level they fade from.
    fade: (usize, Frame),
    /// The last frame of the game's sound handed to the device.
    last: Frame,
    /// Times the input ran dry while playing.
    pub gaps: usize,
    /// The sounds playing over the game's, and their gain before the volume.
    one_shots: OneShots,
    effects: f32,
}

/// Frames over which the sound fades out when the input runs dry.
const FADE: usize = 64;
/// Most the playback speed leans to follow the queue.
const MAX_LEAN: f64 = 0.005;
/// Most the gain moves in one frame towards a new volume: the whole way in about 10 ms, so a
/// volume slider being moved makes no clicks.
const VOLUME_STEP: f32 = 1.0 / 512.0;

impl Feeder {
    pub fn new(device_rate: u32, volume: f32) -> Feeder {
        Feeder {
            resampler: Resampler::default(),
            device_rate,
            volume,
            wanted_volume: volume,
            playing: false,
            average: 0.0,
            fade: (0, [0.0; 2]),
            last: [0.0; 2],
            gaps: 0,
            one_shots: OneShots::default(),
            effects: 1.0,
        }
    }

    /// Changes the gain (0 to 1), smoothly, from the next frame filled.
    pub fn set_volume(&mut self, volume: f32) {
        self.wanted_volume = volume;
    }

    /// Changes the gain (0 to 1) of the sounds played over the game's, before the volume.
    pub fn set_effects_volume(&mut self, effects: f32) {
        self.effects = effects;
    }

    /// Starts a sound over the game's, from the next frame filled.
    pub fn play(&mut self, sound: OneShot) {
        self.one_shots.start(sound);
    }

    /// Fills `out` for the device: the game's sound from `queue`, then the sounds played over
    /// it, at the effects volume times the volume wanted.
    pub fn fill(&mut self, queue: &mut Queue, out: &mut [Frame]) {
        self.fill_game(queue, out);
        self.one_shots.mix(out, self.device_rate, self.effects * self.wanted_volume);
    }

    fn fill_game(&mut self, queue: &mut Queue, out: &mut [Frame]) {
        let target = queue.target();
        let queued = queue.frames.len() as f64;
        if queue.rate == 0 || (!self.playing && queued < target) {
            self.fade_out(out);
            self.last = out.last().copied().unwrap_or(self.last);
            return;
        }
        if !self.playing {
            self.playing = true;
            self.average = queued;
            self.resampler.reset();
        }
        // After the device itself stalled, catch up instead of playing old sound.
        if queued > target * 4.0 + queue.rate as f64 * 0.1 {
            let drop = queue.frames.len() - target as usize;
            queue.frames.drain(..drop);
            self.average = target;
        }
        self.average += (queue.frames.len() as f64 - self.average) * 0.02;
        let lean = ((self.average - target) / target).clamp(-1.0, 1.0) * MAX_LEAN;
        let step = queue.rate as f64 / self.device_rate as f64 * (1.0 + lean);
        let written = self.resampler.process(step, &mut || queue.frames.pop_front(), out);
        for frame in &mut out[..written] {
            if self.volume != self.wanted_volume {
                self.volume += (self.wanted_volume - self.volume).clamp(-VOLUME_STEP, VOLUME_STEP);
            }
            *frame = [frame[0] * self.volume, frame[1] * self.volume];
        }
        if written < out.len() {
            self.playing = false;
            self.gaps += 1;
            self.fade = (FADE, if written > 0 { out[written - 1] } else { self.last });
            self.fade_out(&mut out[written..]);
        }
        self.last = out.last().copied().unwrap_or(self.last);
    }

    fn fade_out(&mut self, out: &mut [Frame]) {
        for frame in out.iter_mut() {
            let (left, from) = self.fade;
            if left == 0 {
                *frame = [0.0; 2];
                continue;
            }
            let gain = (left - 1) as f32 / FADE as f32;
            *frame = [from[0] * gain, from[1] * gain];
            self.fade.0 -= 1;
        }
    }
}

pub(crate) struct Shared {
    pub queue: Mutex<Queue>,
    /// What the game sends to the Wii Remote's speaker (see [`Output::push_speaker`]).
    pub speaker: Mutex<Speaker>,
    pub stop: AtomicBool,
    /// The gain wanted now, as an `f32`'s bits (see [`Output::set_volume`]).
    pub volume: AtomicU32,
    /// The same for the sounds played over the game's (see [`Output::set_effects_volume`]).
    pub effects: AtomicU32,
    /// Sounds asked for and not yet taken by the audio thread.
    pub sounds: Mutex<Vec<OneShot>>,
    /// The name of the device playing now.
    pub device: Mutex<String>,
}

impl Shared {
    /// Drops everything waiting to be played: the game's sound, the remote's and the sounds over them.
    pub fn drop_waiting(&self) {
        self.queue.lock().unwrap().frames.clear();
        self.sounds.lock().unwrap().clear();
        self.speaker.lock().unwrap().clear();
    }

    pub fn volume(&self) -> f32 {
        f32::from_bits(self.volume.load(Ordering::Relaxed))
    }

    pub fn effects(&self) -> f32 {
        f32::from_bits(self.effects.load(Ordering::Relaxed))
    }

    /// Hands the feeder the gains wanted now and the sounds asked for since the last call.
    pub fn brief(&self, feeder: &mut Feeder) {
        feeder.set_volume(self.volume());
        feeder.set_effects_volume(self.effects());
        for sound in self.sounds.lock().unwrap().drain(..) {
            feeder.play(sound);
        }
    }
}

/// A gain as it is kept: 0 to 1, full for a value that is no number.
fn gain(volume: f32) -> f32 {
    if volume.is_finite() { volume.clamp(0.0, 1.0) } else { 1.0 }
}

/// An open sound output. Dropping it stops the sound.
pub struct Output {
    shared: Arc<Shared>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Output {
    /// Opens the device named in `settings` (or the default one) on a new thread.
    pub fn open(settings: &Settings) -> Result<Output, String> {
        let shared = Arc::new(Shared {
            queue: Mutex::new(Queue::default()),
            speaker: Mutex::new(Speaker::default()),
            stop: AtomicBool::new(false),
            volume: AtomicU32::new(gain(settings.volume).to_bits()),
            effects: AtomicU32::new(gain(settings.effects).to_bits()),
            sounds: Mutex::new(Vec::new()),
            device: Mutex::new(String::new()),
        });
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let thread_shared = shared.clone();
        let settings = settings.clone();
        let thread = std::thread::Builder::new()
            .name("audio".into())
            .spawn(move || backend::run(thread_shared, settings, ready_tx))
            .map_err(|e| format!("could not start the audio thread: {e}"))?;
        match ready_rx.recv() {
            Ok(Ok(_)) => Ok(Output { shared, thread: Some(thread) }),
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(e)
            }
            Err(_) => Err("the audio thread ended while opening the device".into()),
        }
    }

    /// The name of the device it plays on now: another one's when the sound has moved (the
    /// system's default changed, say).
    pub fn device(&self) -> String {
        self.shared.device.lock().unwrap().clone()
    }

    /// Changes the gain (0 to 1) while it plays.
    pub fn set_volume(&self, volume: f32) {
        self.shared.volume.store(gain(volume).to_bits(), Ordering::Relaxed);
    }

    /// Changes the gain (0 to 1) of the sounds played over the game's, before the volume.
    pub fn set_effects_volume(&self, effects: f32) {
        self.shared.effects.store(gain(effects).to_bits(), Ordering::Relaxed);
    }

    /// Plays a sound once over the game's, at its level times the effects volume and the
    /// volume. Too many at once are dropped.
    pub fn play(&self, sound: OneShot) {
        let mut sounds = self.shared.sounds.lock().unwrap();
        if sounds.len() < MAX_VOICES {
            sounds.push(sound);
        }
    }

    /// Queues stereo samples (left, right) at `rate` frames per second.
    pub fn push(&self, samples: &[[i16; 2]], rate: u32) {
        self.shared.queue.lock().unwrap().push(samples, rate);
    }

    /// Queues what the game sends to the Wii Remote's speaker: mono samples at `rate` a
    /// second, each times `gain` (the remote's own volume). They are played centred, along
    /// with the game's sound, at the effects volume times the volume.
    pub fn push_speaker(&self, samples: &[i16], rate: u32, gain: f32) {
        self.shared.speaker.lock().unwrap().push(samples, rate, gain);
    }

    /// How many of the remote's samples are queued, not yet played.
    pub fn speaker_backlog(&self) -> usize {
        self.shared.speaker.lock().unwrap().backlog()
    }

    /// Stops the remote's sound (its speaker was switched off or muted); what had already been
    /// taken in plays out, a few milliseconds of it.
    pub fn clear_speaker(&self) {
        self.shared.speaker.lock().unwrap().clear();
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The names of the sound output devices there are now, as the launcher lists them (and as
/// [`Settings::device`] names one).
pub fn devices() -> Vec<String> {
    backend::devices()
}

#[cfg(windows)]
use crate::wasapi as backend;

#[cfg(not(windows))]
mod backend {
    use super::{Settings, Shared};
    use std::sync::Arc;

    pub fn run(_: Arc<Shared>, _: Settings, ready: std::sync::mpsc::Sender<Result<String, String>>) {
        let _ = ready.send(Err("sound output is only implemented on Windows".into()));
    }

    pub fn devices() -> Vec<String> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 32_000;
    const BLOCK: usize = 560;
    const DEVICE: u32 = 48_000;
    /// Frames the device takes per wake-up (10 ms).
    const PERIOD: usize = 480;

    fn block(value: i16) -> Vec<[i16; 2]> {
        vec![[value, -value]; BLOCK]
    }

    #[test]
    fn silent_until_the_queue_reaches_its_target() {
        let mut queue = Queue::default();
        let mut feeder = Feeder::new(DEVICE, 1.0);
        let mut out = vec![[1.0f32; 2]; PERIOD];
        queue.push(&block(1000), RATE);
        // Target: half a block plus 30 ms = 280 + 960 frames.
        assert_eq!(queue.target(), 1240.0);
        feeder.fill(&mut queue, &mut out);
        assert!(out.iter().all(|f| *f == [0.0, 0.0]));
        assert_eq!(queue.frames.len(), BLOCK, "nothing taken while filling");
        queue.push(&block(1000), RATE);
        queue.push(&block(1000), RATE);
        feeder.fill(&mut queue, &mut out);
        let level = 1000.0 / 32768.0;
        assert!(out[10..].iter().all(|f| (f[0] - level).abs() < 1e-6 && (f[1] + level).abs() < 1e-6));
    }

    /// Runs the console and the device side by side for `seconds`, the console's clock
    /// `skew` faster; returns the queue lengths seen as the device wakes up and the number of
    /// gaps.
    fn simulate(skew: f64, seconds: f64) -> (Vec<usize>, usize) {
        let mut queue = Queue::default();
        let mut feeder = Feeder::new(DEVICE, 1.0);
        let mut out = vec![[0.0f32; 2]; PERIOD];
        let block_time = BLOCK as f64 / RATE as f64 / (1.0 + skew);
        let period_time = PERIOD as f64 / DEVICE as f64;
        let (mut next_block, mut next_period) = (0.0, 0.0);
        let mut lengths = Vec::new();
        let mut gaps = 0;
        let mut was_playing = false;
        while next_period < seconds {
            if next_block <= next_period {
                queue.push(&block(1000), RATE);
                next_block += block_time;
            } else {
                lengths.push(queue.frames.len());
                feeder.fill(&mut queue, &mut out);
                if was_playing && !feeder.playing {
                    gaps += 1;
                }
                was_playing = feeder.playing;
                next_period += period_time;
            }
        }
        (lengths, gaps)
    }

    #[test]
    fn clock_drift_is_absorbed_without_gaps() {
        for skew in [0.002, -0.002, 0.0] {
            let (lengths, gaps) = simulate(skew, 120.0);
            assert_eq!(gaps, 0, "skew {skew}");
            // After settling the queue holds steady instead of growing or draining by 0.2 % of
            // 32000 frames a second (3840 frames a minute). Leaning in proportion to the error,
            // it settles 0.2 / 0.5 of the target (496 frames) away from it.
            let mean = |part: &[usize]| part.iter().sum::<usize>() as f64 / part.len() as f64;
            let quarter = lengths.len() / 4;
            let (third, fourth) = (mean(&lengths[2 * quarter..3 * quarter]), mean(&lengths[3 * quarter..]));
            assert!((fourth - third).abs() < 50.0, "skew {skew}: queue moved from {third} to {fourth}");
            let expected = 1240.0 * (1.0 + skew / MAX_LEAN);
            assert!((fourth - expected).abs() < 100.0, "skew {skew}: queue {fourth}, expected {expected}");
            assert!(lengths[2 * quarter..].iter().all(|&l| l < 2500), "skew {skew}");
        }
    }

    #[test]
    fn a_stall_fades_out_then_resumes_after_refilling() {
        let mut queue = Queue::default();
        let mut feeder = Feeder::new(DEVICE, 1.0);
        let mut out = vec![[0.0f32; 2]; PERIOD];
        for _ in 0..3 {
            queue.push(&block(16384), RATE);
        }
        feeder.fill(&mut queue, &mut out);
        assert!(feeder.playing);
        // The game stops delivering: the queue runs out mid-buffer.
        let mut faded = false;
        for _ in 0..10 {
            feeder.fill(&mut queue, &mut out);
            if !feeder.playing {
                faded = true;
                break;
            }
        }
        assert!(faded);
        assert_eq!(feeder.gaps, 1);
        let tail: Vec<f32> = out.iter().map(|f| f[0]).filter(|&s| s != 0.5).collect();
        assert!(tail.windows(2).all(|w| w[1] <= w[0]), "fades down, no jump: {tail:?}");
        assert_eq!(out[PERIOD - 1], [0.0, 0.0]);
        // One block is not enough to restart; three are.
        queue.push(&block(16384), RATE);
        feeder.fill(&mut queue, &mut out);
        assert!(!feeder.playing);
        queue.push(&block(16384), RATE);
        queue.push(&block(16384), RATE);
        feeder.fill(&mut queue, &mut out);
        assert!(feeder.playing);
    }

    #[test]
    fn input_running_out_between_device_periods_still_fades() {
        let mut queue = Queue::default();
        let mut feeder = Feeder::new(RATE, 1.0);
        for _ in 0..3 {
            queue.push(&block(16384), RATE);
        }
        let mut out = vec![[0.0f32; 2]; 100];
        feeder.fill(&mut queue, &mut out);
        queue.frames.clear();
        feeder.fill(&mut queue, &mut out);
        assert_eq!(feeder.gaps, 1);
        assert!((out[0][0] - 0.5 * 63.0 / 64.0).abs() < 1e-6, "fades from the last level: {:?}", out[0]);
        assert_eq!(out[99], [0.0, 0.0]);
    }

    #[test]
    fn volume_scales_the_output() {
        let mut queue = Queue::default();
        let mut feeder = Feeder::new(RATE, 0.25);
        for _ in 0..3 {
            queue.push(&block(16384), RATE);
        }
        let mut out = vec![[0.0f32; 2]; 100];
        feeder.fill(&mut queue, &mut out);
        assert!((out[50][0] - 0.125).abs() < 1e-6, "{:?}", out[50]);
    }

    #[test]
    fn devices_are_listed_once_each() {
        let names = devices();
        for (i, name) in names.iter().enumerate() {
            assert!(!name.is_empty());
            assert!(!names[..i].contains(name), "{name} twice");
        }
    }

    /// Opens the default device and plays silence on it for a moment.
    #[test]
    #[ignore = "opens the sound device"]
    fn an_open_output_takes_a_new_volume_and_gives_way_to_another() {
        let settings = Settings { volume: 0.5, effects: 0.5, device: String::new() };
        let Ok(first) = Output::open(&settings) else { return };
        first.set_volume(0.1);
        assert_eq!(first.shared.volume(), 0.1);
        first.set_volume(f32::NAN);
        assert_eq!(first.shared.volume(), 1.0);
        assert_eq!(first.shared.effects(), 0.5);
        first.set_effects_volume(7.0);
        assert_eq!(first.shared.effects(), 1.0);
        // A sound of silence is taken by the audio thread and played out.
        first.set_volume(0.0);
        first.play(OneShot { samples: vec![0.0; 320].into(), rate: 32_000.0, level: 1.0 });
        std::thread::sleep(std::time::Duration::from_millis(100));
        // Another is opened (on a device by name, when there is one) before the first stops.
        assert!(first.shared.sounds.lock().unwrap().is_empty(), "the audio thread took the sound");
        let named = Settings { volume: 0.2, effects: 1.0, device: devices().into_iter().next().unwrap_or_default() };
        let second = Output::open(&named).expect("a second stream opens beside the first");
        assert!(named.device.is_empty() || second.device() == named.device);
        drop(first);
        std::thread::sleep(std::time::Duration::from_millis(100));
    }

    #[test]
    fn a_new_volume_is_reached_smoothly() {
        let mut queue = Queue::default();
        let mut feeder = Feeder::new(RATE, 1.0);
        for _ in 0..6 {
            queue.push(&block(16384), RATE);
        }
        let mut out = vec![[0.0f32; 2]; 100];
        feeder.fill(&mut queue, &mut out);
        assert!((out[50][0] - 0.5).abs() < 1e-6, "{:?}", out[50]);
        feeder.set_volume(0.0);
        let mut out = vec![[0.0f32; 2]; 1024];
        feeder.fill(&mut queue, &mut out);
        // No step: each frame a little quieter than the one before, silent within 512.
        assert!(out[0][0] > 0.49 && out[0][0] < 0.5, "{:?}", out[0]);
        assert!(out.windows(2).all(|w| w[1][0] <= w[0][0] && w[0][0] - w[1][0] < 0.002));
        assert_eq!(out[600][0], 0.0);
    }

    fn tick(level: f32) -> OneShot {
        OneShot { samples: vec![0.5; 64].into(), rate: DEVICE as f32, level }
    }

    #[test]
    fn a_sound_plays_over_silence_before_the_game_has_any_sound() {
        // Nothing queued yet (the menu opened while the game was still starting up).
        let mut queue = Queue::default();
        let mut feeder = Feeder::new(DEVICE, 1.0);
        feeder.play(tick(0.5));
        let mut out = vec![[1.0f32; 2]; PERIOD];
        feeder.fill(&mut queue, &mut out);
        assert!(out[1..63].iter().all(|f| *f == [0.25, 0.25]), "{:?}", &out[..4]);
        assert!(out[65..].iter().all(|f| *f == [0.0, 0.0]));
        assert!(!feeder.playing);
        assert_eq!(feeder.gaps, 0);
    }

    #[test]
    fn a_sound_is_added_after_the_games_sound_at_effects_times_master() {
        let mut queue = Queue::default();
        let mut feeder = Feeder::new(DEVICE, 0.5);
        feeder.set_effects_volume(0.5);
        for _ in 0..6 {
            queue.push(&block(16384), RATE);
        }
        let mut out = vec![[0.0f32; 2]; PERIOD];
        feeder.fill(&mut queue, &mut out);
        // The game's sound alone: half scale at half volume.
        assert!((out[100][0] - 0.25).abs() < 1e-6 && (out[100][1] + 0.25).abs() < 1e-6, "{:?}", out[100]);
        feeder.play(tick(0.8));
        feeder.fill(&mut queue, &mut out);
        // 0.5 x level 0.8 x effects 0.5 x master 0.5 on both sides, over the game's.
        assert!((out[10][0] - (0.25 + 0.1)).abs() < 1e-6 && (out[10][1] - (-0.25 + 0.1)).abs() < 1e-6, "{:?}", out[10]);
        assert!((out[100][0] - 0.25).abs() < 1e-6, "the game's sound goes on as it was: {:?}", out[100]);
    }

    #[test]
    fn sounds_played_over_it_leave_the_games_stream_as_it_was() {
        // Two feeders fed the same, one of them playing sounds all the while: the queue is
        // drawn on alike, gaps and all, and the difference in sound is the sounds alone.
        let (mut plain_queue, mut busy_queue) = (Queue::default(), Queue::default());
        let (mut plain, mut busy) = (Feeder::new(DEVICE, 0.7), Feeder::new(DEVICE, 0.7));
        let (mut a, mut b) = (vec![[0.0f32; 2]; PERIOD], vec![[0.0f32; 2]; PERIOD]);
        let mut heard = false;
        for period in 0..400 {
            // Blocks come a little too slowly for a while, so the queue runs dry and refills.
            if period % 2 == 0 && !(100..130).contains(&period) {
                plain_queue.push(&block(8000), RATE);
                busy_queue.push(&block(8000), RATE);
            }
            if period % 7 == 0 {
                busy.play(tick(0.5));
            }
            plain.fill(&mut plain_queue, &mut a);
            busy.fill(&mut busy_queue, &mut b);
            assert_eq!(plain_queue.frames.len(), busy_queue.frames.len(), "period {period}");
            assert_eq!((plain.playing, plain.gaps, plain.last), (busy.playing, busy.gaps, busy.last), "period {period}");
            for (x, y) in a.iter().zip(&b) {
                let added = y[0] - x[0];
                assert!((0.0..0.5 * 0.5 * 0.7 + 1e-5).contains(&added) && (y[1] - x[1] - added).abs() < 1e-6, "period {period}: {x:?} {y:?}");
                heard |= added > 0.1;
            }
        }
        assert!(plain.gaps > 0 && heard);
    }

    #[test]
    fn the_queue_holds_at_most_a_second() {
        let mut queue = Queue::default();
        for i in 0..100 {
            queue.push(&block(i), RATE);
        }
        assert_eq!(queue.frames.len(), RATE as usize);
        assert_eq!(queue.frames.back(), Some(&[99.0 / 32768.0, -99.0 / 32768.0]));
    }
}
