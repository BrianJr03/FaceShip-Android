//! Measurements of how the game is running, for the on-screen performance overlay.
//!
//! Nothing here costs anything while the overlay is off: every measurement first checks one
//! atomic flag. The renderer reads the numbers on the window thread; they are written by the
//! guest thread (how long the game takes to make each frame), by a sampler thread twice a
//! second (processor, memory, graphics card) and by the renderer itself (frame times).

pub mod stats;
pub mod system;

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::time::Instant;

/// How much of the overlay is shown: nothing, the frame-rate counter, or the full panel.
pub const OFF: u8 = 0;
pub const FPS: u8 = 1;
pub const DEV: u8 = 2;

static MODE: AtomicU8 = AtomicU8::new(OFF);

/// Sets what the overlay shows (`OFF`, `FPS` or `DEV`).
pub fn set_mode(mode: u8) {
    MODE.store(mode, Ordering::Relaxed);
}

pub fn mode() -> u8 {
    MODE.load(Ordering::Relaxed)
}

/// Whether anything is being shown, so whether measuring is worth doing.
pub fn enabled() -> bool {
    mode() != OFF
}

/// Microseconds since the first call: the time base the frame records are stamped with.
pub fn now_us() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_micros() as u64
}

/// Total time the guest spent with nothing to run (waiting for the video retrace or another
/// interrupt), and the total time its frames spent waiting for room in the renderer's queue.
static IDLE_NS: AtomicU64 = AtomicU64::new(0);
static BLOCKED_NS: AtomicU64 = AtomicU64::new(0);

/// Call when the guest has nothing to run; returns what to hand to [`idle_end`].
pub fn idle_begin() -> Option<Instant> {
    enabled().then(Instant::now)
}

/// Call when the guest wakes again.
pub fn idle_end(begin: Option<Instant>) {
    if let Some(begin) = begin {
        IDLE_NS.fetch_add(begin.elapsed().as_nanos() as u64, Ordering::Relaxed);
    }
}

/// Game frames kept: about 17 seconds at 60 a second.
pub const GAME_RING: usize = 1024;

/// What each of the last game frames cost the game thread, newest last. One writer (the guest
/// thread that hands frames over), any number of readers; a reader may see a frame half
/// written, which only shifts a number a little.
struct GameRing {
    head: AtomicU64,
    stamp_us: [AtomicU64; GAME_RING],
    busy_us: [AtomicU32; GAME_RING],
    blocked_us: [AtomicU32; GAME_RING],
}

static GAME: GameRing = GameRing {
    head: AtomicU64::new(0),
    stamp_us: [const { AtomicU64::new(0) }; GAME_RING],
    busy_us: [const { AtomicU32::new(0) }; GAME_RING],
    blocked_us: [const { AtomicU32::new(0) }; GAME_RING],
};

/// One finished game frame as the game thread saw it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GameFrame {
    /// When it was handed over, in [`now_us`] time.
    pub at_us: u64,
    /// Time the game thread spent making it, in microseconds: from the end of the last
    /// hand-over to this one, less the time spent waiting for the retrace or for an interrupt.
    pub busy_us: u32,
    /// Time the hand-over waited for room in the renderer's queue.
    pub blocked_us: u32,
}

/// The game frames handed over since `since_us`, oldest first.
pub fn game_frames(since_us: u64) -> Vec<GameFrame> {
    let head = GAME.head.load(Ordering::Acquire);
    let first = head.saturating_sub(GAME_RING as u64);
    let mut out: Vec<GameFrame> = (first..head)
        .map(|n| {
            let i = n as usize % GAME_RING;
            GameFrame {
                at_us: GAME.stamp_us[i].load(Ordering::Relaxed),
                busy_us: GAME.busy_us[i].load(Ordering::Relaxed),
                blocked_us: GAME.blocked_us[i].load(Ordering::Relaxed),
            }
        })
        .filter(|f| f.at_us >= since_us)
        .collect();
    out.sort_by_key(|f| f.at_us);
    out
}

/// Times the game thread's hand-overs of frames. Kept by the frame sink.
#[derive(Debug)]
pub struct Handover {
    last_end: Instant,
    idle_at_last_end: u64,
    /// Time making frames that were not shown, carried into the next one that is.
    carried_us: u64,
    began: Option<Instant>,
}

