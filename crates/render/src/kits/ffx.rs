//! AMD FidelityFX SDK 2.4.0's upscaler (FSR 3.1) through its API (`ffx_api.h`, `ffx_api_types.h`,
//! `vk/ffx_api_vk.h`, `ffx_upscale.h`), declared as those headers lay it out. The loader
//! (`amd_fidelityfx_loader_vk.dll`) finds the upscaler's own program beside itself.

use super::Library;
use ash::vk;
use ash::vk::Handle;
use std::ffi::c_void;

/// The program the game loads; it loads the effects' own programs from its folder.
pub(crate) const LOADER: &str = "amd_fidelityfx_loader_vk.dll";

const RETURN_OK: u32 = 0;

// Descriptor types.
const CREATE_BACKEND_VK: u64 = 0x0100_0003;
const CREATE_UPSCALE: u64 = 0x0001_0000;
const DISPATCH_UPSCALE: u64 = 0x0001_0001;
const CONFIGURE_UPSCALE: u64 = 0x0001_0007;
const CREATE_UPSCALE_VERSION: u64 = 0x0001_000b;
const QUERY_VERSIONS: u64 = 4;
const OVERRIDE_VERSION: u64 = 5;
const QUERY_PROVIDER_VERSION: u64 = 6;

/// The upscaler API version these declarations follow (4.1.2: `FFX_UPSCALER_MAKE_VERSION`).
const UPSCALER_VERSION: u32 = (4 << 22) | (1 << 12) | 2;

// `FfxApiCreateContextUpscaleFlags`.
const ENABLE_DEBUG_CHECKING: u32 = 1 << 7;
const ENABLE_NON_LINEAR_COLORSPACE: u32 = 1 << 8;
// `FfxApiDispatchFsrUpscaleFlags`.
const FLAG_NON_LINEAR_COLOR_SRGB: u32 = 1 << 1;

// `FfxApiResourceState`.
const STATE_UNORDERED_ACCESS: u32 = 1 << 1;
const STATE_PIXEL_COMPUTE_READ: u32 = (1 << 2) | (1 << 3);
// `FfxApiResourceUsage`.
const USAGE_READ_ONLY: u32 = 0;
const USAGE_UAV: u32 = 1 << 1;
const USAGE_DEPTHTARGET: u32 = 1 << 2;
// `FfxApiResourceType`.
const TYPE_TEXTURE2D: u32 = 2;

#[repr(C)]
struct Header {
    kind: u64,
    next: *mut Header,
}

impl Header {
    fn of(kind: u64) -> Header {
        Header { kind, next: std::ptr::null_mut() }
    }
}

#[repr(C)]
struct DeviceContext {
    device: vk::Device,
    physical: vk::PhysicalDevice,
    get_device_proc_addr: vk::PFN_vkGetDeviceProcAddr,
}

