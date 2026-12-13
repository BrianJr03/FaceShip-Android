//! Vulkan setup: instance, device, swapchain, memory, images and buffers.

use ash::vk;
use std::ffi::CStr;

pub type Result<T> = std::result::Result<T, String>;

fn vk_err(what: &str) -> impl Fn(vk::Result) -> String + '_ {
    move |e| format!("{what}: {e}")
}

/// Device-local memory, sub-allocated from large blocks so thousands of textures do not need
/// thousands of driver allocations.
pub struct Allocator {
    blocks: Vec<Block>,
}

struct Block {
    memory: vk::DeviceMemory,
    type_index: u32,
    /// Free ranges as (offset, size), sorted by offset.
    free: Vec<(u64, u64)>,
}

#[derive(Clone, Copy, Debug)]
pub struct Allocation {
    pub memory: vk::DeviceMemory,
    pub offset: u64,
    block: usize,
    size: u64,
}

const BLOCK_SIZE: u64 = 128 << 20;

impl Allocator {
    pub fn new() -> Self {
        Allocator { blocks: Vec::new() }
    }

    pub fn alloc(&mut self, gpu: &Gpu, req: vk::MemoryRequirements) -> Result<Allocation> {
        let type_index = gpu
            .memory_type(req.memory_type_bits, vk::MemoryPropertyFlags::DEVICE_LOCAL)
            .ok_or("no device-local memory type for an image")?;
        let align = req.alignment.max(1);
        for (b, block) in self.blocks.iter_mut().enumerate() {
            if block.type_index != type_index {
                continue;
            }
            for i in 0..block.free.len() {
                let (off, size) = block.free[i];
                let start = off.div_ceil(align) * align;
                if start + req.size <= off + size {
                    // Carve [start, start + req.size) out of this range.
                    let mut replacement = Vec::with_capacity(2);
                    if start > off {
                        replacement.push((off, start - off));
                    }
                    if start + req.size < off + size {
                        replacement.push((start + req.size, off + size - start - req.size));
                    }
                    block.free.splice(i..=i, replacement);
                    return Ok(Allocation { memory: block.memory, offset: start, block: b, size: req.size });
                }
            }
        }
        let size = BLOCK_SIZE.max(req.size);
        let info = vk::MemoryAllocateInfo::default().allocation_size(size).memory_type_index(type_index);
        let memory = unsafe { gpu.device.allocate_memory(&info, None) }.map_err(vk_err("allocate image memory"))?;
        let mut free = Vec::new();
        if req.size < size {
            free.push((req.size, size - req.size));
        }
        self.blocks.push(Block { memory, type_index, free });
        Ok(Allocation { memory, offset: 0, block: self.blocks.len() - 1, size: req.size })
    }

    pub fn free(&mut self, a: Allocation) {
        let free = &mut self.blocks[a.block].free;
        let at = free.partition_point(|&(off, _)| off < a.offset);
        free.insert(at, (a.offset, a.size));
        // Merge with the following and preceding ranges.
        if at + 1 < free.len() && free[at].0 + free[at].1 == free[at + 1].0 {
            free[at].1 += free[at + 1].1;
            free.remove(at + 1);
        }
        if at > 0 && free[at - 1].0 + free[at - 1].1 == free[at].0 {
            free[at - 1].1 += free[at].1;
            free.remove(at);
        }
    }

    pub fn destroy(&mut self, device: &ash::Device) {
        for b in self.blocks.drain(..) {
            unsafe { device.free_memory(b.memory, None) };
        }
    }
}

pub struct Image {
    pub image: vk::Image,
    pub view: vk::ImageView,
    pub memory: Allocation,
    pub extent: vk::Extent2D,
}

/// A host-visible, persistently mapped buffer.
pub struct HostBuffer {
    pub buffer: vk::Buffer,
    memory: vk::DeviceMemory,
    pub size: u64,
    ptr: *mut u8,
}

impl HostBuffer {
    pub fn null() -> Self {
        HostBuffer { buffer: vk::Buffer::null(), memory: vk::DeviceMemory::null(), size: 0, ptr: std::ptr::null_mut() }
    }

