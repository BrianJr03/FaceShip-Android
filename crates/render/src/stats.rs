//! Development aid (`--frame-log <file.csv>`): a timing log of every frame the window draws,
//! every game frame that arrives, and a sample of memory and CPU use four times a second,
//! written as CSV files when the game ends.
//!
//! - `<file>.csv`: one row per frame drawn: when it started (µs since the window opened), CPU
//!   time spent drawing it, waiting for its slot, and presenting it, GPU time (from timestamps),
//!   which game frame it was, whether it was blended or shown, and what it had to make first.
//! - `<file>.game.csv`: one row per game frame received, with the time spent pairing it with
//!   the frame before.
//! - `<file>.samples.csv`: GPU memory (the driver's count for this process, and what the
//!   renderer allocated), the process's working set and private bytes, and its CPU use.

use std::io::Write;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// What a frame drawn had to do besides drawing.
#[derive(Clone, Copy, Default)]
pub struct Counters {
    pub draws: u32,
    pub pipelines_made: u32,
    pub pipeline_us: u32,
    pub samplers_made: u32,
    pub uploads: u32,
    pub upload_bytes: u64,
    pub hd_uploads: u32,
    pub hd_bytes: u64,
    pub recreate_us: u32,
}

struct Row {
    start_us: u64,
    end_us: u64,
    cpu_us: u32,
    wait_us: u32,
    present_us: u32,
    blend_us: u32,
    gpu_us: Option<u32>,
    game_frame: u64,
    /// 0 drawn as the game made it, 1 blended between game frames.
    blended: bool,
    /// For a blended frame, how far from the frame before (0 to 1).
    t: Option<f32>,
    shown: bool,
    counters: Counters,
}

struct Arrival {
    at_us: u64,
    /// When it came, and when the console would show it.
    received_us: u64,
    due_us: Option<u64>,
    game_frame: u64,
    pair_us: u32,
    uploads: u32,
    upload_bytes: u64,
    draws: u32,
}

#[derive(Default, Clone, Copy)]
pub struct Memory {
    /// The driver's count of device-local memory this process uses, and its budget.
    pub vram_usage: u64,
    pub vram_budget: u64,
    /// Device-local memory the renderer reserved in blocks, and how much of it is in use.
    pub vram_reserved: u64,
    pub vram_used: u64,
    /// Host-visible buffers (vertices, indices, registers, staging).
    pub host_buffers: u64,
}

struct Sample {
    at_us: u64,
    /// Wall-clock time, in milliseconds since 1970, to line samples up with other tools'.
    unix_ms: u64,
    memory: Memory,
    working_set: u64,
    private_bytes: u64,
    /// Process CPU time over the interval, as a share of one core.
    cpu_cores: f32,
}

pub struct FrameLog {
    path: PathBuf,
    start: Instant,
    rows: Vec<Row>,
    arrivals: Vec<Arrival>,
    samples: Vec<Sample>,
    next_sample: Instant,
    last_cpu: Option<(Duration, Instant)>,
    /// The frame being drawn.
    pub now: Counters,
    /// Time spent blending the frame about to be drawn, and how far.
    pub blend_us: u32,
    pub t: Option<f32>,
}

/// Microseconds in `d`, saturating.
pub fn us(d: Duration) -> u32 {
    d.as_micros().min(u32::MAX as u128) as u32
}

const SAMPLE_EVERY: Duration = Duration::from_millis(250);

impl FrameLog {
    pub fn new(path: PathBuf) -> FrameLog {
        let start = Instant::now();
        FrameLog {
            path,
            start,
            rows: Vec::with_capacity(1 << 20),
            arrivals: Vec::with_capacity(1 << 16),
            samples: Vec::new(),
            next_sample: start,
            last_cpu: None,
            now: Counters::default(),
            blend_us: 0,
            t: None,
        }
    }

    fn at(&self, t: Instant) -> u64 {
        t.saturating_duration_since(self.start).as_micros() as u64
    }

    /// A game frame that came at `received`, to be shown by the console at `due`, is taken to
    /// be drawn now; pairing it with the one before took `pair`.
    #[allow(clippy::too_many_arguments)]
    pub fn arrival(
        &mut self,
        game_frame: u64,
        received: Instant,
        due: Option<Instant>,
        pair: Duration,
        uploads: u32,
        upload_bytes: u64,
        draws: u32,
    ) {
        let (at_us, received_us, due_us) = (self.at(Instant::now()), self.at(received), due.map(|d| self.at(d)));
        self.arrivals.push(Arrival { at_us, received_us, due_us, game_frame, pair_us: us(pair), uploads, upload_bytes, draws });
    }

    /// A frame was drawn from `start` to now. Returns its row, for its GPU time to be filled in.
    #[allow(clippy::too_many_arguments)]
    pub fn drawn(&mut self, start: Instant, wait: Duration, present: Duration, game_frame: u64, blended: bool, shown: bool) -> usize {
        let end = Instant::now();
        let cpu = end.saturating_duration_since(start).saturating_sub(wait).saturating_sub(present);
        self.rows.push(Row {
            start_us: self.at(start),
            end_us: self.at(end),
            cpu_us: us(cpu),
            wait_us: us(wait),
            present_us: us(present),
            blend_us: std::mem::take(&mut self.blend_us),
            gpu_us: None,
            game_frame,
            blended,
            t: self.t.take(),
            shown,
            counters: std::mem::take(&mut self.now),
        });
        self.rows.len() - 1
    }

