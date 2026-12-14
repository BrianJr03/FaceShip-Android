//! WASAPI shared-mode output through raw COM calls (Windows only).
//!
//! The stream is 32-bit float stereo at the device's own mix rate, so the Windows mixer only
//! has to place two channels; it is event driven, with a 20 ms buffer. If the device goes away
//! (unplugged, disabled, its format changed) the thread opens it, or the default device, again.
//! Playing on the default device, it follows Windows' default when that is changed to another,
//! and a device named in the settings that was not there is moved to when it comes.

#![allow(unsafe_op_in_unsafe_fn)]

use crate::output::{Feeder, Settings, Shared};
use crate::resample::Frame;
use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::atomic::Ordering;
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Playing on the default device: how often the thread asks Windows which device that is now.
const DEFAULT_CHECK: Duration = Duration::from_secs(1);
/// How long the default device plays after the device the settings name was there but would
/// not open, before that one is tried again.
const NAMED_RETRY: Duration = Duration::from_secs(30);

type Hresult = i32;
type Handle = *mut c_void;

#[repr(C)]
#[derive(Clone, Copy)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

#[repr(C)]
struct PropertyKey {
    fmtid: Guid,
    pid: u32,
}

/// PROPVARIANT: a type tag, three reserved words, then a union (`pwszVal` first).
#[repr(C, align(8))]
struct PropVariant {
    vt: u16,
    reserved: [u16; 3],
    data: [usize; 2],
}

#[repr(C, packed)]
struct WaveFormatExtensible {
    format_tag: u16,
    channels: u16,
    samples_per_sec: u32,
    avg_bytes_per_sec: u32,
    block_align: u16,
    bits_per_sample: u16,
    cb_size: u16,
    valid_bits_per_sample: u16,
    channel_mask: u32,
    sub_format: Guid,
}

const CLSID_MM_DEVICE_ENUMERATOR: Guid =
    Guid { data1: 0xBCDE0395, data2: 0xE52F, data3: 0x467C, data4: [0x8E, 0x3D, 0xC4, 0x57, 0x92, 0x91, 0x69, 0x2E] };
const IID_IMM_DEVICE_ENUMERATOR: Guid =
    Guid { data1: 0xA95664D2, data2: 0x9614, data3: 0x4F35, data4: [0xA7, 0x46, 0xDE, 0x8D, 0xB6, 0x36, 0x17, 0xE6] };
const IID_IAUDIO_CLIENT: Guid =
    Guid { data1: 0x1CB9AD4C, data2: 0xDBFA, data3: 0x4C32, data4: [0xB1, 0x78, 0xC2, 0xF5, 0x68, 0xA7, 0x03, 0xB2] };
const IID_IAUDIO_RENDER_CLIENT: Guid =
    Guid { data1: 0xF294ACFC, data2: 0x3146, data3: 0x4483, data4: [0xA7, 0xBF, 0xAD, 0xDC, 0xA7, 0xC2, 0x60, 0xE2] };
const PKEY_DEVICE_FRIENDLY_NAME: PropertyKey = PropertyKey {
    fmtid: Guid { data1: 0xA45C254E, data2: 0xDF1C, data3: 0x4EFD, data4: [0x80, 0x20, 0x67, 0xD1, 0x46, 0xA8, 0x50, 0xE0] },
    pid: 14,
};
const KSDATAFORMAT_SUBTYPE_IEEE_FLOAT: Guid =
    Guid { data1: 0x00000003, data2: 0x0000, data3: 0x0010, data4: [0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71] };