    /// Copies `data` to the start of the buffer, which must be large enough.
    pub fn write(&mut self, offset: usize, data: &[u8]) {
        assert!(offset + data.len() <= self.size as usize);
        unsafe { std::ptr::copy_nonoverlapping(data.as_ptr(), self.ptr.add(offset), data.len()) };
    }

    pub fn read(&self, len: usize) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.ptr, len.min(self.size as usize)) }
    }
}

/// A device-local buffer of `units` equal-sized elements that pieces of geometry are placed in.
pub struct Arena {
    pub buffer: vk::Buffer,
    memory: vk::DeviceMemory,
    /// Free ranges as (first unit, units), sorted.
    free: Vec<(u64, u64)>,
}

impl Arena {
    /// The first unit of `units` free ones, if there are that many together.
    pub fn alloc(&mut self, units: u64) -> Option<u64> {
        let i = self.free.iter().position(|&(_, n)| n >= units)?;
        let (start, n) = self.free[i];
        if n == units {
            self.free.remove(i);
        } else {
            self.free[i] = (start + units, n - units);
        }
        Some(start)
    }

    pub fn free(&mut self, start: u64, units: u64) {
        let at = self.free.partition_point(|&(s, _)| s < start);
        self.free.insert(at, (start, units));
        if at + 1 < self.free.len() && self.free[at].0 + self.free[at].1 == self.free[at + 1].0 {
            self.free[at].1 += self.free[at + 1].1;
            self.free.remove(at + 1);
        }
        if at > 0 && self.free[at - 1].0 + self.free[at - 1].1 == self.free[at].0 {
            self.free[at - 1].1 += self.free[at].1;
            self.free.remove(at);
        }
    }
}

pub struct Swapchain {
    pub handle: vk::SwapchainKHR,
    pub images: Vec<vk::Image>,
    /// A view of each image, for drawing on it (the performance overlay).
    pub views: Vec<vk::ImageView>,
    pub format: vk::Format,
    /// The images can be read back (for dumping what is on screen).
    pub readable: bool,
    pub extent: vk::Extent2D,
    pub mode: vk::PresentModeKHR,
    /// Signalled when rendering to image i is done; waited on by presentation.
    pub rendered: Vec<vk::Semaphore>,
    /// How many images have been presented, each given its number as its present id.
    pub presented: u64,
}

pub struct Gpu {
    _entry: ash::Entry,
    pub instance: ash::Instance,
    pub surface_fn: ash::khr::surface::Instance,
    pub surface: vk::SurfaceKHR,
    pub physical: vk::PhysicalDevice,
    pub device: ash::Device,
    pub queue: vk::Queue,
    pub queue_family: u32,
    pub swapchain_fn: ash::khr::swapchain::Device,
    pub push_fn: ash::khr::push_descriptor::Device,
    /// Waiting until a presented image is on screen, if the GPU offers it.
    pub present_wait: Option<ash::khr::present_wait::Device>,
    pub memory: vk::PhysicalDeviceMemoryProperties,
    pub limits: vk::PhysicalDeviceLimits,
    /// Bits of a timestamp the graphics queue writes (0: it cannot).
    pub timestamp_bits: u32,
    /// The device reports memory use and budget (VK_EXT_memory_budget).
    pub memory_budget: bool,
    pub wide_lines: bool,
    pub device_name: String,
    /// What a pipeline cache saved by this device starts with: its vendor, device and cache identifiers.
    pub cache_id: [u8; 24],
}