    pub fn gpu_time(&mut self, row: usize, gpu_us: u32) {
        if let Some(r) = self.rows.get_mut(row) {
            r.gpu_us = Some(gpu_us);
        }
    }

    /// Whether a memory sample is due.
    pub fn sample_due(&self) -> bool {
        Instant::now() >= self.next_sample
    }

    pub fn sample(&mut self, memory: Memory) {
        let now = Instant::now();
        self.next_sample = now + SAMPLE_EVERY;
        let (working_set, private_bytes, cpu) = process_usage();
        let cpu_cores = match (self.last_cpu, cpu) {
            (Some((was, then)), Some(cpu)) => {
                let wall = now.saturating_duration_since(then).as_secs_f64();
                if wall > 0.0 { (cpu.saturating_sub(was).as_secs_f64() / wall) as f32 } else { 0.0 }
            }
            _ => 0.0,
        };
        self.last_cpu = cpu.map(|c| (c, now));
        let unix_ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
        self.samples.push(Sample { at_us: self.at(now), unix_ms, memory, working_set, private_bytes, cpu_cores });
    }

    /// Writes the three files.
    pub fn write(&self) -> std::io::Result<()> {
        let open = |suffix: &str| -> std::io::Result<std::io::BufWriter<std::fs::File>> {
            let mut name = self.path.clone().into_os_string();
            name.push(suffix);
            Ok(std::io::BufWriter::new(std::fs::File::create(PathBuf::from(name))?))
        };
        let mut f = std::io::BufWriter::new(std::fs::File::create(&self.path)?);
        writeln!(
            f,
            "start_us,end_us,cpu_us,wait_us,present_us,blend_us,gpu_us,game_frame,blended,shown,draws,pipelines_made,pipeline_us,samplers_made,uploads,upload_bytes,hd_uploads,hd_bytes,recreate_us,t"
        )?;
        for r in &self.rows {
            let c = &r.counters;
            writeln!(
                f,
                "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
                r.start_us,
                r.end_us,
                r.cpu_us,
                r.wait_us,
                r.present_us,
                r.blend_us,
                r.gpu_us.map_or(String::new(), |g| g.to_string()),
                r.game_frame,
                r.blended as u8,
                r.shown as u8,
                c.draws,
                c.pipelines_made,
                c.pipeline_us,
                c.samplers_made,
                c.uploads,
                c.upload_bytes,
                c.hd_uploads,
                c.hd_bytes,
                c.recreate_us,
                r.t.map_or(String::new(), |t| t.to_string())
            )?;
        }
        f.flush()?;
        let mut g = open(".game.csv")?;
        writeln!(g, "at_us,received_us,due_us,game_frame,pair_us,uploads,upload_bytes,draws")?;
        for a in &self.arrivals {
            let due = a.due_us.map_or(String::new(), |d| d.to_string());
            writeln!(g, "{},{},{},{},{},{},{},{}", a.at_us, a.received_us, due, a.game_frame, a.pair_us, a.uploads, a.upload_bytes, a.draws)?;
        }
        g.flush()?;
        let mut s = open(".samples.csv")?;
        writeln!(s, "at_us,unix_ms,vram_usage,vram_budget,vram_reserved,vram_used,host_buffers,working_set,private_bytes,cpu_cores")?;
        for x in &self.samples {
            let m = &x.memory;
            writeln!(
                s,
                "{},{},{},{},{},{},{},{},{},{:.3}",
                x.at_us, x.unix_ms, m.vram_usage, m.vram_budget, m.vram_reserved, m.vram_used, m.host_buffers, x.working_set, x.private_bytes, x.cpu_cores
            )?;
        }
        s.flush()
    }
}

/// The process's working set, private bytes and CPU time (user and kernel) so far.
#[cfg(windows)]
fn process_usage() -> (u64, u64, Option<Duration>) {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX};
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    // SAFETY: plain data out-parameters of the sizes the calls are told.
    unsafe {
        let process = GetCurrentProcess();
        let mut counters: PROCESS_MEMORY_COUNTERS_EX = std::mem::zeroed();
        counters.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        let ok = K32GetProcessMemoryInfo(process, &mut counters as *mut _ as *mut PROCESS_MEMORY_COUNTERS, counters.cb) != 0;
        let (ws, private) = if ok { (counters.WorkingSetSize as u64, counters.PrivateUsage as u64) } else { (0, 0) };
        let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
        let cpu = (GetProcessTimes(process, &mut created, &mut exited, &mut kernel, &mut user) != 0).then(|| {
            let ticks = |t: FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
            Duration::from_nanos((ticks(kernel) + ticks(user)) * 100)
        });
        (ws, private, cpu)
    }
}

#[cfg(not(windows))]
fn process_usage() -> (u64, u64, Option<Duration>) {
    (0, 0, None)
}
