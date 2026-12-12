//! Sound output on the host.
//!
//! The audio interface hands over a block of samples each time its DMA starts a buffer (every
//! 17.5 ms in this game), timed by the console's clock. A dedicated thread feeds the device
//! (WASAPI shared mode, event driven) from a queue of those samples. It keeps the queue near a
//! target length, resampling to the device's rate and leaning up to 0.5 % faster or slower
//! when the queue drifts, so the two clocks never meet in a gap or a pile-up. If the queue runs
//! dry (the game stalled) the sound fades out and resumes once the queue has refilled.

use crate::resample::{Frame, Resampler};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug)]
pub struct Settings {
    /// Linear gain, 0 to 1.
    pub volume: f32,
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
    volume: f32,
    /// False while (re)filling the queue after start or a gap.
    playing: bool,
    /// Queue length, smoothed over about half a second.
    average: f64,
    /// Frames of fade-out left after a gap, and the level they fade from.
    fade: (usize, Frame),
    /// The last frame handed to the device.
    last: Frame,
    /// Times the input ran dry while playing.
    pub gaps: usize,
}

/// Frames over which the sound fades out when the input runs dry.
const FADE: usize = 64;
/// Most the playback speed leans to follow the queue.
const MAX_LEAN: f64 = 0.005;

impl Feeder {
    pub fn new(device_rate: u32, volume: f32) -> Feeder {
        Feeder {
            resampler: Resampler::default(),
            device_rate,
            volume,
            playing: false,
            average: 0.0,
            fade: (0, [0.0; 2]),
            last: [0.0; 2],
            gaps: 0,
        }
    }

    pub fn fill(&mut self, queue: &mut Queue, out: &mut [Frame]) {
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
    pub stop: AtomicBool,
}

/// An open sound output. Dropping it stops the sound.
pub struct Output {
    shared: Arc<Shared>,
    thread: Option<std::thread::JoinHandle<()>>,
    device: String,
}

impl Output {
    /// Opens the device named in `settings` (or the default one) on a new thread.
    pub fn open(settings: &Settings) -> Result<Output, String> {
        let shared = Arc::new(Shared { queue: Mutex::new(Queue::default()), stop: AtomicBool::new(false) });
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let thread_shared = shared.clone();
        let settings = settings.clone();
        let thread = std::thread::Builder::new()
            .name("audio".into())
            .spawn(move || backend::run(thread_shared, settings, ready_tx))
            .map_err(|e| format!("could not start the audio thread: {e}"))?;
        match ready_rx.recv() {
            Ok(Ok(device)) => Ok(Output { shared, thread: Some(thread), device }),
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(e)
            }
            Err(_) => Err("the audio thread ended while opening the device".into()),
        }
    }

    /// The device's name.
    pub fn device(&self) -> &str {
        &self.device
    }

    /// Queues stereo samples (left, right) at `rate` frames per second.
    pub fn push(&self, samples: &[[i16; 2]], rate: u32) {
        self.shared.queue.lock().unwrap().push(samples, rate);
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

#[cfg(windows)]
use crate::wasapi as backend;

#[cfg(not(windows))]
mod backend {
    use super::{Settings, Shared};
    use std::sync::Arc;

    pub fn run(_: Arc<Shared>, _: Settings, ready: std::sync::mpsc::Sender<Result<String, String>>) {
        let _ = ready.send(Err("sound output is only implemented on Windows".into()));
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
    fn the_queue_holds_at_most_a_second() {
        let mut queue = Queue::default();
        for i in 0..100 {
            queue.push(&block(i), RATE);
        }
        assert_eq!(queue.frames.len(), RATE as usize);
        assert_eq!(queue.frames.back(), Some(&[99.0 / 32768.0, -99.0 / 32768.0]));
    }
}
