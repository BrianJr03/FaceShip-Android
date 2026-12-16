//! What the machine reports about the game: processor time (the process and its busiest
//! thread), memory, and the graphics card's load. A sampler thread reads them twice a second
//! while the overlay is on and publishes them here; the renderer reads the last values.

use std::sync::Mutex;

/// The numbers the sampler last measured.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    /// The game's processor use, as a share of the whole machine (all logical processors), 0 to 100.
    pub process_cpu: Option<f32>,
    /// The busiest thread's use of one processor, 0 to 100, and its name.
    pub busiest_thread: Option<(f32, String)>,
    /// Memory the game has committed (its private bytes) and keeps in RAM (its working set).
    pub process_private: Option<u64>,
    pub process_working_set: Option<u64>,
    /// Physical memory in use on the machine, and in all.
    pub system_used: Option<u64>,
    pub system_total: Option<u64>,
    /// How busy the graphics card is with this process, as Windows counts it per process (the
    /// busiest of its engines, as Task Manager shows), 0 to 100.
    pub gpu_usage: Option<f32>,
}

static LATEST: Mutex<Snapshot> = Mutex::new(Snapshot {
    process_cpu: None,
    busiest_thread: None,
    process_private: None,
    process_working_set: None,
    system_used: None,
    system_total: None,
    gpu_usage: None,
});

/// The last numbers the sampler published.
pub fn latest() -> Snapshot {
    LATEST.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Names the calling thread as the one that draws, for the busiest-thread readout.
pub fn name_render_thread() {
    #[cfg(windows)]
    windows::RENDER_THREAD.store(unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() }, std::sync::atomic::Ordering::Relaxed);
    #[cfg(target_os = "linux")]
    if let Some(id) = linux::this_thread() {
        linux::RENDER_THREAD.store(id, std::sync::atomic::Ordering::Relaxed);
    }
}

/// Starts the sampler thread if it is not running yet. It does nothing unless the full overlay
/// is on: the frame counter alone shows none of what it reads.
pub fn start_sampler() {
    #[cfg(windows)]
    windows::start();
    #[cfg(target_os = "linux")]
    linux::start();
}

/// Linux: the same numbers from `/proc`. The graphics card's load is what its driver says of
/// the process's own use of each of its engines in nanoseconds (`drm-engine-*` in
/// `/proc/self/fdinfo`, as `amdgpu`, `i915` and other kernel drivers count it), the busiest
/// engine's. NVIDIA's own driver says nothing there, and Intel's `xe` counts cycles instead,
/// which are not read.
#[cfg(target_os = "linux")]
mod linux {
    use super::{LATEST, Snapshot};
    use std::collections::HashMap;
    use std::sync::Once;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::{Duration, Instant};

    pub static RENDER_THREAD: AtomicU32 = AtomicU32::new(0);
    /// Clock ticks a second, as `/proc` counts processor time (`USER_HZ`, 100 on Linux).
    const TICKS: f64 = 100.0;

    pub fn start() {
        static ONCE: Once = Once::new();
        ONCE.call_once(|| {
            let _ = std::thread::Builder::new().name("perf-sampler".into()).spawn(run);
        });
    }

    /// The calling thread's id, from `/proc/thread-self` (`<process>/task/<thread>`).
    pub fn this_thread() -> Option<u32> {
        std::fs::read_link("/proc/thread-self").ok()?.file_name()?.to_str()?.parse().ok()
    }

    /// The processor time a `stat` file counts (user and system), in ticks.
    fn stat_ticks(text: &str) -> Option<u64> {
        // The fields after the name, which is in brackets and may hold anything: the state is
        // the third field, user and system time the fourteenth and fifteenth.
        let fields: Vec<&str> = text.rsplit_once(')')?.1.split_whitespace().collect();
        Some(fields.get(11)?.parse::<u64>().ok()? + fields.get(12)?.parse::<u64>().ok()?)
    }

    /// Per-thread processor time.
    struct Threads {
        /// For each thread of this process: its processor time at the last sample.
        known: HashMap<u32, u64>,
    }

