//! Finds the OpenXR runtime the system uses (SteamVR, Meta's, Windows Mixed Reality's, or any
//! other) and loads it, as the Khronos loader would, but without that loader: the runtime's
//! manifest names its library, and the library hands over its `xrGetInstanceProcAddr`.
//!
//! Which runtime: the manifest in `XR_RUNTIME_JSON` if that is set, otherwise the one the
//! registry names as active (`HKLM\SOFTWARE\Khronos\OpenXR\1`, `ActiveRuntime`).

use openxr::sys;
use std::path::{Path, PathBuf};

/// The runtime's library, loaded, and how to reach its functions.
pub(crate) struct Runtime {
    pub get_instance_proc_addr: sys::pfn::GetInstanceProcAddr,
    /// The name its manifest gives, or the manifest's file name.
    pub name: String,
    /// Kept loaded while anything of the runtime's is in use; never let go before then.
    #[cfg(windows)]
    _library: windows_sys::Win32::Foundation::HMODULE,
}

// The library handle is only kept, never used from two threads at once.
unsafe impl Send for Runtime {}

/// Loads the runtime, or says why it cannot.
pub(crate) fn load() -> Result<Runtime, String> {
    // No OpenXR runtime exists for macOS, whatever `XR_RUNTIME_JSON` names.
    if cfg!(target_os = "macos") {
        return Err("VR is not available on macOS".into());
    }
    let manifest = manifest_path()?;
    let text = std::fs::read_to_string(&manifest).map_err(|e| format!("read the VR runtime's manifest {}: {e}", manifest.display()))?;
    let library = json_string(&text, "library_path").ok_or_else(|| format!("the VR runtime's manifest {} names no library", manifest.display()))?;
    let name = json_string(&text, "name")
        .unwrap_or_else(|| manifest.file_stem().map_or_else(|| "OpenXR".into(), |s| s.to_string_lossy().into_owned()));
    let library = library_location(&manifest, &library);
    open(&library, name)
}

/// The manifest of the runtime to use.
fn manifest_path() -> Result<PathBuf, String> {
    if let Some(path) = std::env::var_os("XR_RUNTIME_JSON").filter(|p| !p.is_empty()) {
        return Ok(PathBuf::from(path));
    }
    active_runtime().ok_or_else(|| {
        "no VR runtime is set up: start SteamVR, Meta Horizon Link or another OpenXR runtime and make it the active one".to_string()
    })
}

/// Where the library a manifest names is: as given if absolute, beside the manifest if it has
/// folders, or found the way the system finds libraries if it is a bare name.
fn library_location(manifest: &Path, library: &str) -> PathBuf {
    let path = Path::new(library);
    if path.is_absolute() || path.components().count() <= 1 {
        return path.to_path_buf();
    }
    manifest.parent().map_or_else(|| path.to_path_buf(), |dir| dir.join(path))
}

/// The value of the first `"key": "value"` in a JSON text, unescaped. The manifests are small
/// and plain; this reads just what is needed of them.
fn json_string(text: &str, key: &str) -> Option<String> {
    let quoted = format!("\"{key}\"");
    let mut from = 0;
    while let Some(at) = text[from..].find(&quoted) {
        let rest = text[from + at + quoted.len()..].trim_start();
        from += at + quoted.len();
        let Some(rest) = rest.strip_prefix(':') else { continue };
        let rest = rest.trim_start().strip_prefix('"')?;
        let mut out = String::new();
        let mut chars = rest.chars();
        while let Some(c) = chars.next() {
            match c {
                '"' => return Some(out),
                '\\' => match chars.next()? {
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    'r' => out.push('\r'),
                    'b' => out.push('\u{8}'),
                    'f' => out.push('\u{c}'),
                    'u' => {
                        let hex: String = chars.by_ref().take(4).collect();
                        out.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?).unwrap_or('\u{fffd}'));
                    }
                    other => out.push(other),
                },
                c => out.push(c),
            }
        }
        return None;
    }
    None
}

#[cfg(windows)]
fn active_runtime() -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
    let key = wide("SOFTWARE\\Khronos\\OpenXR\\1");
    let value = wide("ActiveRuntime");
    let mut buffer = vec![0u16; 1024];
    let mut size = (buffer.len() * 2) as u32;
    let status = unsafe {
        RegGetValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), value.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buffer.as_mut_ptr().cast(), &mut size)
    };
    if status != 0 {
        return None;
    }
    let len = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    Some(PathBuf::from(std::ffi::OsString::from_wide(&buffer[..len]))).filter(|p| !p.as_os_str().is_empty())
}

#[cfg(not(windows))]
fn active_runtime() -> Option<PathBuf> {
    None
}