const COINIT_MULTITHREADED: u32 = 0;
const CLSCTX_ALL: u32 = 0x17;
const E_RENDER: u32 = 0;
const E_CONSOLE: u32 = 0;
const DEVICE_STATE_ACTIVE: u32 = 1;
const STGM_READ: u32 = 0;
const VT_LPWSTR: u16 = 31;
const AUDCLNT_SHAREMODE_SHARED: i32 = 0;
const AUDCLNT_STREAMFLAGS_EVENTCALLBACK: u32 = 0x0004_0000;
const AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM: u32 = 0x8000_0000;
const AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY: u32 = 0x0800_0000;
const AUDCLNT_BUFFERFLAGS_SILENT: u32 = 2;
const WAVE_FORMAT_EXTENSIBLE: u16 = 0xFFFE;
const SPEAKER_FRONT_LEFT_RIGHT: u32 = 3;
/// The stream's buffer, in 100 ns units.
const BUFFER_DURATION: i64 = 200_000;

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoInitializeEx(reserved: *mut c_void, coinit: u32) -> Hresult;
    fn CoUninitialize();
    fn CoCreateInstance(clsid: *const Guid, outer: *mut c_void, context: u32, iid: *const Guid, out: *mut *mut c_void) -> Hresult;
    fn CoTaskMemFree(p: *mut c_void);
    fn PropVariantClear(p: *mut PropVariant) -> Hresult;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateEventW(attributes: *mut c_void, manual_reset: i32, initial: i32, name: *const u16) -> Handle;
    fn WaitForSingleObject(handle: Handle, ms: u32) -> u32;
    fn CloseHandle(handle: Handle) -> i32;
}

#[link(name = "avrt")]
unsafe extern "system" {
    fn AvSetMmThreadCharacteristicsW(task: *const u16, index: *mut u32) -> Handle;
    fn AvRevertMmThreadCharacteristics(handle: Handle) -> i32;
}

/// An owned COM interface pointer.
struct Com(*mut c_void);

impl Com {
    /// The function in vtable slot `n`.
    unsafe fn slot<F: Copy>(&self, n: usize) -> F {
        let vtable = *(self.0 as *const *const *const c_void);
        std::mem::transmute_copy(&*vtable.add(n))
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let release: unsafe extern "system" fn(*mut c_void) -> u32 = self.slot(2);
                release(self.0);
            }
        }
    }
}