    impl Threads {
        /// The thread that used the most processor time since the last call, as a share of one
        /// processor over `wall` seconds, and its name (as it is now: a thread names itself once
        /// it runs).
        fn busiest(&mut self, wall: f64) -> Option<(f32, String)> {
            let mut seen = HashMap::new();
            let mut best: Option<(u64, u32)> = None;
            for entry in std::fs::read_dir("/proc/self/task").ok()?.flatten() {
                let Some(id) = entry.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else { continue };
                let Some(ticks) = std::fs::read_to_string(entry.path().join("stat")).ok().as_deref().and_then(stat_ticks) else { continue };
                if let Some(before) = self.known.get(&id) {
                    let used = ticks.saturating_sub(*before);
                    if best.is_none_or(|(most, _)| used > most) {
                        best = Some((used, id));
                    }
                }
                seen.insert(id, ticks);
            }
            self.known = seen;
            let (used, id) = best?;
            let name = match id == RENDER_THREAD.load(Ordering::Relaxed) {
                true => "render".into(),
                false => std::fs::read_to_string(format!("/proc/self/task/{id}/comm")).map(|n| n.trim().to_string()).unwrap_or_else(|_| format!("thread {id}")),
            };
            Some(((used as f64 / TICKS / wall.max(1e-3) * 100.0).clamp(0.0, 100.0) as f32, name))
        }
    }

    /// A number of kibibytes `/proc` gives on the line beginning `key`, in bytes.
    fn kib(text: &str, key: &str) -> Option<u64> {
        let line = text.lines().find(|l| l.starts_with(key))?;
        Some(line[key.len()..].trim().trim_end_matches("kB").trim().parse::<u64>().ok()? * 1024)
    }

    fn memory() -> (Option<u64>, Option<u64>, Option<u64>, Option<u64>) {
        let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
        let info = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
        // (A kernel older than 4.5 does not say: nor does WSL 1's.)
        let private = kib(&status, "RssAnon:").map(|anon| anon + kib(&status, "VmSwap:").unwrap_or(0));
        let total = kib(&info, "MemTotal:");
        // What could be had without swapping, as the kernel reckons it; before 3.14, the free
        // memory and the caches it can drop.
        let available = kib(&info, "MemAvailable:").or_else(|| Some(kib(&info, "MemFree:")? + kib(&info, "Buffers:").unwrap_or(0) + kib(&info, "Cached:").unwrap_or(0)));
        (private, kib(&status, "VmRSS:"), total.zip(available).map(|(t, a)| t.saturating_sub(a)), total)
    }

    /// The time each of the graphics card's engines has spent on this process, in
    /// nanoseconds, as its driver says in the process's open files' `fdinfo`, divided by how
    /// many of that engine it has.
    fn gpu_times() -> HashMap<String, f64> {
        let mut clients: HashMap<(String, String), (f64, f64)> = HashMap::new();
        let Ok(files) = std::fs::read_dir("/proc/self/fdinfo") else { return HashMap::new() };
        for file in files.flatten() {
            let Ok(text) = std::fs::read_to_string(file.path()) else { continue };
            let Some(client) = text.lines().find_map(|l| l.strip_prefix("drm-client-id:")).map(|c| c.trim().to_string()) else { continue };
            for line in text.lines() {
                if let Some(rest) = line.strip_prefix("drm-engine-capacity-") {
                    if let Some((engine, n)) = rest.split_once(':') {
                        let n = n.trim().parse::<f64>().unwrap_or(1.0).max(1.0);
                        clients.entry((client.clone(), engine.to_string())).or_insert((0.0, 1.0)).1 = n;
                    }
                } else if let Some(rest) = line.strip_prefix("drm-engine-")
                    && let Some((engine, time)) = rest.split_once(':')
                    && let Some(ns) = time.trim().strip_suffix("ns").and_then(|n| n.trim().parse::<f64>().ok())
                {
                    clients.entry((client.clone(), engine.to_string())).or_insert((0.0, 1.0)).0 = ns;
                }
            }
        }
        let mut engines: HashMap<String, f64> = HashMap::new();
        for ((_, engine), (ns, capacity)) in clients {
            *engines.entry(engine).or_default() += ns / capacity;
        }
        engines
    }