#[repr(C)]
struct CreateBackendVk {
    header: Header,
    device: DeviceContext,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Dimensions {
    width: u32,
    height: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Coords {
    x: f32,
    y: f32,
}

type Message = unsafe extern "C" fn(kind: u32, text: *const u16);

#[repr(C)]
struct CreateUpscale {
    header: Header,
    flags: u32,
    max_render_size: Dimensions,
    max_upscale_size: Dimensions,
    message: Option<Message>,
}

#[repr(C)]
struct CreateUpscaleVersion {
    header: Header,
    version: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct ResourceDescription {
    kind: u32,
    format: u32,
    width: u32,
    height: u32,
    depth: u32,
    mip_count: u32,
    flags: u32,
    usage: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Resource {
    resource: *mut c_void,
    description: ResourceDescription,
    state: u32,
}

impl Resource {
    /// None: an input not given.
    fn none() -> Resource {
        let description = ResourceDescription { kind: 0, format: 0, width: 0, height: 0, depth: 0, mip_count: 0, flags: 0, usage: 0 };
        Resource { resource: std::ptr::null_mut(), description, state: 0 }
    }
}

#[repr(C)]
struct DispatchUpscale {
    header: Header,
    command_list: *mut c_void,
    color: Resource,
    depth: Resource,
    motion_vectors: Resource,
    exposure: Resource,
    reactive: Resource,
    transparency_and_composition: Resource,
    output: Resource,
    jitter_offset: Coords,
    motion_vector_scale: Coords,
    render_size: Dimensions,
    upscale_size: Dimensions,
    enable_sharpening: bool,
    sharpness: f32,
    frame_time_delta: f32,
    pre_exposure: f32,
    reset: bool,
    camera_near: f32,
    camera_far: f32,
    camera_fov_angle_vertical: f32,
    view_space_to_meters_factor: f32,
    flags: u32,
}

#[repr(C)]
struct QueryProviderVersion {
    header: Header,
    version_id: u64,
    version_name: *const std::ffi::c_char,
}

/// Which versions of an effect FidelityFX has for this card: their number in, and out, and
/// their ids and names, the newest first.
#[repr(C)]
struct QueryVersions {
    header: Header,
    create_kind: u64,
    /// (Direct3D's; none with Vulkan.)
    device: *mut c_void,
    count: *mut u64,
    ids: *mut u64,
    names: *mut *const std::ffi::c_char,
}

/// Which of them a context is made with.
#[repr(C)]
struct OverrideVersion {
    header: Header,
    version_id: u64,
}

/// A setting of the upscaler's (`FfxApiConfigureUpscaleKey`) and where its value is.
#[repr(C)]
struct ConfigureUpscale {
    header: Header,
    key: u64,
    word: u64,
    value: *const c_void,
}

type Configure = unsafe extern "C" fn(context: *mut *mut c_void, desc: *const Header) -> u32;
type CreateContext = unsafe extern "C" fn(context: *mut *mut c_void, desc: *mut Header, mem: *const c_void) -> u32;
type DestroyContext = unsafe extern "C" fn(context: *mut *mut c_void, mem: *const c_void) -> u32;
type Query = unsafe extern "C" fn(context: *mut *mut c_void, desc: *mut Header) -> u32;
type Dispatch = unsafe extern "C" fn(context: *mut *mut c_void, desc: *const Header) -> u32;

/// FidelityFX's format for a Vulkan one, among those the game hands it.
fn surface_format(format: vk::Format) -> Option<u32> {
    Some(match format {
        vk::Format::R16G16B16A16_SFLOAT => 4,
        vk::Format::R8G8B8A8_UNORM => 10,
        vk::Format::R16G16_SFLOAT => 18,
        vk::Format::R8_UNORM => 25,
        vk::Format::R32_SFLOAT | vk::Format::D32_SFLOAT => 28,
        _ => return None,
    })
}

/// An image FidelityFX is given: its handle, format and size, how it may be used and the
/// layout it is in (as FidelityFX's resource state).
#[derive(Clone, Copy)]
pub(crate) struct Image {
    pub image: vk::Image,
    pub format: vk::Format,
    pub extent: vk::Extent2D,
}

impl Image {
    fn resource(self, usage: u32, state: u32) -> Result<Resource, String> {
        let format = surface_format(self.format).ok_or_else(|| format!("FSR takes no {:?} image", self.format))?;
        let depth = if self.format == vk::Format::D32_SFLOAT { USAGE_DEPTHTARGET } else { 0 };
        let description = ResourceDescription {
            kind: TYPE_TEXTURE2D,
            format,
            width: self.extent.width,
            height: self.extent.height,
            depth: 1,
            mip_count: 1,
            flags: 0,
            usage: usage | depth,
        };
        Ok(Resource { resource: self.image.as_raw() as *mut c_void, description, state })
    }
}

unsafe extern "C" fn message(kind: u32, text: *const u16) {
    let kind = if kind == 0 { "error" } else { "warning" };
    eprintln!("[render] FSR {kind}: {}", super::wide_text(text));
}

/// The FidelityFX loader, loaded.
pub(crate) struct Ffx {
    create: CreateContext,
    destroy: DestroyContext,
    configure: Configure,
    query: Query,
    dispatch: Dispatch,
    _library: Library,
}

impl Ffx {
    pub(crate) fn load(path: &std::path::Path) -> Result<Ffx, String> {
        let library = Library::open(path)?;
        unsafe {
            Ok(Ffx {
                create: library.function(c"ffxCreateContext")?,
                destroy: library.function(c"ffxDestroyContext")?,
                configure: library.function(c"ffxConfigure")?,
                query: library.function(c"ffxQuery")?,
                dispatch: library.function(c"ffxDispatch")?,
                _library: library,
            })
        }
    }

    /// An upscaler for pictures up to `max_render` drawn, shown at up to `max_upscale`; with
    /// `debug`, FidelityFX checks what it is given and says what it finds.
    pub(crate) fn upscaler(
        &self,
        instance: &ash::Instance,
        device: vk::Device,
        physical: vk::PhysicalDevice,
        max_render: vk::Extent2D,
        max_upscale: vk::Extent2D,
        debug: bool,
    ) -> Result<Context, String> {
        let mut backend = CreateBackendVk {
            header: Header::of(CREATE_BACKEND_VK),
            device: DeviceContext { device, physical, get_device_proc_addr: instance.fp_v1_0().get_device_proc_addr },
        };
        let mut version = CreateUpscaleVersion { header: Header::of(CREATE_UPSCALE_VERSION), version: UPSCALER_VERSION };
        version.header.next = &mut backend.header;
        // FSR 3.1 by name, where FidelityFX has several: left to itself it takes the newest the
        // card can run, which on recent Radeons is FSR 4, a network that takes a multiple of the time.
        let versions = self.versions(&mut backend);
        let wanted = std::env::var("SB4_FSR").unwrap_or_else(|_| "3.".into());
        let mut chosen = OverrideVersion { header: Header::of(OVERRIDE_VERSION), version_id: 0 };
        if let Some((id, _)) = versions.iter().find(|(_, name)| name.starts_with(&wanted)) {
            chosen.version_id = *id;
            chosen.header.next = version.header.next;
            version.header.next = &mut chosen.header;
        }
        let mut create = CreateUpscale {
            header: Header::of(CREATE_UPSCALE),
            flags: ENABLE_NON_LINEAR_COLORSPACE | if debug { ENABLE_DEBUG_CHECKING } else { 0 },
            max_render_size: Dimensions { width: max_render.width, height: max_render.height },
            max_upscale_size: Dimensions { width: max_upscale.width, height: max_upscale.height },
            message: Some(message),
        };
        create.header.next = &mut version.header;
        let mut context: *mut c_void = std::ptr::null_mut();
        let code = unsafe { (self.create)(&mut context, &mut create.header, std::ptr::null()) };
        if code != RETURN_OK || context.is_null() {
            return Err(format!("FSR could not be started (FidelityFX code {code})"));
        }
        let mut context = Context { context: context as usize };
        // Which of its upscalers FidelityFX picked for this card.
        let mut provider = QueryProviderVersion { header: Header::of(QUERY_PROVIDER_VERSION), version_id: 0, version_name: std::ptr::null() };
        let code = unsafe { (self.query)(context.raw(), &mut provider.header) };
        if code == RETURN_OK && !provider.version_name.is_null() {
            let name = unsafe { std::ffi::CStr::from_ptr(provider.version_name) }.to_string_lossy();
            eprintln!("[render] FSR: FidelityFX upscaler {name}, {}x{} drawn, {}x{} shown", max_render.width, max_render.height, max_upscale.width, max_upscale.height);
        }
        // Development aid: `SB4_FSR_SET=<key>=<value>,...` sets its settings by number.
        for (key, value) in std::env::var("SB4_FSR_SET").iter().flat_map(|all| all.split(',')).filter_map(|one| one.split_once('=')) {
            if let (Ok(key), Ok(value)) = (key.trim().parse(), value.trim().parse()) {
                self.configure(&mut context, key, value);
            }
        }
        Ok(context)
    }

    /// Sets one of the upscaler's settings (a newer or older one than has it says no, and goes on
    /// as it is).
    fn configure(&self, context: &mut Context, key: u64, value: f32) {
        let desc = ConfigureUpscale { header: Header::of(CONFIGURE_UPSCALE), key, word: 0, value: (&value as *const f32).cast() };
        let code = unsafe { (self.configure)(context.raw(), &desc.header) };
        if code != RETURN_OK {
            eprintln!("[render] FSR: setting {key} to {value} was refused (FidelityFX code {code})");
        }
    }

    /// The upscalers FidelityFX has for the card `backend` names: their ids and names.
    fn versions(&self, backend: &mut CreateBackendVk) -> Vec<(u64, String)> {
        let mut count = 0u64;
        let mut query = QueryVersions {
            header: Header::of(QUERY_VERSIONS),
            create_kind: CREATE_UPSCALE,
            device: std::ptr::null_mut(),
            count: &mut count,
            ids: std::ptr::null_mut(),
            names: std::ptr::null_mut(),
        };
        query.header.next = &mut backend.header;
        if unsafe { (self.query)(std::ptr::null_mut(), &mut query.header) } != RETURN_OK || count == 0 {
            return Vec::new();
        }
        let (mut ids, mut names) = (vec![0u64; count as usize], vec![std::ptr::null(); count as usize]);
        (query.ids, query.names) = (ids.as_mut_ptr(), names.as_mut_ptr());
        if unsafe { (self.query)(std::ptr::null_mut(), &mut query.header) } != RETURN_OK {
            return Vec::new();
        }
        let name = |n: *const std::ffi::c_char| if n.is_null() { String::new() } else { unsafe { std::ffi::CStr::from_ptr(n) }.to_string_lossy().into_owned() };
        let versions: Vec<(u64, String)> = ids.into_iter().zip(names.into_iter().map(name)).take(count as usize).collect();
        eprintln!("[render] FSR: FidelityFX has {}", versions.iter().map(|(_, n)| n.as_str()).collect::<Vec<_>>().join(", "));
        versions
    }

    /// Records the upscaling of one picture into `cmd`. The inputs are in
    /// `SHADER_READ_ONLY_OPTIMAL`, the output in `GENERAL`, and left so.
    pub(crate) fn dispatch(&self, context: &Context, cmd: vk::CommandBuffer, frame: &Frame) -> Result<(), String> {
        let read = |image: Image| image.resource(USAGE_READ_ONLY, STATE_PIXEL_COMPUTE_READ);
        let camera = frame.camera;
        let desc = DispatchUpscale {
            header: Header::of(DISPATCH_UPSCALE),
            command_list: cmd.as_raw() as *mut c_void,
            color: read(frame.color)?,
            depth: read(frame.depth)?,
            motion_vectors: read(frame.motion)?,
            exposure: match frame.exposure {
                Some(exposure) => read(exposure)?,
                None => Resource::none(),
            },
            reactive: read(frame.reactive)?,
            transparency_and_composition: Resource::none(),
            output: frame.output.resource(USAGE_UAV, STATE_UNORDERED_ACCESS)?,
            // Both as the game has them: the shift of every draw, and motion, in pixels.
            jitter_offset: Coords { x: frame.jitter[0], y: frame.jitter[1] },
            motion_vector_scale: Coords { x: 1.0, y: 1.0 },
            render_size: Dimensions { width: frame.render.width, height: frame.render.height },
            upscale_size: Dimensions { width: frame.output.extent.width, height: frame.output.extent.height },
            enable_sharpening: false,
            sharpness: 0.0,
            frame_time_delta: frame.frame_time.max(1.0),
            pre_exposure: 1.0,
            reset: frame.reset,
            camera_near: camera.near,
            camera_far: camera.far,
            camera_fov_angle_vertical: camera.fov_y,
            // The game's units are about a centimetre.
            view_space_to_meters_factor: 0.01,
            flags: FLAG_NON_LINEAR_COLOR_SRGB,
        };
        let mut handle = context.context as *mut c_void;
        let code = unsafe { (self.dispatch)(&mut handle, &desc.header) };
        if code != RETURN_OK {
            return Err(format!("FSR could not upscale (FidelityFX code {code})"));
        }
        Ok(())
    }

    /// Lets go of `context`, with the GPU done with it.
    pub(crate) fn destroy(&self, mut context: Context) {
        unsafe { (self.destroy)(context.raw(), std::ptr::null()) };
    }
}

/// An FSR upscaler of one size.
pub(crate) struct Context {
    context: usize,
}

impl Context {
    fn raw(&mut self) -> *mut *mut c_void {
        &mut self.context as *mut usize as *mut *mut c_void
    }
}

/// One picture's inputs and output, and its facts.
pub(crate) struct Frame {
    /// The size of the picture drawn, from the inputs' top left corner (they may be larger).
    pub render: vk::Extent2D,
    pub color: Image,
    /// A 1x1 exposure, if given.
    pub exposure: Option<Image>,
    pub depth: Image,
    pub motion: Image,
    pub reactive: Image,
    pub output: Image,
    pub jitter: [f32; 2],
    pub frame_time: f32,
    pub reset: bool,
    pub camera: crate::upscale::Camera,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The structures FidelityFX reads are laid out as its headers lay them out (x64).
    #[test]
    fn the_structures_are_laid_out_as_the_headers_say() {
        assert_eq!(size_of::<Header>(), 16);
        assert_eq!(size_of::<Resource>(), 48);
        assert_eq!(std::mem::offset_of!(DispatchUpscale, color), 24);
        assert_eq!(std::mem::offset_of!(DispatchUpscale, output), 24 + 6 * 48);
        assert_eq!(std::mem::offset_of!(DispatchUpscale, jitter_offset), 360);
        assert_eq!(std::mem::offset_of!(DispatchUpscale, enable_sharpening), 392);
        assert_eq!(std::mem::offset_of!(DispatchUpscale, sharpness), 396);
        assert_eq!(std::mem::offset_of!(DispatchUpscale, reset), 408);
        assert_eq!(std::mem::offset_of!(DispatchUpscale, camera_near), 412);
        assert_eq!(std::mem::offset_of!(DispatchUpscale, flags), 428);
        assert_eq!(size_of::<DispatchUpscale>(), 432);
        assert_eq!(size_of::<CreateUpscale>(), 16 + 4 + 8 + 8 + 4 + 8);
        assert_eq!(std::mem::offset_of!(CreateUpscale, message), 40);
        assert_eq!(size_of::<CreateBackendVk>(), 16 + 24);
        // `FFX_API_MAKE_BACKEND_SUB_ID(FFX_API_BACKEND_ID_VK, 0x03)` and the effect's sub-ids.
        assert_eq!(CREATE_BACKEND_VK, (0x0100_0000 & 0xff00_0000) | (0x03 & !0xff00_0000));
        assert_eq!(DISPATCH_UPSCALE, (0x0001_0000 & 0x00ff_0000) | (0x01 & !0x00ff_0000));
    }
}