impl Gpu {
    /// Creates a Vulkan 1.3 device able to draw to `window`. Vulkan is the only API: if it is
    /// missing or too old this fails with a message saying so.
    pub fn new(hwnd: isize, hinstance: isize, validation: bool) -> Result<Gpu> {
        let entry = unsafe { ash::Entry::load() }.map_err(|e| format!("the Vulkan loader (vulkan-1.dll) is not available: {e}"))?;
        let version = unsafe { entry.try_enumerate_instance_version() }.ok().flatten().unwrap_or(vk::API_VERSION_1_0);
        if version < vk::API_VERSION_1_3 {
            return Err(format!(
                "Vulkan 1.3 is required; this system's Vulkan loader reports {}.{}",
                vk::api_version_major(version),
                vk::api_version_minor(version)
            ));
        }

        let app = vk::ApplicationInfo::default()
            .application_name(c"sb4-recomp")
            .engine_name(c"sb4-render")
            .api_version(vk::API_VERSION_1_3);
        let extensions = [ash::khr::surface::NAME.as_ptr(), ash::khr::win32_surface::NAME.as_ptr()];
        let validation_layer = c"VK_LAYER_KHRONOS_validation";
        let layers: Vec<*const i8> = if validation { vec![validation_layer.as_ptr()] } else { vec![] };
        let info = vk::InstanceCreateInfo::default().application_info(&app).enabled_extension_names(&extensions).enabled_layer_names(&layers);
        let instance = unsafe { entry.create_instance(&info, None) }.map_err(vk_err("create Vulkan instance"))?;

        let surface_fn = ash::khr::surface::Instance::new(&entry, &instance);
        let win32 = ash::khr::win32_surface::Instance::new(&entry, &instance);
        let surface_info = vk::Win32SurfaceCreateInfoKHR::default().hwnd(hwnd).hinstance(hinstance);
        let surface = unsafe { win32.create_win32_surface(&surface_info, None) }.map_err(vk_err("create window surface"))?;

        // Pick a Vulkan 1.3 device that can present to the window, preferring a discrete GPU.
        let devices = unsafe { instance.enumerate_physical_devices() }.map_err(vk_err("list GPUs"))?;
        let mut best: Option<(vk::PhysicalDevice, u32, i32)> = None;
        for &pd in &devices {
            let props = unsafe { instance.get_physical_device_properties(pd) };
            if props.api_version < vk::API_VERSION_1_3 {
                continue;
            }
            let families = unsafe { instance.get_physical_device_queue_family_properties(pd) };
            for (i, f) in families.iter().enumerate() {
                let present = unsafe { surface_fn.get_physical_device_surface_support(pd, i as u32, surface) }.unwrap_or(false);
                if f.queue_flags.contains(vk::QueueFlags::GRAPHICS) && present {
                    let score = match props.device_type {
                        vk::PhysicalDeviceType::DISCRETE_GPU => 3,
                        vk::PhysicalDeviceType::INTEGRATED_GPU => 2,
                        _ => 1,
                    };
                    if best.is_none_or(|b| score > b.2) {
                        best = Some((pd, i as u32, score));
                    }
                    break;
                }
            }
        }
        let (physical, queue_family, _) = best.ok_or("no GPU with Vulkan 1.3 can draw to this window")?;
        let props = unsafe { instance.get_physical_device_properties(physical) };
        let device_name = unsafe { CStr::from_ptr(props.device_name.as_ptr()) }.to_string_lossy().into_owned();
        let mut cache_id = [0u8; 24];
        cache_id[..4].copy_from_slice(&props.vendor_id.to_le_bytes());
        cache_id[4..8].copy_from_slice(&props.device_id.to_le_bytes());
        cache_id[8..].copy_from_slice(&props.pipeline_cache_uuid);

        let supported = unsafe { instance.get_physical_device_features(physical) };
        let missing: Vec<&str> = [
            ("logic operations", supported.logic_op),
            ("dual-source blending", supported.dual_src_blend),
            ("anisotropic filtering", supported.sampler_anisotropy),
        ]
        .iter()
        .filter(|(_, s)| *s == vk::FALSE)
        .map(|(n, _)| *n)
        .collect();
        if !missing.is_empty() {
            return Err(format!("{device_name} lacks required Vulkan features: {}", missing.join(", ")));
        }
        let exts = unsafe { instance.enumerate_device_extension_properties(physical) }.map_err(vk_err("list device extensions"))?;
        let has = |name: &CStr| exts.iter().any(|e| unsafe { CStr::from_ptr(e.extension_name.as_ptr()) } == name);
        for name in [ash::khr::swapchain::NAME, ash::khr::push_descriptor::NAME] {
            if !has(name) {
                return Err(format!("{device_name} lacks the Vulkan extension {}", name.to_string_lossy()));
            }
        }

        // Present ids and waiting for them, to tie the frame rate to the screen with vsync on
        // where FIFO presentation alone does not (some drivers' windowed presentation).
        let mut id_features = vk::PhysicalDevicePresentIdFeaturesKHR::default();
        let mut wait_features = vk::PhysicalDevicePresentWaitFeaturesKHR::default();
        if has(ash::khr::present_id::NAME) && has(ash::khr::present_wait::NAME) {
            let mut query = vk::PhysicalDeviceFeatures2::default().push_next(&mut id_features).push_next(&mut wait_features);
            unsafe { instance.get_physical_device_features2(physical, &mut query) };
        }
        let present_wait = id_features.present_id == vk::TRUE && wait_features.present_wait == vk::TRUE;

        let wide_lines = supported.wide_lines == vk::TRUE;
        let features = vk::PhysicalDeviceFeatures::default()
            .logic_op(true)
            .dual_src_blend(true)
            .sampler_anisotropy(true)
            .wide_lines(wide_lines)
            .large_points(supported.large_points == vk::TRUE);
        let mut features13 = vk::PhysicalDeviceVulkan13Features::default().dynamic_rendering(true).synchronization2(true);
        let priorities = [1.0f32];
        let queues = [vk::DeviceQueueCreateInfo::default().queue_family_index(queue_family).queue_priorities(&priorities)];
        let mut device_exts = vec![ash::khr::swapchain::NAME.as_ptr(), ash::khr::push_descriptor::NAME.as_ptr()];
        let memory_budget = has(ash::ext::memory_budget::NAME);
        if memory_budget {
            device_exts.push(ash::ext::memory_budget::NAME.as_ptr());
        }
        let mut id_on = vk::PhysicalDevicePresentIdFeaturesKHR::default().present_id(true);
        let mut wait_on = vk::PhysicalDevicePresentWaitFeaturesKHR::default().present_wait(true);
        let mut info = vk::DeviceCreateInfo::default()
            .queue_create_infos(&queues)
            .enabled_features(&features)
            .push_next(&mut features13);
        if present_wait {
            device_exts.extend([ash::khr::present_id::NAME.as_ptr(), ash::khr::present_wait::NAME.as_ptr()]);
            info = info.push_next(&mut id_on).push_next(&mut wait_on);
        }
        let info = info.enabled_extension_names(&device_exts);
        let device = unsafe { instance.create_device(physical, &info, None) }.map_err(vk_err("create Vulkan device"))?;
        let queue = unsafe { device.get_device_queue(queue_family, 0) };
        let swapchain_fn = ash::khr::swapchain::Device::new(&instance, &device);
        let push_fn = ash::khr::push_descriptor::Device::new(&instance, &device);
        let present_wait = present_wait.then(|| ash::khr::present_wait::Device::new(&instance, &device));
        let memory = unsafe { instance.get_physical_device_memory_properties(physical) };
        let timestamp_bits = unsafe { instance.get_physical_device_queue_family_properties(physical) }[queue_family as usize].timestamp_valid_bits;

        Ok(Gpu {
            _entry: entry,
            instance,
            surface_fn,
            surface,
            physical,
            device,
            queue,
            queue_family,
            swapchain_fn,
            push_fn,
            present_wait,
            memory,
            limits: props.limits,
            timestamp_bits,
            memory_budget,
            wide_lines,
            device_name,
            cache_id,
        })
    }