    fn run() {
        let processors = std::thread::available_parallelism().map_or(1, |n| n.get()) as f64;
        let mut threads = Threads { known: HashMap::new() };
        let mut last: Option<(Instant, u64, HashMap<String, f64>)> = None;
        loop {
            if crate::mode() != crate::DEV {
                // Counters measure since the last reading, so start afresh when the overlay comes back.
                last = None;
                threads.known.clear();
                std::thread::sleep(Duration::from_millis(250));
                continue;
            }
            let now = Instant::now();
            let cpu = std::fs::read_to_string("/proc/self/stat").ok().as_deref().and_then(stat_ticks);
            let gpu = gpu_times();
            let mut snapshot = Snapshot::default();
            match (&last, cpu) {
                (Some((then, before, gpu_before)), Some(total)) => {
                    let wall = now.duration_since(*then).as_secs_f64();
                    snapshot.process_cpu = Some((total.saturating_sub(*before) as f64 / TICKS / wall.max(1e-3) * 100.0 / processors).clamp(0.0, 100.0) as f32);
                    snapshot.busiest_thread = threads.busiest(wall);
                    let busiest = gpu.iter().filter_map(|(engine, ns)| Some(ns - gpu_before.get(engine)?)).fold(None, |most: Option<f64>, ns| Some(most.map_or(ns, |m| m.max(ns))));
                    snapshot.gpu_usage = busiest.map(|ns| (ns / (wall * 1e9) * 100.0).clamp(0.0, 100.0) as f32);
                }
                _ => {
                    threads.busiest(1.0);
                }
            }
            last = cpu.map(|t| (now, t, gpu));
            (snapshot.process_private, snapshot.process_working_set, snapshot.system_used, snapshot.system_total) = memory();
            *LATEST.lock().unwrap_or_else(|e| e.into_inner()) = snapshot;
            std::thread::sleep(Duration::from_millis(500));
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn a_threads_time_is_read_past_a_name_with_brackets_and_spaces() {
            let stat = "1234 (a (b) c) R 1 2 3 4 5 6 7 8 9 10 250 50 0 0 20 0 1 0";
            assert_eq!(stat_ticks(stat), Some(300));
        }

        #[test]
        fn memory_is_read_in_kibibytes() {
            assert_eq!(kib("VmRSS:\t  2048 kB\nRssAnon:\t1024 kB\n", "RssAnon:"), Some(1024 * 1024));
        }
    }
}

#[cfg(windows)]
mod windows {
    use super::{LATEST, Snapshot};
    use std::collections::HashMap;
    use std::sync::Once;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next};
    use windows_sys::Win32::System::Performance::{
        PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA, PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData,
        PdhGetFormattedCounterArrayW, PdhOpenQueryW,
    };
    use windows_sys::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX};
    use windows_sys::Win32::System::SystemInformation::{GetSystemInfo, GlobalMemoryStatusEx, MEMORYSTATUSEX, SYSTEM_INFO};
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, GetCurrentProcessId, GetProcessTimes, GetThreadDescription, GetThreadTimes, OpenThread, THREAD_QUERY_LIMITED_INFORMATION,
    };

    pub static RENDER_THREAD: AtomicU32 = AtomicU32::new(0);

    pub fn start() {
        static ONCE: Once = Once::new();
        ONCE.call_once(|| {
            let _ = std::thread::Builder::new().name("perf-sampler".into()).spawn(run);
        });
    }

    fn ticks(t: &FILETIME) -> u64 {
        (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)
    }

    fn process_ticks() -> Option<u64> {
        let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        let (mut create, mut exit, mut kernel, mut user) = (zero, zero, zero, zero);
        // SAFETY: the pseudo-handle for this process is always valid; the out parameters are live locals.
        let ok = unsafe { GetProcessTimes(GetCurrentProcess(), &mut create, &mut exit, &mut kernel, &mut user) };
        (ok != 0).then(|| ticks(&kernel) + ticks(&user))
    }

    /// Per-thread processor time, read through a snapshot of the system's threads.
    struct Threads {
        pid: u32,
        /// For each thread of this process: its name, and its processor time at the last sample.
        known: HashMap<u32, (String, u64)>,
    }

    impl Threads {
        fn name(thread: HANDLE, id: u32) -> String {
            if id == RENDER_THREAD.load(Ordering::Relaxed) {
                return "render".into();
            }
            let mut text: *mut u16 = std::ptr::null_mut();
            // SAFETY: `thread` is an open handle with query access; on success `text` is a
            // system-allocated string that is freed below.
            let hr = unsafe { GetThreadDescription(thread, &mut text) };
            let mut name = String::new();
            if hr >= 0 && !text.is_null() {
                let mut len = 0;
                // SAFETY: the string is NUL-terminated.
                unsafe {
                    while *text.add(len) != 0 {
                        len += 1;
                    }
                    name = String::from_utf16_lossy(std::slice::from_raw_parts(text, len));
                }
            }
            if !text.is_null() {
                // SAFETY: allocated by GetThreadDescription for this call.
                unsafe { windows_sys::Win32::Foundation::LocalFree(text as _) };
            }
            if name.is_empty() { format!("thread {id}") } else { name }
        }

        /// The busiest thread's use of one processor over `wall_ticks`, and its name.
        fn busiest(&mut self, wall_ticks: u64) -> Option<(f32, String)> {
            // SAFETY: a snapshot of the system's threads; closed below.
            let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
            if snapshot == INVALID_HANDLE_VALUE {
                return None;
            }
            let mut entry = THREADENTRY32 { dwSize: std::mem::size_of::<THREADENTRY32>() as u32, ..Default::default() };
            let mut best: Option<(f32, String)> = None;
            let mut seen = Vec::new();
            // SAFETY: `entry` is sized as the API requires; the snapshot handle is open.
            let mut more = unsafe { Thread32First(snapshot, &mut entry) } != 0;
            while more {
                if entry.th32OwnerProcessID == self.pid {
                    let id = entry.th32ThreadID;
                    // SAFETY: opening by id with query-only access; the handle is closed below.
                    let thread = unsafe { OpenThread(THREAD_QUERY_LIMITED_INFORMATION, 0, id) };
                    if !thread.is_null() {
                        let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
                        let (mut create, mut exit, mut kernel, mut user) = (zero, zero, zero, zero);
                        // SAFETY: the handle is open; the out parameters are live locals.
                        if unsafe { GetThreadTimes(thread, &mut create, &mut exit, &mut kernel, &mut user) } != 0 {
                            let total = ticks(&kernel) + ticks(&user);
                            let name = match self.known.get(&id) {
                                Some((name, _)) => name.clone(),
                                None => Self::name(thread, id),
                            };
                            if let Some((_, before)) = self.known.get(&id) {
                                let share = total.saturating_sub(*before) as f32 * 100.0 / wall_ticks.max(1) as f32;
                                if best.as_ref().is_none_or(|(b, _)| share > *b) {
                                    best = Some((share.min(100.0), name.clone()));
                                }
                            }
                            seen.push((id, name, total));
                        }
                        // SAFETY: closing the handle opened above.
                        unsafe { CloseHandle(thread) };
                    }
                }
                // SAFETY: as above.
                more = unsafe { Thread32Next(snapshot, &mut entry) } != 0;
            }
            // SAFETY: closing the snapshot opened above.
            unsafe { CloseHandle(snapshot) };
            self.known = seen.into_iter().map(|(id, name, total)| (id, (name, total))).collect();
            best
        }
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Windows' per-process graphics-engine counters.
    struct GpuCounter {
        query: PDH_HQUERY,
        counter: PDH_HCOUNTER,
        tag: Vec<u16>,
    }

    impl GpuCounter {
        fn open() -> Option<GpuCounter> {
            let mut query: PDH_HQUERY = std::ptr::null_mut();
            let mut counter: PDH_HCOUNTER = std::ptr::null_mut();
            let path = wide("\\GPU Engine(*)\\Utilization Percentage");
            // SAFETY: out parameters are live locals; the path is NUL-terminated.
            unsafe {
                if PdhOpenQueryW(std::ptr::null(), 0, &mut query) != 0 {
                    return None;
                }
                if PdhAddEnglishCounterW(query, path.as_ptr(), 0, &mut counter) != 0 {
                    PdhCloseQuery(query);
                    return None;
                }
                PdhCollectQueryData(query);
            }
            Some(GpuCounter { query, counter, tag: wide(&format!("pid_{}_", unsafe { GetCurrentProcessId() })) })
        }

        /// The busiest engine's use by this process since the last call, 0 to 100.
        fn read(&mut self) -> Option<f32> {
            let mut size = 0u32;
            let mut count = 0u32;
            // SAFETY: the query and counter are open; buffers are sized by the API's own answer.
            unsafe {
                if PdhCollectQueryData(self.query) != 0 {
                    return None;
                }
                if PdhGetFormattedCounterArrayW(self.counter, PDH_FMT_DOUBLE, &mut size, &mut count, std::ptr::null_mut()) != PDH_MORE_DATA {
                    return None;
                }
                // The items point into the same buffer, after the item array.
                let mut buffer = vec![0u64; (size as usize).div_ceil(8)];
                let items = buffer.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
                if PdhGetFormattedCounterArrayW(self.counter, PDH_FMT_DOUBLE, &mut size, &mut count, items) != 0 {
                    return None;
                }
                let tag = &self.tag[..self.tag.len() - 1];
                // Engines of one kind add up (a process may have several of the same kind); the busiest kind counts.
                let mut kinds: HashMap<String, f64> = HashMap::new();
                for i in 0..count as usize {
                    let item = &*items.add(i);
                    let mut len = 0;
                    while *item.szName.add(len) != 0 {
                        len += 1;
                    }
                    let name = std::slice::from_raw_parts(item.szName, len);
                    if !name.starts_with(tag) || item.FmtValue.CStatus & 0x8000_0000 != 0 && item.FmtValue.CStatus != 0 {
                        continue;
                    }
                    let name = String::from_utf16_lossy(name);
                    let kind = name.rsplit_once("engtype_").map_or("", |(_, k)| k).to_string();
                    *kinds.entry(kind).or_default() += item.FmtValue.Anonymous.doubleValue;
                }
                (!kinds.is_empty()).then(|| kinds.values().copied().fold(0.0, f64::max).clamp(0.0, 100.0) as f32)
            }
        }
    }

    impl Drop for GpuCounter {
        fn drop(&mut self) {
            // SAFETY: closing the query opened in `open`.
            unsafe { PdhCloseQuery(self.query) };
        }
    }

    fn memory() -> (Option<u64>, Option<u64>, Option<u64>, Option<u64>) {
        let mut counters: PROCESS_MEMORY_COUNTERS_EX = unsafe { std::mem::zeroed() };
        counters.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        // SAFETY: the buffer is a live local of the size passed. The extended structure begins with the basic one.
        let ok = unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut counters as *mut _ as *mut PROCESS_MEMORY_COUNTERS, counters.cb) } != 0;
        let mut status: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
        status.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        // SAFETY: as above.
        let sys = unsafe { GlobalMemoryStatusEx(&mut status) } != 0;
        (
            ok.then_some(counters.PrivateUsage as u64),
            ok.then_some(counters.WorkingSetSize as u64),
            sys.then(|| status.ullTotalPhys.saturating_sub(status.ullAvailPhys)),
            sys.then_some(status.ullTotalPhys),
        )
    }

    fn run() {
        let mut system: SYSTEM_INFO = unsafe { std::mem::zeroed() };
        // SAFETY: fills a live local.
        unsafe { GetSystemInfo(&mut system) };
        let processors = system.dwNumberOfProcessors.max(1) as f32;
        let mut threads = Threads { pid: unsafe { GetCurrentProcessId() }, known: HashMap::new() };
        let mut gpu: Option<GpuCounter> = None;
        let mut gpu_opened = Instant::now();
        let mut last: Option<(Instant, u64)> = None;
        loop {
            if crate::mode() != crate::DEV {
                // Counters measure since the last reading, so start afresh when the overlay comes back.
                last = None;
                threads.known.clear();
                gpu = None;
                std::thread::sleep(Duration::from_millis(250));
                continue;
            }
            let now = Instant::now();
            let cpu_ticks = process_ticks();
            let mut snapshot = Snapshot::default();
            if let (Some((then, before)), Some(total)) = (last, cpu_ticks) {
                let wall = now.duration_since(then).as_secs_f64();
                let wall_ticks = (wall * 10_000_000.0) as u64;
                snapshot.process_cpu = Some((total.saturating_sub(before) as f64 / wall_ticks.max(1) as f64 * 100.0 / f64::from(processors)).clamp(0.0, 100.0) as f32);
                snapshot.busiest_thread = threads.busiest(wall_ticks);
            } else {
                threads.busiest(1);
            }
            last = cpu_ticks.map(|t| (now, t));
            (snapshot.process_private, snapshot.process_working_set, snapshot.system_used, snapshot.system_total) = memory();
            // Engines of a process appear when it first uses them, so look for new ones now and then.
            if gpu.is_none() || gpu_opened.elapsed() > Duration::from_secs(30) {
                gpu = GpuCounter::open();
                gpu_opened = Instant::now();
            }
            snapshot.gpu_usage = gpu.as_mut().and_then(GpuCounter::read);
            *LATEST.lock().unwrap_or_else(|e| e.into_inner()) = snapshot;
            std::thread::sleep(Duration::from_millis(500));
        }
    }
}