fn check(hr: Hresult, what: &str) -> Result<(), String> {
    if hr < 0 {
        Err(format!("{what} failed ({:#010x})", hr as u32))
    } else {
        Ok(())
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

// Vtable slots, after IUnknown's three.
mod slot {
    pub const ENUM_AUDIO_ENDPOINTS: usize = 3;
    pub const GET_DEFAULT_AUDIO_ENDPOINT: usize = 4;
    pub const COLLECTION_GET_COUNT: usize = 3;
    pub const COLLECTION_ITEM: usize = 4;
    pub const DEVICE_ACTIVATE: usize = 3;
    pub const DEVICE_OPEN_PROPERTY_STORE: usize = 4;
    pub const DEVICE_GET_ID: usize = 5;
    pub const STORE_GET_VALUE: usize = 5;
    pub const CLIENT_INITIALIZE: usize = 3;
    pub const CLIENT_GET_BUFFER_SIZE: usize = 4;
    pub const CLIENT_GET_CURRENT_PADDING: usize = 6;
    pub const CLIENT_GET_MIX_FORMAT: usize = 8;
    pub const CLIENT_START: usize = 10;
    pub const CLIENT_STOP: usize = 11;
    pub const CLIENT_SET_EVENT_HANDLE: usize = 13;
    pub const CLIENT_GET_SERVICE: usize = 14;
    pub const RENDER_GET_BUFFER: usize = 3;
    pub const RENDER_RELEASE_BUFFER: usize = 4;
}

unsafe fn friendly_name(device: &Com) -> Option<String> {
    let open: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> Hresult =
        device.slot(slot::DEVICE_OPEN_PROPERTY_STORE);
    let mut store = Com(null_mut());
    if open(device.0, STGM_READ, &mut store.0) < 0 {
        return None;
    }
    let get: unsafe extern "system" fn(*mut c_void, *const PropertyKey, *mut PropVariant) -> Hresult =
        store.slot(slot::STORE_GET_VALUE);
    let mut value = PropVariant { vt: 0, reserved: [0; 3], data: [0; 2] };
    if get(store.0, &PKEY_DEVICE_FRIENDLY_NAME, &mut value) < 0 {
        return None;
    }
    let mut name = None;
    let text = value.data[0] as *const u16;
    if value.vt == VT_LPWSTR && !text.is_null() {
        let len = (0..).take_while(|&i| *text.add(i) != 0).count();
        name = Some(String::from_utf16_lossy(std::slice::from_raw_parts(text, len)));
    }
    PropVariantClear(&mut value);
    name
}

/// The active output devices, each with its name.
unsafe fn active_devices(enumerator: &Com) -> Vec<(Com, Option<String>)> {
    let enumerate: unsafe extern "system" fn(*mut c_void, u32, u32, *mut *mut c_void) -> Hresult =
        enumerator.slot(slot::ENUM_AUDIO_ENDPOINTS);
    let mut devices = Com(null_mut());
    if enumerate(enumerator.0, E_RENDER, DEVICE_STATE_ACTIVE, &mut devices.0) < 0 {
        return Vec::new();
    }
    let count_fn: unsafe extern "system" fn(*mut c_void, *mut u32) -> Hresult = devices.slot(slot::COLLECTION_GET_COUNT);
    let item: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> Hresult = devices.slot(slot::COLLECTION_ITEM);
    let mut count = 0;
    if count_fn(devices.0, &mut count) < 0 {
        return Vec::new();
    }
    let mut found = Vec::new();
    for i in 0..count {
        let mut device = Com(null_mut());
        if item(devices.0, i, &mut device.0) >= 0 {
            let name = friendly_name(&device);
            found.push((device, name));
        }
    }
    found
}

/// The active output device called `wanted`, if there is one.
unsafe fn find_device(enumerator: &Com, wanted: &str) -> Option<Com> {
    active_devices(enumerator).into_iter().find(|(_, name)| name.as_deref() == Some(wanted)).map(|(device, _)| device)
}

/// The names of the active output devices, in the system's order, each once. Asked on a
/// thread of its own, so the caller's COM state does not matter.
pub fn devices() -> Vec<String> {
    let listing = std::thread::Builder::new().name("audio-devices".into()).spawn(|| unsafe {
        let com = CoInitializeEx(null_mut(), COINIT_MULTITHREADED) >= 0;
        let mut names: Vec<String> = Vec::new();
        {
            let mut enumerator = Com(null_mut());
            if CoCreateInstance(&CLSID_MM_DEVICE_ENUMERATOR, null_mut(), CLSCTX_ALL, &IID_IMM_DEVICE_ENUMERATOR, &mut enumerator.0) >= 0 {
                for (_, name) in active_devices(&enumerator) {
                    if let Some(name) = name
                        && !names.contains(&name)
                    {
                        names.push(name);
                    }
                }
            }
        }
        if com {
            CoUninitialize();
        }
        names
    });
    listing.ok().and_then(|thread| thread.join().ok()).unwrap_or_default()
}

struct Stream {
    client: Com,
    render: Com,
    event: Handle,
    rate: u32,
    buffer_frames: u32,
    name: String,
    /// Playing on the default device (none was named, or the one named is not there): the
    /// enumerator to ask which that is now, the id of the one it was when opened, and the name
    /// of the device the settings name (empty if none) to look out for.
    default: Option<(Com, Option<Vec<u16>>, String)>,
    /// When the named device counts as back if it is there (later than opening when it was
    /// there but would not open).
    back_from: Instant,
}

impl Drop for Stream {
    fn drop(&mut self) {
        unsafe {
            let stop: unsafe extern "system" fn(*mut c_void) -> Hresult = self.client.slot(slot::CLIENT_STOP);
            stop(self.client.0);
            CloseHandle(self.event);
        }
    }
}

enum Ended {
    Stopped,
    Lost(String),
    /// Windows' default device is another now.
    Moved,
    /// The device named in the settings, missing when the stream was opened, is there now.
    Back,
}

/// The id Windows knows `device` by.
unsafe fn device_id(device: &Com) -> Option<Vec<u16>> {
    let get_id: unsafe extern "system" fn(*mut c_void, *mut *mut u16) -> Hresult = device.slot(slot::DEVICE_GET_ID);
    let mut id: *mut u16 = null_mut();
    if get_id(device.0, &mut id) < 0 || id.is_null() {
        return None;
    }
    let mut len = 0;
    while *id.add(len) != 0 {
        len += 1;
    }
    let owned = std::slice::from_raw_parts(id, len).to_vec();
    CoTaskMemFree(id as *mut c_void);
    Some(owned)
}

/// The id of Windows' default output device now; `None` when there is none.
unsafe fn default_id(enumerator: &Com) -> Option<Vec<u16>> {
    let default: unsafe extern "system" fn(*mut c_void, u32, u32, *mut *mut c_void) -> Hresult = enumerator.slot(slot::GET_DEFAULT_AUDIO_ENDPOINT);
    let mut device = Com(null_mut());
    if default(enumerator.0, E_RENDER, E_CONSOLE, &mut device.0) < 0 {
        return None;
    }
    device_id(&device)
}

impl Stream {
    /// Opens the device named `wanted`, or the default one if none is named, it is not there, or
    /// `named` is false (it would not open just now).
    unsafe fn open(wanted: &str, named: bool) -> Result<Stream, String> {
        let mut enumerator = Com(null_mut());
        check(
            CoCreateInstance(&CLSID_MM_DEVICE_ENUMERATOR, null_mut(), CLSCTX_ALL, &IID_IMM_DEVICE_ENUMERATOR, &mut enumerator.0),
            "creating the device enumerator",
        )?;
        let back_from = Instant::now() + if named { Duration::ZERO } else { NAMED_RETRY };
        let named = if wanted.is_empty() || !named { None } else { find_device(&enumerator, wanted) };
        let follows = named.is_none();
        let device = match named {
            Some(device) => device,
            None => {
                let default: unsafe extern "system" fn(*mut c_void, u32, u32, *mut *mut c_void) -> Hresult =
                    enumerator.slot(slot::GET_DEFAULT_AUDIO_ENDPOINT);
                let mut device = Com(null_mut());
                check(default(enumerator.0, E_RENDER, E_CONSOLE, &mut device.0), "finding the default output device")?;
                device
            }
        };
        let name = friendly_name(&device).unwrap_or_else(|| "unnamed device".into());
        let default = follows.then(|| {
            let id = device_id(&device);
            (enumerator, id, wanted.to_string())
        });

        let activate: unsafe extern "system" fn(*mut c_void, *const Guid, u32, *mut c_void, *mut *mut c_void) -> Hresult =
            device.slot(slot::DEVICE_ACTIVATE);
        let mut client = Com(null_mut());
        check(activate(device.0, &IID_IAUDIO_CLIENT, CLSCTX_ALL, null_mut(), &mut client.0), "opening the device")?;

        let mix_format: unsafe extern "system" fn(*mut c_void, *mut *mut u8) -> Hresult = client.slot(slot::CLIENT_GET_MIX_FORMAT);
        let mut mix: *mut u8 = null_mut();
        check(mix_format(client.0, &mut mix), "reading the device's format")?;
        let rate = (mix.add(4) as *const u32).read_unaligned();
        CoTaskMemFree(mix as *mut c_void);

        let format = WaveFormatExtensible {
            format_tag: WAVE_FORMAT_EXTENSIBLE,
            channels: 2,
            samples_per_sec: rate,
            avg_bytes_per_sec: rate * 8,
            block_align: 8,
            bits_per_sample: 32,
            cb_size: 22,
            valid_bits_per_sample: 32,
            channel_mask: SPEAKER_FRONT_LEFT_RIGHT,
            sub_format: KSDATAFORMAT_SUBTYPE_IEEE_FLOAT,
        };
        let initialize: unsafe extern "system" fn(*mut c_void, i32, u32, i64, i64, *const WaveFormatExtensible, *const Guid) -> Hresult =
            client.slot(slot::CLIENT_INITIALIZE);
        let flags = AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        check(
            initialize(client.0, AUDCLNT_SHAREMODE_SHARED, flags, BUFFER_DURATION, 0, &format, std::ptr::null()),
            "starting a stream",
        )?;

        let event = CreateEventW(null_mut(), 0, 0, std::ptr::null());
        if event.is_null() {
            return Err("could not create an event".into());
        }
        let set_event: unsafe extern "system" fn(*mut c_void, Handle) -> Hresult = client.slot(slot::CLIENT_SET_EVENT_HANDLE);
        if let Err(e) = check(set_event(client.0, event), "setting the stream's event") {
            CloseHandle(event);
            return Err(e);
        }
        let buffer_size: unsafe extern "system" fn(*mut c_void, *mut u32) -> Hresult = client.slot(slot::CLIENT_GET_BUFFER_SIZE);
        let get_service: unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> Hresult =
            client.slot(slot::CLIENT_GET_SERVICE);
        let mut buffer_frames = 0;
        let mut render = Com(null_mut());
        let opened = check(buffer_size(client.0, &mut buffer_frames), "reading the buffer size")
            .and_then(|_| check(get_service(client.0, &IID_IAUDIO_RENDER_CLIENT, &mut render.0), "opening the render client"));
        if let Err(e) = opened {
            CloseHandle(event);
            return Err(e);
        }
        let stream = Stream { client, render, event, rate, buffer_frames, name, default, back_from };
        // Start from a buffer of silence.
        let mut data = null_mut();
        let get_buffer: unsafe extern "system" fn(*mut c_void, u32, *mut *mut u8) -> Hresult =
            stream.render.slot(slot::RENDER_GET_BUFFER);
        let release_buffer: unsafe extern "system" fn(*mut c_void, u32, u32) -> Hresult =
            stream.render.slot(slot::RENDER_RELEASE_BUFFER);
        check(get_buffer(stream.render.0, buffer_frames, &mut data), "filling the buffer")?;
        check(release_buffer(stream.render.0, buffer_frames, AUDCLNT_BUFFERFLAGS_SILENT), "filling the buffer")?;
        let start: unsafe extern "system" fn(*mut c_void) -> Hresult = stream.client.slot(slot::CLIENT_START);
        check(start(stream.client.0), "starting playback")?;
        Ok(stream)
    }

    unsafe fn play(&self, shared: &Shared) -> Ended {
        let padding_fn: unsafe extern "system" fn(*mut c_void, *mut u32) -> Hresult = self.client.slot(slot::CLIENT_GET_CURRENT_PADDING);
        let get_buffer: unsafe extern "system" fn(*mut c_void, u32, *mut *mut u8) -> Hresult = self.render.slot(slot::RENDER_GET_BUFFER);
        let release_buffer: unsafe extern "system" fn(*mut c_void, u32, u32) -> Hresult = self.render.slot(slot::RENDER_RELEASE_BUFFER);
        let mut feeder = Feeder::new(self.rate, shared.volume());
        let mut frames: Vec<Frame> = vec![[0.0; 2]; self.buffer_frames as usize];
        let mut checked = Instant::now();
        loop {
            if shared.stop.load(Ordering::Relaxed) {
                return Ended::Stopped;
            }
            if let Some((enumerator, id, wanted)) = &self.default
                && checked.elapsed() >= DEFAULT_CHECK
            {
                checked = Instant::now();
                if !wanted.is_empty() && Instant::now() >= self.back_from && find_device(enumerator, wanted).is_some() {
                    return Ended::Back;
                }
                let now = default_id(enumerator);
                if now.is_some() && now != *id {
                    return Ended::Moved;
                }
            }
            WaitForSingleObject(self.event, 100);
            let mut padding = 0;
            if let Err(e) = check(padding_fn(self.client.0, &mut padding), "reading the buffer's fill") {
                return Ended::Lost(e);
            }
            let free = self.buffer_frames.saturating_sub(padding) as usize;
            if free == 0 {
                continue;
            }
            let gaps = feeder.gaps;
            shared.brief(&mut feeder);
            feeder.fill(&mut shared.queue.lock().unwrap(), &mut frames[..free]);
            // Hushed with the game's sound: the remote's fades with its own short ramp.
            let heard = if shared.hushed.load(std::sync::atomic::Ordering::Relaxed) { 0.0 } else { 1.0 };
            for speaker in &shared.speakers {
                speaker.lock().unwrap().mix_into(&mut frames[..free], self.rate, shared.effects() * shared.volume() * heard);
            }
            if feeder.gaps != gaps {
                eprintln!("[audio] the game's sound arrived late; gap {} in playback", feeder.gaps);
            }
            let mut data = null_mut();
            if let Err(e) = check(get_buffer(self.render.0, free as u32, &mut data), "writing the buffer") {
                return Ended::Lost(e);
            }
            std::ptr::copy_nonoverlapping(frames.as_ptr() as *const u8, data, free * std::mem::size_of::<Frame>());
            if let Err(e) = check(release_buffer(self.render.0, free as u32, 0), "writing the buffer") {
                return Ended::Lost(e);
            }
        }
    }
}

/// The audio thread: opens the device, reports the outcome on `ready`, then plays until asked
/// to stop, reopening the device if it is lost.
pub fn run(shared: Arc<Shared>, settings: Settings, ready: Sender<Result<String, String>>) {
    unsafe {
        let com = CoInitializeEx(null_mut(), COINIT_MULTITHREADED) >= 0;
        let mut task = 0;
        let task_name = wide("Pro Audio");
        let mmcss = AvSetMmThreadCharacteristicsW(task_name.as_ptr(), &mut task);
        let mut ready = Some(ready);
        // False after the named device would not open: the default plays a while instead.
        let mut named = true;
        let mut said = false;
        while !shared.stop.load(Ordering::Relaxed) {
            match Stream::open(&settings.device, named) {
                Ok(stream) => {
                    (named, said) = (true, false);
                    if let Some(ready) = ready.take() {
                        let _ = ready.send(Ok(stream.name.clone()));
                    }
                    match stream.play(&shared) {
                        Ended::Stopped => break,
                        Ended::Lost(e) => {
                            eprintln!("[audio] lost {}: {e}; opening it again", stream.name);
                            // Start the new stream from current sound, not what piled up.
                            shared.drop_waiting();
                            std::thread::sleep(Duration::from_millis(300));
                        }
                        Ended::Moved => {
                            eprintln!("[audio] Windows' default output device is no longer {}: moving to it", stream.name);
                            drop(stream);
                            shared.drop_waiting();
                        }
                        Ended::Back => {
                            eprintln!("[audio] the output device the settings name is back: moving to it from {}", stream.name);
                            drop(stream);
                            shared.drop_waiting();
                        }
                    }
                }
                Err(e) if named && !settings.device.is_empty() => {
                    if !said {
                        eprintln!("[audio] {e} with {}: trying Windows' default output device instead for now", settings.device);
                        said = true;
                    }
                    named = false;
                }
                Err(e) => {
                    named = true;
                    if let Some(ready) = ready.take() {
                        let _ = ready.send(Err(e));
                        break;
                    }
                    // Keep trying, quietly, until a device comes back.
                    shared.drop_waiting();
                    std::thread::sleep(Duration::from_millis(500));
                }
            }
        }
        if !mmcss.is_null() {
            AvRevertMmThreadCharacteristics(mmcss);
        }
        if com {
            CoUninitialize();
        }
    }
}