    pub fn memory_type(&self, bits: u32, flags: vk::MemoryPropertyFlags) -> Option<u32> {
        (0..self.memory.memory_type_count)
            .find(|&i| bits & (1 << i) != 0 && self.memory.memory_types[i as usize].property_flags.contains(flags))
    }

    pub fn create_swapchain(&self, width: u32, height: u32, vsync: bool, old: vk::SwapchainKHR) -> Result<Swapchain> {
        let caps = unsafe { self.surface_fn.get_physical_device_surface_capabilities(self.physical, self.surface) }
            .map_err(vk_err("read surface capabilities"))?;
        let formats = unsafe { self.surface_fn.get_physical_device_surface_formats(self.physical, self.surface) }
            .map_err(vk_err("read surface formats"))?;
        let modes = unsafe { self.surface_fn.get_physical_device_surface_present_modes(self.physical, self.surface) }
            .map_err(vk_err("read present modes"))?;
        let format = formats
            .iter()
            .find(|f| matches!(f.format, vk::Format::B8G8R8A8_UNORM | vk::Format::R8G8B8A8_UNORM))
            .copied()
            .unwrap_or(formats[0]);
        let mode = if vsync {
            vk::PresentModeKHR::FIFO
        } else if modes.contains(&vk::PresentModeKHR::MAILBOX) {
            vk::PresentModeKHR::MAILBOX
        } else if modes.contains(&vk::PresentModeKHR::IMMEDIATE) {
            vk::PresentModeKHR::IMMEDIATE
        } else {
            vk::PresentModeKHR::FIFO
        };
        let extent = if caps.current_extent.width != u32::MAX {
            caps.current_extent
        } else {
            vk::Extent2D {
                width: width.clamp(caps.min_image_extent.width, caps.max_image_extent.width),
                height: height.clamp(caps.min_image_extent.height, caps.max_image_extent.height),
            }
        };
        let readable = caps.supported_usage_flags.contains(vk::ImageUsageFlags::TRANSFER_SRC);
        let read = if readable { vk::ImageUsageFlags::TRANSFER_SRC } else { vk::ImageUsageFlags::empty() };
        let mut count = caps.min_image_count + 1;
        if caps.max_image_count != 0 {
            count = count.min(caps.max_image_count);
        }
        let info = vk::SwapchainCreateInfoKHR::default()
            .surface(self.surface)
            .min_image_count(count)
            .image_format(format.format)
            .image_color_space(format.color_space)
            .image_extent(extent)
            .image_array_layers(1)
            .image_usage(vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::COLOR_ATTACHMENT | read)
            .image_sharing_mode(vk::SharingMode::EXCLUSIVE)
            .pre_transform(caps.current_transform)
            .composite_alpha(vk::CompositeAlphaFlagsKHR::OPAQUE)
            .present_mode(mode)
            .clipped(true)
            .old_swapchain(old);
        let handle = unsafe { self.swapchain_fn.create_swapchain(&info, None) }.map_err(vk_err("create swapchain"))?;
        let images = unsafe { self.swapchain_fn.get_swapchain_images(handle) }.map_err(vk_err("get swapchain images"))?;
        let rendered = images
            .iter()
            .map(|_| unsafe { self.device.create_semaphore(&vk::SemaphoreCreateInfo::default(), None) })
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(vk_err("create semaphore"))?;
        let views = images
            .iter()
            .map(|&image| {
                let info = vk::ImageViewCreateInfo::default()
                    .image(image)
                    .view_type(vk::ImageViewType::TYPE_2D)
                    .format(format.format)
                    .subresource_range(vk::ImageSubresourceRange::default().aspect_mask(vk::ImageAspectFlags::COLOR).level_count(1).layer_count(1));
                unsafe { self.device.create_image_view(&info, None) }
            })
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(vk_err("create swapchain image view"))?;
        Ok(Swapchain { handle, images, views, format: format.format, readable, extent, mode, rendered, presented: 0 })
    }