#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Loads the library and agrees with it on the loader interface, as the Khronos loader does:
/// interface version 1, OpenXR 1.x.
#[cfg(windows)]
fn open(library: &Path, name: String) -> Result<Runtime, String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::FreeLibrary;
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW};
    let path: Vec<u16> = library.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    // A full path loads the libraries it needs from its own folder (SteamVR's are beside it).
    let flags = if library.is_absolute() { LOAD_WITH_ALTERED_SEARCH_PATH } else { 0 };
    let module = unsafe { LoadLibraryExW(path.as_ptr(), std::ptr::null_mut(), flags) };
    if module.is_null() {
        return Err(format!("load the VR runtime {name} ({}): error {}", library.display(), std::io::Error::last_os_error()));
    }
    let fail = |message: String| {
        unsafe { FreeLibrary(module) };
        Err(message)
    };
    let Some(negotiate) = (unsafe { GetProcAddress(module, c"xrNegotiateLoaderRuntimeInterface".as_ptr().cast()) }) else {
        return fail(format!("the VR runtime {name} ({}) is not an OpenXR runtime", library.display()));
    };
    type Negotiate = unsafe extern "system" fn(*const sys::NegotiateLoaderInfo, *mut sys::NegotiateRuntimeRequest) -> sys::Result;
    let negotiate: Negotiate = unsafe { std::mem::transmute(negotiate) };
    let info = sys::NegotiateLoaderInfo {
        struct_type: sys::LoaderInterfaceStructs::LOADER_INFO,
        struct_version: sys::LOADER_INFO_STRUCT_VERSION as u32,
        struct_size: std::mem::size_of::<sys::NegotiateLoaderInfo>(),
        min_interface_version: 1,
        max_interface_version: sys::CURRENT_LOADER_RUNTIME_VERSION as u32,
        min_api_version: sys::Version::new(1, 0, 0),
        max_api_version: sys::Version::new(1, 0x3ff, 0xfff),
    };
    let mut request = sys::NegotiateRuntimeRequest {
        struct_type: sys::LoaderInterfaceStructs::RUNTIME_REQUEST,
        struct_version: sys::RUNTIME_INFO_STRUCT_VERSION as u32,
        struct_size: std::mem::size_of::<sys::NegotiateRuntimeRequest>(),
        runtime_interface_version: 0,
        runtime_api_version: sys::Version::new(0, 0, 0),
        get_instance_proc_addr: None,
    };
    let result = unsafe { negotiate(&info, &mut request) };
    if result.into_raw() < 0 {
        return fail(format!("the VR runtime {name} would not start: {result:?}"));
    }
    match request.get_instance_proc_addr {
        Some(get_instance_proc_addr) if request.runtime_interface_version == 1 && request.runtime_api_version.major() == 1 => {
            Ok(Runtime { get_instance_proc_addr, name, _library: module })
        }
        _ => fail(format!("the VR runtime {name} speaks a version of OpenXR this game does not")),
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
fn open(_library: &Path, _name: String) -> Result<Runtime, String> {
    Err("VR is for Windows only".into())
}

#[cfg(target_os = "macos")]
fn open(_library: &Path, _name: String) -> Result<Runtime, String> {
    Err("VR is not available on macOS".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_runtime_manifest() {
        let steamvr = r#"{
            "file_format_version" : "1.0.0",
            "runtime" : {
                "VALVE_runtime_is_steamvr" : true,
                "library_path" : "bin\\vrclient_x64.dll",
                "name" : "SteamVR"
            }
        }"#;
        assert_eq!(json_string(steamvr, "library_path").as_deref(), Some("bin\\vrclient_x64.dll"));
        assert_eq!(json_string(steamvr, "name").as_deref(), Some("SteamVR"));
        assert_eq!(json_string(steamvr, "missing"), None);
        // A key's name inside a value is not the key.
        assert_eq!(json_string(r#"{"a": "name", "name": "B\u00e9"}"#, "name").as_deref(), Some("Bé"));
    }

    #[cfg(windows)]
    #[test]
    fn finds_the_library_beside_its_manifest() {
        let manifest = Path::new("C:\\Steam\\SteamVR\\steamxr_win64.json");
        assert_eq!(library_location(manifest, "bin\\vrclient_x64.dll"), Path::new("C:\\Steam\\SteamVR\\bin\\vrclient_x64.dll"));
        assert_eq!(library_location(manifest, "runtime.dll"), Path::new("runtime.dll"));
        assert_eq!(library_location(manifest, "D:\\xr\\runtime.dll"), Path::new("D:\\xr\\runtime.dll"));
    }

    #[cfg(not(windows))]
    #[test]
    fn finds_the_library_beside_its_manifest() {
        let manifest = Path::new("/opt/xr/runtime.json");
        assert_eq!(library_location(manifest, "lib/libruntime.so"), Path::new("/opt/xr/lib/libruntime.so"));
        assert_eq!(library_location(manifest, "libruntime.so"), Path::new("libruntime.so"));
        assert_eq!(library_location(manifest, "/usr/lib/libruntime.so"), Path::new("/usr/lib/libruntime.so"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn there_is_no_vr_on_macos() {
        assert_eq!(load().err().as_deref(), Some("VR is not available on macOS"));
    }
}