impl Default for Handover {
    fn default() -> Self {
        Handover { last_end: Instant::now(), idle_at_last_end: 0, carried_us: 0, began: None }
    }
}

impl Handover {
    /// Call as a frame is handed to the renderer, before it may have to wait for room.
    pub fn begin(&mut self) {
        self.began = enabled().then(Instant::now);
    }

    /// Call once the renderer has the frame. `shown`: the frame shows a picture (some game
    /// frames are cut in two, and only the second part does).
    pub fn end(&mut self, shown: bool) {
        let end = Instant::now();
        let idle = IDLE_NS.load(Ordering::Relaxed);
        if let Some(begin) = self.began.take() {
            let made = begin.saturating_duration_since(self.last_end).as_micros() as u64;
            let idle_us = idle.saturating_sub(self.idle_at_last_end) / 1000;
            let busy = made.saturating_sub(idle_us) + std::mem::take(&mut self.carried_us);
            let blocked = end.saturating_duration_since(begin).as_micros() as u64;
            BLOCKED_NS.fetch_add(blocked * 1000, Ordering::Relaxed);
            if shown {
                let n = GAME.head.load(Ordering::Relaxed);
                let i = n as usize % GAME_RING;
                GAME.stamp_us[i].store(now_us(), Ordering::Relaxed);
                GAME.busy_us[i].store(busy.min(u32::MAX as u64) as u32, Ordering::Relaxed);
                GAME.blocked_us[i].store(blocked.min(u32::MAX as u64) as u32, Ordering::Relaxed);
                GAME.head.store(n + 1, Ordering::Release);
            } else {
                self.carried_us = busy;
            }
        }
        self.last_end = end;
        self.idle_at_last_end = idle;
    }
}

/// Total nanoseconds the guest has spent idle and its frames have spent waiting for the renderer.
pub fn totals() -> (u64, u64) {
    (IDLE_NS.load(Ordering::Relaxed), BLOCKED_NS.load(Ordering::Relaxed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// The measurements are global, so the tests that set them take turns.
    static TURN: Mutex<()> = Mutex::new(());

    #[test]
    fn handover_records_shown_frames_only() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        set_mode(DEV);
        let mut h = Handover::default();
        let before = GAME.head.load(Ordering::Relaxed);
        for shown in [false, true, true] {
            h.begin();
            std::thread::sleep(std::time::Duration::from_millis(3));
            h.end(shown);
        }
        let frames = game_frames(0);
        assert_eq!(GAME.head.load(Ordering::Relaxed) - before, 2);
        let last = frames.last().unwrap();
        assert!(last.at_us > 0);
        set_mode(OFF);
    }

    #[test]
    fn idle_time_is_not_counted_as_game_time() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        set_mode(DEV);
        let mut h = Handover::default();
        h.begin();
        h.end(true);
        std::thread::sleep(std::time::Duration::from_millis(20));
        let t = idle_begin();
        std::thread::sleep(std::time::Duration::from_millis(20));
        idle_end(t);
        h.begin();
        h.end(true);
        let busy = game_frames(0).last().unwrap().busy_us;
        // Of the 40 ms between the hand-overs, 20 were spent idle.
        assert!((15_000..35_000).contains(&busy), "busy {busy} us");
        set_mode(OFF);
    }

    #[cfg(windows)]
    #[test]
    fn the_sampler_sees_a_busy_thread_and_the_memory() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        set_mode(DEV);
        system::start_sampler();
        let burner = std::thread::Builder::new()
            .name("burner".into())
            .spawn(|| {
                let end = Instant::now() + std::time::Duration::from_millis(2200);
                let mut n = 0u64;
                while Instant::now() < end {
                    n = n.wrapping_mul(31).wrapping_add(1);
                    std::hint::black_box(n);
                }
            })
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(1900));
        let s = system::latest();
        burner.join().unwrap();
        set_mode(OFF);
        eprintln!("{s:?}");
        assert!(s.process_cpu.unwrap() > 0.2, "{s:?}");
        let (share, name) = s.busiest_thread.clone().unwrap();
        assert!(share > 60.0 && name == "burner", "{s:?}");
        assert!(s.process_private.unwrap() > 1 << 20 && s.process_working_set.unwrap() > 1 << 20, "{s:?}");
        assert!(s.system_total.unwrap() >= s.system_used.unwrap());
    }
}