    pub fn destroy_swapchain(&self, s: &Swapchain) {
        unsafe {
            for &sem in &s.rendered {
                self.device.destroy_semaphore(sem, None);
            }
            for &view in &s.views {
                self.device.destroy_image_view(view, None);
            }
            self.swapchain_fn.destroy_swapchain(s.handle, None);
        }
    }

    pub fn create_image(
        &self,
        alloc: &mut Allocator,
        format: vk::Format,
        extent: vk::Extent2D,
        levels: u32,
        usage: vk::ImageUsageFlags,
        aspect: vk::ImageAspectFlags,
    ) -> Result<Image> {
        self.create_multisampled_image(alloc, format, extent, levels, vk::SampleCountFlags::TYPE_1, usage, aspect)
    }

    /// As [`Gpu::create_image`], with `samples` samples a pixel.
    #[allow(clippy::too_many_arguments)]
    pub fn create_multisampled_image(
        &self,
        alloc: &mut Allocator,
        format: vk::Format,
        extent: vk::Extent2D,
        levels: u32,
        samples: vk::SampleCountFlags,
        usage: vk::ImageUsageFlags,
        aspect: vk::ImageAspectFlags,
    ) -> Result<Image> {
        let info = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(format)
            .extent(vk::Extent3D { width: extent.width, height: extent.height, depth: 1 })
            .mip_levels(levels)
            .array_layers(1)
            .samples(samples)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(usage)
            .sharing_mode(vk::SharingMode::EXCLUSIVE)
            .initial_layout(vk::ImageLayout::UNDEFINED);
        let image = unsafe { self.device.create_image(&info, None) }.map_err(vk_err("create image"))?;
        let req = unsafe { self.device.get_image_memory_requirements(image) };
        let memory = alloc.alloc(self, req)?;
        unsafe { self.device.bind_image_memory(image, memory.memory, memory.offset) }.map_err(vk_err("bind image memory"))?;
        let view_info = vk::ImageViewCreateInfo::default()
            .image(image)
            .view_type(vk::ImageViewType::TYPE_2D)
            .format(format)
            .subresource_range(vk::ImageSubresourceRange::default().aspect_mask(aspect).level_count(levels).layer_count(1));
        let view = unsafe { self.device.create_image_view(&view_info, None) }.map_err(vk_err("create image view"))?;
        Ok(Image { image, view, memory, extent })
    }

    pub fn destroy_image(&self, alloc: &mut Allocator, image: &Image) {
        unsafe {
            self.device.destroy_image_view(image.view, None);
            self.device.destroy_image(image.image, None);
        }
        alloc.free(image.memory);
    }

    pub fn create_host_buffer(&self, size: u64, usage: vk::BufferUsageFlags) -> Result<HostBuffer> {
        let info = vk::BufferCreateInfo::default().size(size).usage(usage).sharing_mode(vk::SharingMode::EXCLUSIVE);
        let buffer = unsafe { self.device.create_buffer(&info, None) }.map_err(vk_err("create buffer"))?;
        let req = unsafe { self.device.get_buffer_memory_requirements(buffer) };
        let type_index = self
            .memory_type(req.memory_type_bits, vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT)
            .ok_or("no host-visible memory type")?;
        let alloc = vk::MemoryAllocateInfo::default().allocation_size(req.size).memory_type_index(type_index);
        let memory = unsafe { self.device.allocate_memory(&alloc, None) }.map_err(vk_err("allocate buffer memory"))?;
        unsafe { self.device.bind_buffer_memory(buffer, memory, 0) }.map_err(vk_err("bind buffer memory"))?;
        let ptr = unsafe { self.device.map_memory(memory, 0, vk::WHOLE_SIZE, vk::MemoryMapFlags::empty()) }
            .map_err(vk_err("map buffer memory"))? as *mut u8;
        Ok(HostBuffer { buffer, memory, size, ptr })
    }

    /// A device-local buffer for `units` elements of `unit_size` bytes.
    pub fn create_arena(&self, units: u64, unit_size: u64, usage: vk::BufferUsageFlags) -> Result<Arena> {
        let info = vk::BufferCreateInfo::default()
            .size(units * unit_size)
            .usage(usage | vk::BufferUsageFlags::TRANSFER_DST)
            .sharing_mode(vk::SharingMode::EXCLUSIVE);
        let buffer = unsafe { self.device.create_buffer(&info, None) }.map_err(vk_err("create buffer"))?;
        let req = unsafe { self.device.get_buffer_memory_requirements(buffer) };
        let type_index = self.memory_type(req.memory_type_bits, vk::MemoryPropertyFlags::DEVICE_LOCAL).ok_or("no device-local memory type")?;
        let alloc = vk::MemoryAllocateInfo::default().allocation_size(req.size).memory_type_index(type_index);
        let memory = unsafe { self.device.allocate_memory(&alloc, None) }.map_err(vk_err("allocate geometry memory"))?;
        unsafe { self.device.bind_buffer_memory(buffer, memory, 0) }.map_err(vk_err("bind geometry memory"))?;
        Ok(Arena { buffer, memory, free: vec![(0, units)] })
    }

    pub fn destroy_arena(&self, a: &Arena) {
        unsafe {
            self.device.destroy_buffer(a.buffer, None);
            self.device.free_memory(a.memory, None);
        }
    }

    pub fn destroy_host_buffer(&self, b: &mut HostBuffer) {
        if b.buffer != vk::Buffer::null() {
            unsafe {
                self.device.destroy_buffer(b.buffer, None);
                self.device.free_memory(b.memory, None);
            }
        }
        *b = HostBuffer::null();
    }

    /// Makes sure `b` holds at least `size` bytes, replacing it (contents lost) if not. Only
    /// call while the GPU is not using it.
    /// Makes `b` hold at least `size` bytes; whether it had to be replaced (its contents gone).
    pub fn ensure_host_buffer(&self, b: &mut HostBuffer, size: u64, usage: vk::BufferUsageFlags) -> Result<bool> {
        if b.size >= size {
            return Ok(false);
        }
        self.destroy_host_buffer(b);
        *b = self.create_host_buffer(size.next_power_of_two().max(1 << 20), usage)?;
        Ok(true)
    }
}

/// An image layout transition (whole image, all levels).
pub fn barrier(
    device: &ash::Device,
    cmd: vk::CommandBuffer,
    image: vk::Image,
    aspect: vk::ImageAspectFlags,
    from: (vk::ImageLayout, vk::PipelineStageFlags2, vk::AccessFlags2),
    to: (vk::ImageLayout, vk::PipelineStageFlags2, vk::AccessFlags2),
) {
    let b = [vk::ImageMemoryBarrier2::default()
        .image(image)
        .old_layout(from.0)
        .src_stage_mask(from.1)
        .src_access_mask(from.2)
        .new_layout(to.0)
        .dst_stage_mask(to.1)
        .dst_access_mask(to.2)
        .subresource_range(
            vk::ImageSubresourceRange::default()
                .aspect_mask(aspect)
                .level_count(vk::REMAINING_MIP_LEVELS)
                .layer_count(vk::REMAINING_ARRAY_LAYERS),
        )];
    unsafe { device.cmd_pipeline_barrier2(cmd, &vk::DependencyInfo::default().image_memory_barriers(&b)) };
}

impl Drop for Gpu {
    fn drop(&mut self) {
        unsafe {
            let _ = self.device.device_wait_idle();
            self.device.destroy_device(None);
            self.surface_fn.destroy_surface(self.surface, None);
            self.instance.destroy_instance(None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arena(units: u64) -> Arena {
        Arena { buffer: vk::Buffer::null(), memory: vk::DeviceMemory::null(), free: vec![(0, units)] }
    }

    #[test]
    fn arena_places_pieces_one_after_another_and_reuses_freed_room() {
        let mut a = arena(100);
        assert_eq!(a.alloc(30), Some(0));
        assert_eq!(a.alloc(30), Some(30));
        assert_eq!(a.alloc(30), Some(60));
        assert_eq!(a.alloc(30), None);
        a.free(30, 30);
        // Room left in the middle is not enough for more than it holds.
        assert_eq!(a.alloc(40), None);
        assert_eq!(a.alloc(10), Some(30));
        a.free(0, 30);
        a.free(30, 10);
        a.free(60, 30);
        // Everything freed is one range again.
        assert_eq!(a.free, vec![(0, 100)]);
    }
}
