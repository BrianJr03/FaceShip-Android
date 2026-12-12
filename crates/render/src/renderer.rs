//! Draws [`Frame`]s: the game's embedded framebuffer becomes a Vulkan render target at a
//! multiple of its native 640×528, and each display copy is scaled onto the window.

use crate::gpu::{Allocator, Gpu, HostBuffer, Image, Result, Swapchain, barrier};
use ash::vk;
use sb4_gx::frame::{Command, Draw, Frame, Rect, TextureBinding, TextureCopy, Topology, sampler};
use sb4_gx::vertex::VERTEX_SIZE;
use std::collections::HashMap;
use std::path::PathBuf;

const FRAMES_IN_FLIGHT: usize = 2;
pub const EFB_WIDTH: u32 = 640;
pub const EFB_HEIGHT: u32 = 528;
const COLOR_FORMAT: vk::Format = vk::Format::R8G8B8A8_UNORM;
const DEPTH_FORMAT: vk::Format = vk::Format::D32_SFLOAT;

/// Compiled from `shaders/uber.wgsl` by `cargo run -p sb4-shaders`.
static SHADER: &[u8] = include_bytes!("../shaders/uber.spv");
/// Compiled from `shaders/copy.wgsl` the same way.
static COPY_SHADER: &[u8] = include_bytes!("../shaders/copy.spv");

/// Push constants of the copy shader.
#[repr(C)]
struct CopyParams {
    /// Source region in normalized framebuffer coordinates: left, top, right, bottom.
    source: [f32; 4],
    format: u32,
    flags: u32,
    _pad: [u32; 2],
}

#[derive(Clone, Debug)]
pub struct Settings {
    /// Internal resolution as a multiple of the native framebuffer.
    pub scale: u32,
    pub vsync: bool,
    /// Write shown frames as PNGs (development aid).
    pub dump: Option<Dump>,
}

/// Which shown frames to write as PNGs, and where.
#[derive(Clone, Debug)]
pub struct Dump {
    pub dir: PathBuf,
    /// Every n-th frame…
    pub every: u64,
    /// …from this frame on.
    pub from: u64,
}

struct PerFrame {
    cmd: vk::CommandBuffer,
    fence: vk::Fence,
    acquired: vk::Semaphore,
    vertices: HostBuffer,
    indices: HostBuffer,
    consts: HostBuffer,
    staging: HostBuffer,
    /// Images to destroy once this frame's commands have finished.
    garbage: Vec<Image>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct PipelineKey {
    /// Blend-mode bits that matter for the pipeline.
    blend: u32,
    has_alpha: bool,
    topology: Topology,
    /// The pixel shader writes depth (Z textures).
    depth_from_texture: bool,
}

pub struct Renderer {
    gpu: Gpu,
    alloc: Allocator,
    swapchain: Option<Swapchain>,
    window: (u32, u32),
    recreate: bool,
    settings: Settings,
    pool: vk::CommandPool,
    frames: Vec<PerFrame>,
    current: usize,
    efb_color: Image,
    efb_depth: Image,
    set_layout: vk::DescriptorSetLayout,
    layout: vk::PipelineLayout,
    shader: vk::ShaderModule,
    cache: vk::PipelineCache,
    pipelines: HashMap<PipelineKey, vk::Pipeline>,
    /// Framebuffer copies to textures: colour and depth.
    copy: CopyPass,
    samplers: HashMap<u32, vk::Sampler>,
    textures: HashMap<u64, Image>,
    white: Image,
    readback: HostBuffer,
}

/// What copying framebuffer regions into textures takes.
struct CopyPass {
    set_layout: vk::DescriptorSetLayout,
    layout: vk::PipelineLayout,
    shader: vk::ShaderModule,
    color: vk::Pipeline,
    depth: vk::Pipeline,
    sampler: vk::Sampler,
}

impl CopyPass {
    fn new(d: &ash::Device) -> Result<CopyPass> {
        let binding = |n: u32, kind: vk::DescriptorType| {
            vk::DescriptorSetLayoutBinding::default()
                .binding(n)
                .descriptor_type(kind)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT)
        };
        let bindings = [
            binding(0, vk::DescriptorType::SAMPLED_IMAGE),
            binding(1, vk::DescriptorType::SAMPLED_IMAGE),
            binding(2, vk::DescriptorType::SAMPLER),
        ];
        let set_layout = unsafe {
            d.create_descriptor_set_layout(
                &vk::DescriptorSetLayoutCreateInfo::default()
                    .flags(vk::DescriptorSetLayoutCreateFlags::PUSH_DESCRIPTOR_KHR)
                    .bindings(&bindings),
                None,
            )
        }
        .map_err(vk_err("create copy descriptor set layout"))?;
        let ranges = [vk::PushConstantRange::default()
            .stage_flags(vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT)
            .size(std::mem::size_of::<CopyParams>() as u32)];
        let set_layouts = [set_layout];
        let layout = unsafe {
            d.create_pipeline_layout(&vk::PipelineLayoutCreateInfo::default().set_layouts(&set_layouts).push_constant_ranges(&ranges), None)
        }
        .map_err(vk_err("create copy pipeline layout"))?;
        let code = ash::util::read_spv(&mut std::io::Cursor::new(COPY_SHADER)).map_err(|e| format!("read copy shader: {e}"))?;
        let shader = unsafe { d.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&code), None) }
            .map_err(vk_err("create copy shader module"))?;
        let sampler = unsafe {
            d.create_sampler(
                &vk::SamplerCreateInfo::default()
                    .mag_filter(vk::Filter::LINEAR)
                    .min_filter(vk::Filter::LINEAR)
                    .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                    .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                    .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_EDGE),
                None,
            )
        }
        .map_err(vk_err("create copy sampler"))?;
        let pipeline = |entry: &std::ffi::CStr| -> Result<vk::Pipeline> {
            let stages = [
                vk::PipelineShaderStageCreateInfo::default().stage(vk::ShaderStageFlags::VERTEX).module(shader).name(c"vs_copy"),
                vk::PipelineShaderStageCreateInfo::default().stage(vk::ShaderStageFlags::FRAGMENT).module(shader).name(entry),
            ];
            let vertex_input = vk::PipelineVertexInputStateCreateInfo::default();
            let assembly = vk::PipelineInputAssemblyStateCreateInfo::default().topology(vk::PrimitiveTopology::TRIANGLE_LIST);
            let viewport = vk::PipelineViewportStateCreateInfo::default().viewport_count(1).scissor_count(1);
            let raster = vk::PipelineRasterizationStateCreateInfo::default().polygon_mode(vk::PolygonMode::FILL).line_width(1.0);
            let multisample = vk::PipelineMultisampleStateCreateInfo::default().rasterization_samples(vk::SampleCountFlags::TYPE_1);
            let attachments = [vk::PipelineColorBlendAttachmentState::default().color_write_mask(vk::ColorComponentFlags::RGBA)];
            let blend = vk::PipelineColorBlendStateCreateInfo::default().attachments(&attachments);
            let dynamic_states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
            let dynamic = vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dynamic_states);
            let color_formats = [COLOR_FORMAT];
            let mut rendering = vk::PipelineRenderingCreateInfo::default().color_attachment_formats(&color_formats);
            let info = vk::GraphicsPipelineCreateInfo::default()
                .stages(&stages)
                .vertex_input_state(&vertex_input)
                .input_assembly_state(&assembly)
                .viewport_state(&viewport)
                .rasterization_state(&raster)
                .multisample_state(&multisample)
                .color_blend_state(&blend)
                .dynamic_state(&dynamic)
                .layout(layout)
                .push_next(&mut rendering);
            Ok(unsafe { d.create_graphics_pipelines(vk::PipelineCache::null(), &[info], None) }
                .map_err(|(_, e)| format!("create copy pipeline: {e}"))?[0])
        };
        let color = pipeline(c"fs_copy_color")?;
        let depth = pipeline(c"fs_copy_depth")?;
        Ok(CopyPass { set_layout, layout, shader, color, depth, sampler })
    }

    fn destroy(&self, d: &ash::Device) {
        unsafe {
            d.destroy_pipeline(self.color, None);
            d.destroy_pipeline(self.depth, None);
            d.destroy_sampler(self.sampler, None);
            d.destroy_shader_module(self.shader, None);
            d.destroy_pipeline_layout(self.layout, None);
            d.destroy_descriptor_set_layout(self.set_layout, None);
        }
    }
}

fn vk_err(what: &'static str) -> impl Fn(vk::Result) -> String {
    move |e| format!("{what}: {e}")
}

/// `r` scaled to the internal resolution and clipped to the framebuffer.
fn scaled_rect(r: Rect, scale: u32, extent: vk::Extent2D) -> Option<vk::Rect2D> {
    let s = scale as i32;
    let x0 = (r.x * s).clamp(0, extent.width as i32);
    let y0 = (r.y * s).clamp(0, extent.height as i32);
    let x1 = ((r.x + r.width) * s).clamp(0, extent.width as i32);
    let y1 = ((r.y + r.height) * s).clamp(0, extent.height as i32);
    (x1 > x0 && y1 > y0).then(|| vk::Rect2D {
        offset: vk::Offset2D { x: x0, y: y0 },
        extent: vk::Extent2D { width: (x1 - x0) as u32, height: (y1 - y0) as u32 },
    })
}

/// The largest 16:9 rectangle centred in a `width`×`height` surface: where the picture goes.
pub(crate) fn letterbox(width: u32, height: u32) -> (i32, i32, i32, i32) {
    let (w, h) = (width as f32, height as f32);
    let (bw, bh) = if w / h > 16.0 / 9.0 { (h * 16.0 / 9.0, h) } else { (w, w * 9.0 / 16.0) };
    let x = ((w - bw) / 2.0).round() as i32;
    let y = ((h - bh) / 2.0).round() as i32;
    (x, y, x + bw.round() as i32, y + bh.round() as i32)
}

fn blend_factor(f: u32, is_src: bool, has_alpha: bool) -> vk::BlendFactor {
    match f {
        0 => vk::BlendFactor::ZERO,
        1 => vk::BlendFactor::ONE,
        2 if is_src => vk::BlendFactor::DST_COLOR,
        2 => vk::BlendFactor::SRC_COLOR,
        3 if is_src => vk::BlendFactor::ONE_MINUS_DST_COLOR,
        3 => vk::BlendFactor::ONE_MINUS_SRC_COLOR,
        4 => vk::BlendFactor::SRC1_ALPHA,
        5 => vk::BlendFactor::ONE_MINUS_SRC1_ALPHA,
        6 if has_alpha => vk::BlendFactor::DST_ALPHA,
        6 => vk::BlendFactor::ONE,
        _ if has_alpha => vk::BlendFactor::ONE_MINUS_DST_ALPHA,
        _ => vk::BlendFactor::ZERO,
    }
}

impl Renderer {
    pub fn new(hwnd: isize, hinstance: isize, size: (u32, u32), validation: bool, settings: Settings) -> Result<Renderer> {
        let gpu = Gpu::new(hwnd, hinstance, validation)?;
        let d = gpu.device.clone();
        let mut alloc = Allocator::new();
        let swapchain = Some(gpu.create_swapchain(size.0, size.1, settings.vsync, vk::SwapchainKHR::null())?);

        let pool_info = vk::CommandPoolCreateInfo::default()
            .queue_family_index(gpu.queue_family)
            .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER);
        let pool = unsafe { d.create_command_pool(&pool_info, None) }.map_err(vk_err("create command pool"))?;
        let cmds = unsafe {
            d.allocate_command_buffers(
                &vk::CommandBufferAllocateInfo::default()
                    .command_pool(pool)
                    .level(vk::CommandBufferLevel::PRIMARY)
                    .command_buffer_count(FRAMES_IN_FLIGHT as u32 + 1),
            )
        }
        .map_err(vk_err("allocate command buffers"))?;
        let mut frames = Vec::new();
        for &cmd in &cmds[..FRAMES_IN_FLIGHT] {
            let fence = unsafe { d.create_fence(&vk::FenceCreateInfo::default().flags(vk::FenceCreateFlags::SIGNALED), None) }
                .map_err(vk_err("create fence"))?;
            let acquired = unsafe { d.create_semaphore(&vk::SemaphoreCreateInfo::default(), None) }.map_err(vk_err("create semaphore"))?;
            frames.push(PerFrame {
                cmd,
                fence,
                acquired,
                vertices: HostBuffer::null(),
                indices: HostBuffer::null(),
                consts: HostBuffer::null(),
                staging: HostBuffer::null(),
                garbage: Vec::new(),
            });
        }

        let scale = settings.scale.clamp(1, 8);
        let efb_extent = vk::Extent2D { width: EFB_WIDTH * scale, height: EFB_HEIGHT * scale };
        let efb_color = gpu.create_image(
            &mut alloc,
            COLOR_FORMAT,
            efb_extent,
            1,
            vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::TRANSFER_SRC | vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED,
            vk::ImageAspectFlags::COLOR,
        )?;
        let efb_depth = gpu.create_image(
            &mut alloc,
            DEPTH_FORMAT,
            efb_extent,
            1,
            vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT | vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED,
            vk::ImageAspectFlags::DEPTH,
        )?;
        let white = gpu.create_image(
            &mut alloc,
            COLOR_FORMAT,
            vk::Extent2D { width: 1, height: 1 },
            1,
            vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST,
            vk::ImageAspectFlags::COLOR,
        )?;

        // Descriptors: register words, eight textures, eight samplers, pushed per draw.
        let mut bindings = vec![
            vk::DescriptorSetLayoutBinding::default()
                .binding(0)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT),
        ];
        for i in 0..8 {
            bindings.push(
                vk::DescriptorSetLayoutBinding::default()
                    .binding(1 + i)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            );
            bindings.push(
                vk::DescriptorSetLayoutBinding::default()
                    .binding(9 + i)
                    .descriptor_type(vk::DescriptorType::SAMPLER)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            );
        }
        let set_layout = unsafe {
            d.create_descriptor_set_layout(
                &vk::DescriptorSetLayoutCreateInfo::default()
                    .flags(vk::DescriptorSetLayoutCreateFlags::PUSH_DESCRIPTOR_KHR)
                    .bindings(&bindings),
                None,
            )
        }
        .map_err(vk_err("create descriptor set layout"))?;
        let ranges = [vk::PushConstantRange::default()
            .stage_flags(vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT)
            .size(std::mem::size_of::<sb4_gx::frame::Blocks>() as u32)];
        let set_layouts = [set_layout];
        let layout = unsafe {
            d.create_pipeline_layout(&vk::PipelineLayoutCreateInfo::default().set_layouts(&set_layouts).push_constant_ranges(&ranges), None)
        }
        .map_err(vk_err("create pipeline layout"))?;
        let code = ash::util::read_spv(&mut std::io::Cursor::new(SHADER)).map_err(|e| format!("read shader: {e}"))?;
        let shader = unsafe { d.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&code), None) }
            .map_err(vk_err("create shader module"))?;
        let cache = unsafe { d.create_pipeline_cache(&vk::PipelineCacheCreateInfo::default(), None) }.map_err(vk_err("create pipeline cache"))?;
        let copy = CopyPass::new(&d)?;

        // One-time setup: framebuffer cleared to black and far depth, the 1×1 white texture.
        let cmd = cmds[FRAMES_IN_FLIGHT];
        unsafe {
            d.begin_command_buffer(cmd, &vk::CommandBufferBeginInfo::default().flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT))
                .map_err(vk_err("begin command buffer"))?;
            let none = (vk::ImageLayout::UNDEFINED, vk::PipelineStageFlags2::NONE, vk::AccessFlags2::NONE);
            let dst = (vk::ImageLayout::TRANSFER_DST_OPTIMAL, vk::PipelineStageFlags2::CLEAR, vk::AccessFlags2::TRANSFER_WRITE);
            let color_range = [vk::ImageSubresourceRange::default().aspect_mask(vk::ImageAspectFlags::COLOR).level_count(1).layer_count(1)];
            let depth_range = [vk::ImageSubresourceRange::default().aspect_mask(vk::ImageAspectFlags::DEPTH).level_count(1).layer_count(1)];
            for (image, aspect) in [
                (efb_color.image, vk::ImageAspectFlags::COLOR),
                (efb_depth.image, vk::ImageAspectFlags::DEPTH),
                (white.image, vk::ImageAspectFlags::COLOR),
            ] {
                barrier(&d, cmd, image, aspect, none, dst);
            }
            d.cmd_clear_color_image(cmd, efb_color.image, dst.0, &vk::ClearColorValue { float32: [0.0, 0.0, 0.0, 1.0] }, &color_range);
            d.cmd_clear_color_image(cmd, white.image, dst.0, &vk::ClearColorValue { float32: [1.0; 4] }, &color_range);
            d.cmd_clear_depth_stencil_image(cmd, efb_depth.image, dst.0, &vk::ClearDepthStencilValue { depth: 1.0, stencil: 0 }, &depth_range);
            barrier(&d, cmd, efb_color.image, vk::ImageAspectFlags::COLOR, dst, Self::efb_attachment());
            barrier(&d, cmd, efb_depth.image, vk::ImageAspectFlags::DEPTH, dst, Self::depth_attachment());
            barrier(&d, cmd, white.image, vk::ImageAspectFlags::COLOR, dst, Self::shader_read());
            d.end_command_buffer(cmd).map_err(vk_err("end command buffer"))?;
            let cmd_infos = [vk::CommandBufferSubmitInfo::default().command_buffer(cmd)];
            d.queue_submit2(gpu.queue, &[vk::SubmitInfo2::default().command_buffer_infos(&cmd_infos)], vk::Fence::null())
                .map_err(vk_err("submit setup"))?;
            d.queue_wait_idle(gpu.queue).map_err(vk_err("wait for setup"))?;
        }

        eprintln!(
            "[render] Vulkan on {}, internal resolution {}x{} ({}x)",
            gpu.device_name, efb_extent.width, efb_extent.height, scale
        );
        Ok(Renderer {
            gpu,
            alloc,
            swapchain,
            window: size,
            recreate: false,
            settings: Settings { scale, ..settings },
            pool,
            frames,
            current: 0,
            efb_color,
            efb_depth,
            set_layout,
            layout,
            shader,
            cache,
            pipelines: HashMap::new(),
            copy,
            samplers: HashMap::new(),
            textures: HashMap::new(),
            white,
            readback: HostBuffer::null(),
        })
    }

    fn efb_attachment() -> (vk::ImageLayout, vk::PipelineStageFlags2, vk::AccessFlags2) {
        (
            vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
            vk::PipelineStageFlags2::COLOR_ATTACHMENT_OUTPUT,
            vk::AccessFlags2::COLOR_ATTACHMENT_WRITE | vk::AccessFlags2::COLOR_ATTACHMENT_READ,
        )
    }

    fn depth_attachment() -> (vk::ImageLayout, vk::PipelineStageFlags2, vk::AccessFlags2) {
        (
            vk::ImageLayout::DEPTH_ATTACHMENT_OPTIMAL,
            vk::PipelineStageFlags2::EARLY_FRAGMENT_TESTS | vk::PipelineStageFlags2::LATE_FRAGMENT_TESTS,
            vk::AccessFlags2::DEPTH_STENCIL_ATTACHMENT_WRITE | vk::AccessFlags2::DEPTH_STENCIL_ATTACHMENT_READ,
        )
    }

    fn shader_read() -> (vk::ImageLayout, vk::PipelineStageFlags2, vk::AccessFlags2) {
        (vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL, vk::PipelineStageFlags2::FRAGMENT_SHADER, vk::AccessFlags2::SHADER_SAMPLED_READ)
    }

    pub fn device_name(&self) -> &str {
        &self.gpu.device_name
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        self.window = (width, height);
        self.recreate = true;
    }

    fn efb_extent(&self) -> vk::Extent2D {
        self.efb_color.extent
    }

    fn recreate_swapchain(&mut self) -> Result<()> {
        self.recreate = false;
        unsafe { self.gpu.device.device_wait_idle() }.map_err(vk_err("wait for GPU"))?;
        if self.window.0 == 0 || self.window.1 == 0 {
            // Minimised: keep rendering, show nothing.
            if let Some(old) = self.swapchain.take() {
                self.gpu.destroy_swapchain(&old);
            }
            return Ok(());
        }
        let old = self.swapchain.take();
        let new = self.gpu.create_swapchain(
            self.window.0,
            self.window.1,
            self.settings.vsync,
            old.as_ref().map_or(vk::SwapchainKHR::null(), |s| s.handle),
        )?;
        if let Some(old) = old {
            self.gpu.destroy_swapchain(&old);
        }
        self.swapchain = Some(new);
        Ok(())
    }

    fn pipeline(&mut self, key: PipelineKey) -> Result<vk::Pipeline> {
        if let Some(&p) = self.pipelines.get(&key) {
            return Ok(p);
        }
        let stages = [
            vk::PipelineShaderStageCreateInfo::default().stage(vk::ShaderStageFlags::VERTEX).module(self.shader).name(c"vs_main"),
            vk::PipelineShaderStageCreateInfo::default()
                .stage(vk::ShaderStageFlags::FRAGMENT)
                .module(self.shader)
                .name(if key.depth_from_texture { c"fs_ztex" } else { c"fs_main" }),
        ];
        let bindings = [vk::VertexInputBindingDescription::default().binding(0).stride(VERTEX_SIZE as u32).input_rate(vk::VertexInputRate::VERTEX)];
        let attr = |location: u32, format: vk::Format, offset: u32| {
            vk::VertexInputAttributeDescription::default().location(location).binding(0).format(format).offset(offset)
        };
        let f3 = vk::Format::R32G32B32_SFLOAT;
        let f4 = vk::Format::R32G32B32A32_SFLOAT;
        let attributes = [
            attr(0, f3, 0),
            attr(1, f3, 12),
            attr(2, f3, 24),
            attr(3, f3, 36),
            attr(4, vk::Format::R8G8B8A8_UNORM, 48),
            attr(5, vk::Format::R8G8B8A8_UNORM, 52),
            attr(6, f4, 56),
            attr(7, f4, 72),
            attr(8, f4, 88),
            attr(9, f4, 104),
            attr(10, vk::Format::R8G8B8A8_UINT, 120),
            attr(11, vk::Format::R8G8B8A8_UINT, 124),
            attr(12, vk::Format::R8G8B8A8_UINT, 128),
        ];
        let vertex_input = vk::PipelineVertexInputStateCreateInfo::default()
            .vertex_binding_descriptions(&bindings)
            .vertex_attribute_descriptions(&attributes);
        let topology = match key.topology {
            Topology::Triangles => vk::PrimitiveTopology::TRIANGLE_LIST,
            Topology::Lines => vk::PrimitiveTopology::LINE_LIST,
            Topology::Points => vk::PrimitiveTopology::POINT_LIST,
        };
        let assembly = vk::PipelineInputAssemblyStateCreateInfo::default().topology(topology);
        let viewport = vk::PipelineViewportStateCreateInfo::default().viewport_count(1).scissor_count(1);
        let raster = vk::PipelineRasterizationStateCreateInfo::default().polygon_mode(vk::PolygonMode::FILL).line_width(1.0);
        let multisample = vk::PipelineMultisampleStateCreateInfo::default().rasterization_samples(vk::SampleCountFlags::TYPE_1);
        let depth = vk::PipelineDepthStencilStateCreateInfo::default();

        let b = key.blend;
        let blend_on = b & 1 != 0;
        let logic_on = b >> 1 & 1 != 0;
        let mut mask = vk::ColorComponentFlags::empty();
        if b >> 3 & 1 != 0 {
            mask |= vk::ColorComponentFlags::R | vk::ColorComponentFlags::G | vk::ColorComponentFlags::B;
        }
        if b >> 4 & 1 != 0 {
            mask |= vk::ColorComponentFlags::A;
        }
        let mut attachment = vk::PipelineColorBlendAttachmentState::default().color_write_mask(mask);
        if blend_on {
            let (src, dst, op) = if b >> 11 & 1 != 0 {
                (vk::BlendFactor::ONE, vk::BlendFactor::ONE, vk::BlendOp::REVERSE_SUBTRACT)
            } else {
                (blend_factor(b >> 8 & 7, true, key.has_alpha), blend_factor(b >> 5 & 7, false, key.has_alpha), vk::BlendOp::ADD)
            };
            attachment = attachment
                .blend_enable(true)
                .src_color_blend_factor(src)
                .dst_color_blend_factor(dst)
                .color_blend_op(op)
                .src_alpha_blend_factor(src)
                .dst_alpha_blend_factor(dst)
                .alpha_blend_op(op);
        }
        let attachments = [attachment];
        let logic = b >> 12 & 0xF;
        let mut blend = vk::PipelineColorBlendStateCreateInfo::default().attachments(&attachments);
        if !blend_on && logic_on && logic != 3 {
            blend = blend.logic_op_enable(true).logic_op(vk::LogicOp::from_raw(logic as i32));
        }
        let dynamic_states = [
            vk::DynamicState::VIEWPORT,
            vk::DynamicState::SCISSOR,
            vk::DynamicState::LINE_WIDTH,
            vk::DynamicState::CULL_MODE,
            vk::DynamicState::FRONT_FACE,
            vk::DynamicState::DEPTH_TEST_ENABLE,
            vk::DynamicState::DEPTH_WRITE_ENABLE,
            vk::DynamicState::DEPTH_COMPARE_OP,
        ];
        let dynamic = vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dynamic_states);
        let color_formats = [COLOR_FORMAT];
        let mut rendering =
            vk::PipelineRenderingCreateInfo::default().color_attachment_formats(&color_formats).depth_attachment_format(DEPTH_FORMAT);
        let info = vk::GraphicsPipelineCreateInfo::default()
            .stages(&stages)
            .vertex_input_state(&vertex_input)
            .input_assembly_state(&assembly)
            .viewport_state(&viewport)
            .rasterization_state(&raster)
            .multisample_state(&multisample)
            .depth_stencil_state(&depth)
            .color_blend_state(&blend)
            .dynamic_state(&dynamic)
            .layout(self.layout)
            .push_next(&mut rendering);
        let pipeline = unsafe { self.gpu.device.create_graphics_pipelines(self.cache, &[info], None) }
            .map_err(|(_, e)| format!("create pipeline: {e}"))?[0];
        self.pipelines.insert(key, pipeline);
        Ok(pipeline)
    }

    fn sampler(&mut self, word: u32) -> Result<vk::Sampler> {
        if let Some(&s) = self.samplers.get(&word) {
            return Ok(s);
        }
        let address = |w: u32| match w {
            0 => vk::SamplerAddressMode::CLAMP_TO_EDGE,
            2 => vk::SamplerAddressMode::MIRRORED_REPEAT,
            _ => vk::SamplerAddressMode::REPEAT,
        };
        let filter = |linear: bool| if linear { vk::Filter::LINEAR } else { vk::Filter::NEAREST };
        let mip = sampler::mip_mode(word);
        let max_bias = self.gpu.limits.max_sampler_lod_bias;
        let (min_lod, max_lod) = if mip == 0 { (0.0, 0.0) } else { (sampler::min_lod(word), sampler::max_lod(word).max(sampler::min_lod(word))) };
        let info = vk::SamplerCreateInfo::default()
            .address_mode_u(address(sampler::wrap_s(word)))
            .address_mode_v(address(sampler::wrap_t(word)))
            .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .mag_filter(filter(sampler::mag_linear(word)))
            .min_filter(filter(sampler::min_linear(word)))
            .mipmap_mode(if mip == 2 { vk::SamplerMipmapMode::LINEAR } else { vk::SamplerMipmapMode::NEAREST })
            .mip_lod_bias(sampler::lod_bias(word).clamp(-max_bias, max_bias))
            .min_lod(min_lod)
            .max_lod(max_lod);
        let s = unsafe { self.gpu.device.create_sampler(&info, None) }.map_err(vk_err("create sampler"))?;
        self.samplers.insert(word, s);
        Ok(s)
    }

    /// Records texture creation and upload for the frame's new textures.
    fn upload_textures(&mut self, frame: &Frame, f: usize) -> Result<()> {
        if frame.uploads.is_empty() {
            return Ok(());
        }
        let total: usize = frame.uploads.iter().map(|u| u.rgba.len().div_ceil(16) * 16).sum();
        self.gpu.ensure_host_buffer(&mut self.frames[f].staging, total as u64, vk::BufferUsageFlags::TRANSFER_SRC)?;
        let d = self.gpu.device.clone();
        let cmd = self.frames[f].cmd;
        let mut offset = 0usize;
        for up in &frame.uploads {
            self.frames[f].staging.write(offset, &up.rgba);
            let extent = vk::Extent2D { width: up.width.max(1), height: up.height.max(1) };
            let image = self.gpu.create_image(
                &mut self.alloc,
                COLOR_FORMAT,
                extent,
                up.levels.max(1),
                vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST,
                vk::ImageAspectFlags::COLOR,
            )?;
            let dst = (vk::ImageLayout::TRANSFER_DST_OPTIMAL, vk::PipelineStageFlags2::COPY, vk::AccessFlags2::TRANSFER_WRITE);
            barrier(
                &d,
                cmd,
                image.image,
                vk::ImageAspectFlags::COLOR,
                (vk::ImageLayout::UNDEFINED, vk::PipelineStageFlags2::NONE, vk::AccessFlags2::NONE),
                dst,
            );
            let mut regions = Vec::new();
            let mut level_offset = offset;
            for level in 0..up.levels.max(1) {
                let (w, h) = ((extent.width >> level).max(1), (extent.height >> level).max(1));
                regions.push(
                    vk::BufferImageCopy::default()
                        .buffer_offset(level_offset as u64)
                        .image_subresource(
                            vk::ImageSubresourceLayers::default().aspect_mask(vk::ImageAspectFlags::COLOR).mip_level(level).layer_count(1),
                        )
                        .image_extent(vk::Extent3D { width: w, height: h, depth: 1 }),
                );
                level_offset += (w * h * 4) as usize;
            }
            unsafe { d.cmd_copy_buffer_to_image(cmd, self.frames[f].staging.buffer, image.image, dst.0, &regions) };
            barrier(&d, cmd, image.image, vk::ImageAspectFlags::COLOR, dst, Self::shader_read());
            if let Some(old) = self.textures.insert(up.id, image) {
                self.frames[f].garbage.push(old);
            }
            offset += up.rgba.len().div_ceil(16) * 16;
        }
        Ok(())
    }

    fn begin_efb(&self, cmd: vk::CommandBuffer) {
        let color = [vk::RenderingAttachmentInfo::default()
            .image_view(self.efb_color.view)
            .image_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
            .load_op(vk::AttachmentLoadOp::LOAD)
            .store_op(vk::AttachmentStoreOp::STORE)];
        let depth = vk::RenderingAttachmentInfo::default()
            .image_view(self.efb_depth.view)
            .image_layout(vk::ImageLayout::DEPTH_ATTACHMENT_OPTIMAL)
            .load_op(vk::AttachmentLoadOp::LOAD)
            .store_op(vk::AttachmentStoreOp::STORE);
        let info = vk::RenderingInfo::default()
            .render_area(vk::Rect2D { offset: vk::Offset2D::default(), extent: self.efb_extent() })
            .layer_count(1)
            .color_attachments(&color)
            .depth_attachment(&depth);
        let d = &self.gpu.device;
        unsafe {
            d.cmd_begin_rendering(cmd, &info);
            d.cmd_set_front_face(cmd, vk::FrontFace::CLOCKWISE);
        }
    }

    /// Renders one frame and shows its display copy, if it has one.
    pub fn render(&mut self, frame: &Frame) -> Result<()> {
        if self.recreate {
            self.recreate_swapchain()?;
        }
        let d = self.gpu.device.clone();
        let f = self.current;
        self.current = (self.current + 1) % FRAMES_IN_FLIGHT;
        unsafe {
            d.wait_for_fences(&[self.frames[f].fence], true, u64::MAX).map_err(vk_err("wait for frame"))?;
            d.reset_fences(&[self.frames[f].fence]).map_err(vk_err("reset fence"))?;
        }
        for image in std::mem::take(&mut self.frames[f].garbage) {
            self.gpu.destroy_image(&mut self.alloc, &image);
        }
        for id in &frame.evictions {
            if let Some(image) = self.textures.remove(id) {
                self.frames[f].garbage.push(image);
            }
        }

        // Frame data into this frame's buffers.
        let index_bytes: &[u8] = unsafe { std::slice::from_raw_parts(frame.indices.as_ptr().cast(), frame.indices.len() * 4) };
        let const_bytes: &[u8] = unsafe { std::slice::from_raw_parts(frame.consts.as_ptr().cast(), frame.consts.len() * 4) };
        {
            let pf = &mut self.frames[f];
            self.gpu.ensure_host_buffer(&mut pf.vertices, frame.vertices.len() as u64, vk::BufferUsageFlags::VERTEX_BUFFER)?;
            self.gpu.ensure_host_buffer(&mut pf.indices, index_bytes.len() as u64, vk::BufferUsageFlags::INDEX_BUFFER)?;
            self.gpu.ensure_host_buffer(&mut pf.consts, const_bytes.len() as u64, vk::BufferUsageFlags::STORAGE_BUFFER)?;
            pf.vertices.write(0, &frame.vertices);
            pf.indices.write(0, index_bytes);
            pf.consts.write(0, const_bytes);
        }

        let cmd = self.frames[f].cmd;
        unsafe {
            d.reset_command_buffer(cmd, vk::CommandBufferResetFlags::empty()).map_err(vk_err("reset command buffer"))?;
            d.begin_command_buffer(cmd, &vk::CommandBufferBeginInfo::default().flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT))
                .map_err(vk_err("begin command buffer"))?;
        }
        self.upload_textures(frame, f)?;

        // A swapchain image to show the display copy on.
        let mut target = None;
        if frame.commands.iter().any(|c| matches!(c, Command::Present { .. })) {
            if let Some(sc) = &self.swapchain {
                match unsafe { self.gpu.swapchain_fn.acquire_next_image(sc.handle, u64::MAX, self.frames[f].acquired, vk::Fence::null()) } {
                    Ok((index, suboptimal)) => {
                        target = Some(index);
                        if suboptimal {
                            self.recreate = true;
                        }
                    }
                    Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => self.recreate = true,
                    Err(e) => return Err(format!("acquire swapchain image: {e}")),
                }
            }
        }

        let dump_this = self.settings.dump.as_ref().is_some_and(|d| frame.number >= d.from && frame.number % d.every.max(1) == 0);
        let mut dumped: Option<(u32, u32)> = None;

        self.begin_efb(cmd);
        unsafe {
            d.cmd_bind_vertex_buffers(cmd, 0, &[self.frames[f].vertices.buffer], &[0]);
            d.cmd_bind_index_buffer(cmd, self.frames[f].indices.buffer, 0, vk::IndexType::UINT32);
        }
        let mut bound_pipeline = vk::Pipeline::null();
        let mut bound_textures: Option<[TextureBinding; 8]> = None;
        let mut presented = false;
        for command in &frame.commands {
            match command {
                Command::Draw(draw) => self.draw(cmd, f, draw, &mut bound_pipeline, &mut bound_textures)?,
                Command::Clear(clear) => {
                    let Some(rect) = scaled_rect(clear.rect, self.settings.scale, self.efb_extent()) else { continue };
                    let mut attachments = Vec::new();
                    if clear.clear_color || clear.clear_alpha {
                        let c = clear.color.map(|v| v as f32 / 255.0);
                        attachments.push(vk::ClearAttachment {
                            aspect_mask: vk::ImageAspectFlags::COLOR,
                            color_attachment: 0,
                            clear_value: vk::ClearValue { color: vk::ClearColorValue { float32: c } },
                        });
                    }
                    if let Some(depth) = clear.depth {
                        attachments.push(vk::ClearAttachment {
                            aspect_mask: vk::ImageAspectFlags::DEPTH,
                            color_attachment: 0,
                            clear_value: vk::ClearValue { depth_stencil: vk::ClearDepthStencilValue { depth, stencil: 0 } },
                        });
                    }
                    if !attachments.is_empty() {
                        let rects = [vk::ClearRect { rect, base_array_layer: 0, layer_count: 1 }];
                        unsafe { d.cmd_clear_attachments(cmd, &attachments, &rects) };
                    }
                }
                Command::Present { source } => {
                    let Some(src) = scaled_rect(*source, self.settings.scale, self.efb_extent()) else { continue };
                    unsafe { d.cmd_end_rendering(cmd) };
                    let to_src = (vk::ImageLayout::TRANSFER_SRC_OPTIMAL, vk::PipelineStageFlags2::ALL_TRANSFER, vk::AccessFlags2::TRANSFER_READ);
                    barrier(&d, cmd, self.efb_color.image, vk::ImageAspectFlags::COLOR, Self::efb_attachment(), to_src);
                    if let (Some(index), Some(sc), false) = (target, &self.swapchain, presented) {
                        self.blit_to_swapchain(cmd, sc, index, src);
                        presented = true;
                    }
                    if dump_this && dumped.is_none() {
                        let size = src.extent.width as u64 * src.extent.height as u64 * 4;
                        self.gpu.ensure_host_buffer(&mut self.readback, size, vk::BufferUsageFlags::TRANSFER_DST)?;
                        let region = vk::BufferImageCopy::default()
                            .image_subresource(vk::ImageSubresourceLayers::default().aspect_mask(vk::ImageAspectFlags::COLOR).layer_count(1))
                            .image_offset(vk::Offset3D { x: src.offset.x, y: src.offset.y, z: 0 })
                            .image_extent(vk::Extent3D { width: src.extent.width, height: src.extent.height, depth: 1 });
                        unsafe {
                            d.cmd_copy_image_to_buffer(cmd, self.efb_color.image, to_src.0, self.readback.buffer, &[region]);
                        }
                        dumped = Some((src.extent.width, src.extent.height));
                    }
                    barrier(&d, cmd, self.efb_color.image, vk::ImageAspectFlags::COLOR, to_src, Self::efb_attachment());
                    self.begin_efb(cmd);
                    bound_pipeline = vk::Pipeline::null();
                }
                Command::CopyToTexture(copy) => {
                    unsafe { d.cmd_end_rendering(cmd) };
                    self.copy_to_texture(cmd, f, copy)?;
                    self.begin_efb(cmd);
                    // The copy pass has its own pipeline layout and descriptors.
                    bound_pipeline = vk::Pipeline::null();
                    bound_textures = None;
                }
            }
        }
        unsafe {
            d.cmd_end_rendering(cmd);
            d.end_command_buffer(cmd).map_err(vk_err("end command buffer"))?;
        }

        // Submit; if an image was acquired, wait for it and present it.
        let cmd_infos = [vk::CommandBufferSubmitInfo::default().command_buffer(cmd)];
        let mut waits = Vec::new();
        let mut signals = Vec::new();
        if let (Some(index), Some(sc)) = (target, &self.swapchain) {
            waits.push(vk::SemaphoreSubmitInfo::default().semaphore(self.frames[f].acquired).stage_mask(vk::PipelineStageFlags2::ALL_TRANSFER));
            signals.push(vk::SemaphoreSubmitInfo::default().semaphore(sc.rendered[index as usize]).stage_mask(vk::PipelineStageFlags2::ALL_COMMANDS));
        }
        let submit = vk::SubmitInfo2::default().command_buffer_infos(&cmd_infos).wait_semaphore_infos(&waits).signal_semaphore_infos(&signals);
        unsafe { d.queue_submit2(self.gpu.queue, &[submit], self.frames[f].fence) }.map_err(vk_err("submit frame"))?;
        if let (Some(index), Some(sc)) = (target, &self.swapchain) {
            let swapchains = [sc.handle];
            let indices = [index];
            let wait = [sc.rendered[index as usize]];
            let info = vk::PresentInfoKHR::default().wait_semaphores(&wait).swapchains(&swapchains).image_indices(&indices);
            match unsafe { self.gpu.swapchain_fn.queue_present(self.gpu.queue, &info) } {
                Ok(suboptimal) => self.recreate |= suboptimal,
                Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => self.recreate = true,
                Err(e) => return Err(format!("present: {e}")),
            }
        }

        if let (Some((w, h)), Some(dump)) = (dumped, &self.settings.dump) {
            unsafe { d.wait_for_fences(&[self.frames[f].fence], true, u64::MAX) }.map_err(vk_err("wait for dump"))?;
            let path = dump.dir.join(format!("frame-{:06}.png", frame.number));
            if let Err(e) = write_png(&path, w, h, self.readback.read((w * h * 4) as usize)) {
                eprintln!("[render] could not write {}: {e}", path.display());
            }
        }
        Ok(())
    }

    /// Copies a framebuffer region into the texture `copy.id`, at the internal resolution.
    /// Called outside a render pass.
    fn copy_to_texture(&mut self, cmd: vk::CommandBuffer, f: usize, copy: &TextureCopy) -> Result<()> {
        let d = self.gpu.device.clone();
        let scale = self.settings.scale;
        let extent = vk::Extent2D { width: copy.width * scale, height: copy.height * scale };
        // A copy the game repeats draws into the texture it made last time.
        if self.textures.get(&copy.id).is_none_or(|image| image.extent != extent) {
            let image = self.gpu.create_image(
                &mut self.alloc,
                COLOR_FORMAT,
                extent,
                1,
                vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::SAMPLED,
                vk::ImageAspectFlags::COLOR,
            )?;
            if let Some(old) = self.textures.insert(copy.id, image) {
                self.frames[f].garbage.push(old);
            }
        }
        let (target, target_view) = {
            let image = &self.textures[&copy.id];
            (image.image, image.view)
        };

        let (source, aspect, attached) = if copy.depth {
            (&self.efb_depth, vk::ImageAspectFlags::DEPTH, Self::depth_attachment())
        } else {
            (&self.efb_color, vk::ImageAspectFlags::COLOR, Self::efb_attachment())
        };
        let read = Self::shader_read();
        barrier(&d, cmd, source.image, aspect, attached, read);
        // The old contents go, once earlier draws have finished sampling them and an earlier
        // copy into the same texture has finished writing it.
        barrier(
            &d,
            cmd,
            target,
            vk::ImageAspectFlags::COLOR,
            (
                vk::ImageLayout::UNDEFINED,
                vk::PipelineStageFlags2::FRAGMENT_SHADER | vk::PipelineStageFlags2::COLOR_ATTACHMENT_OUTPUT,
                vk::AccessFlags2::COLOR_ATTACHMENT_WRITE,
            ),
            Self::efb_attachment(),
        );

        let color = [vk::RenderingAttachmentInfo::default()
            .image_view(target_view)
            .image_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
            .load_op(vk::AttachmentLoadOp::DONT_CARE)
            .store_op(vk::AttachmentStoreOp::STORE)];
        let area = vk::Rect2D { offset: vk::Offset2D::default(), extent };
        let info = vk::RenderingInfo::default().render_area(area).layer_count(1).color_attachments(&color);
        let r = copy.source;
        let params = CopyParams {
            source: [
                r.x as f32 / EFB_WIDTH as f32,
                r.y as f32 / EFB_HEIGHT as f32,
                (r.x + r.width) as f32 / EFB_WIDTH as f32,
                (r.y + r.height) as f32 / EFB_HEIGHT as f32,
            ],
            format: copy.format,
            flags: copy.intensity as u32 | (!copy.alpha as u32) << 1,
            _pad: [0; 2],
        };
        let params: &[u8] =
            unsafe { std::slice::from_raw_parts((&params as *const CopyParams).cast(), std::mem::size_of::<CopyParams>()) };
        let image_info = [vk::DescriptorImageInfo {
            sampler: vk::Sampler::null(),
            image_view: source.view,
            image_layout: vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
        }];
        let sampler_info =
            [vk::DescriptorImageInfo { sampler: self.copy.sampler, image_view: vk::ImageView::null(), image_layout: vk::ImageLayout::UNDEFINED }];
        let writes = [
            vk::WriteDescriptorSet::default()
                .dst_binding(if copy.depth { 1 } else { 0 })
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .image_info(&image_info),
            vk::WriteDescriptorSet::default().dst_binding(2).descriptor_type(vk::DescriptorType::SAMPLER).image_info(&sampler_info),
        ];
        unsafe {
            d.cmd_begin_rendering(cmd, &info);
            d.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, if copy.depth { self.copy.depth } else { self.copy.color });
            d.cmd_set_viewport(
                cmd,
                0,
                &[vk::Viewport { x: 0.0, y: 0.0, width: extent.width as f32, height: extent.height as f32, min_depth: 0.0, max_depth: 1.0 }],
            );
            d.cmd_set_scissor(cmd, 0, &[area]);
            self.gpu.push_fn.cmd_push_descriptor_set(cmd, vk::PipelineBindPoint::GRAPHICS, self.copy.layout, 0, &writes);
            d.cmd_push_constants(cmd, self.copy.layout, vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT, 0, params);
            d.cmd_draw(cmd, 3, 1, 0, 0);
            d.cmd_end_rendering(cmd);
        }
        barrier(&d, cmd, target, vk::ImageAspectFlags::COLOR, Self::efb_attachment(), read);
        barrier(&d, cmd, source.image, aspect, read, attached);
        Ok(())
    }

    fn blit_to_swapchain(&self, cmd: vk::CommandBuffer, sc: &Swapchain, index: u32, src: vk::Rect2D) {
        let d = &self.gpu.device;
        let image = sc.images[index as usize];
        let dst = (vk::ImageLayout::TRANSFER_DST_OPTIMAL, vk::PipelineStageFlags2::ALL_TRANSFER, vk::AccessFlags2::TRANSFER_WRITE);
        barrier(
            d,
            cmd,
            image,
            vk::ImageAspectFlags::COLOR,
            (vk::ImageLayout::UNDEFINED, vk::PipelineStageFlags2::ALL_TRANSFER, vk::AccessFlags2::NONE),
            dst,
        );
        let range = [vk::ImageSubresourceRange::default().aspect_mask(vk::ImageAspectFlags::COLOR).level_count(1).layer_count(1)];
        unsafe { d.cmd_clear_color_image(cmd, image, dst.0, &vk::ClearColorValue { float32: [0.0, 0.0, 0.0, 1.0] }, &range) };
        barrier(d, cmd, image, vk::ImageAspectFlags::COLOR, dst, dst);
        let (x0, y0, x1, y1) = letterbox(sc.extent.width, sc.extent.height);
        let layers = vk::ImageSubresourceLayers::default().aspect_mask(vk::ImageAspectFlags::COLOR).layer_count(1);
        let blit = vk::ImageBlit::default()
            .src_subresource(layers)
            .src_offsets([
                vk::Offset3D { x: src.offset.x, y: src.offset.y, z: 0 },
                vk::Offset3D { x: src.offset.x + src.extent.width as i32, y: src.offset.y + src.extent.height as i32, z: 1 },
            ])
            .dst_subresource(layers)
            .dst_offsets([vk::Offset3D { x: x0, y: y0, z: 0 }, vk::Offset3D { x: x1, y: y1, z: 1 }]);
        unsafe {
            d.cmd_blit_image(
                cmd,
                self.efb_color.image,
                vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                image,
                dst.0,
                &[blit],
                vk::Filter::LINEAR,
            )
        };
        barrier(
            d,
            cmd,
            image,
            vk::ImageAspectFlags::COLOR,
            dst,
            (vk::ImageLayout::PRESENT_SRC_KHR, vk::PipelineStageFlags2::NONE, vk::AccessFlags2::NONE),
        );
    }

    fn draw(
        &mut self,
        cmd: vk::CommandBuffer,
        f: usize,
        draw: &Draw,
        bound_pipeline: &mut vk::Pipeline,
        bound_textures: &mut Option<[TextureBinding; 8]>,
    ) -> Result<()> {
        let s = &draw.state;
        let scale = self.settings.scale as f32;
        let [vx, vy, vw, vh] = s.viewport.map(f32::from_bits);
        if !(vw > 0.0) || vh == 0.0 || !vx.is_finite() || !vy.is_finite() || !vh.is_finite() {
            return Ok(());
        }
        let Some(scissor) = scaled_rect(s.scissor, self.settings.scale, self.efb_extent()) else {
            return Ok(());
        };
        let key = PipelineKey {
            blend: s.blend & 0xFFFF,
            has_alpha: s.has_alpha,
            topology: draw.topology,
            depth_from_texture: s.depth_from_texture,
        };
        let pipeline = self.pipeline(key)?;
        let d = self.gpu.device.clone();
        unsafe {
            if pipeline != *bound_pipeline {
                d.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, pipeline);
                *bound_pipeline = pipeline;
            }
            d.cmd_set_viewport(
                cmd,
                0,
                &[vk::Viewport { x: vx * scale, y: vy * scale, width: vw * scale, height: vh * scale, min_depth: 0.0, max_depth: 1.0 }],
            );
            d.cmd_set_scissor(cmd, 0, &[scissor]);
            d.cmd_set_cull_mode(
                cmd,
                match s.cull {
                    0 => vk::CullModeFlags::NONE,
                    1 => vk::CullModeFlags::BACK,
                    2 => vk::CullModeFlags::FRONT,
                    _ => vk::CullModeFlags::FRONT_AND_BACK,
                },
            );
            let test = s.depth & 1 != 0;
            d.cmd_set_depth_test_enable(cmd, test);
            d.cmd_set_depth_write_enable(cmd, test && s.depth >> 4 & 1 != 0);
            d.cmd_set_depth_compare_op(cmd, vk::CompareOp::from_raw((s.depth >> 1 & 7) as i32));
            let width = if self.gpu.wide_lines {
                (f32::from_bits(s.line_width) * scale).clamp(1.0, self.gpu.limits.line_width_range[1])
            } else {
                1.0
            };
            d.cmd_set_line_width(cmd, width);
        }

        if *bound_textures != Some(draw.textures) {
            let mut views = [self.white.view; 8];
            let mut samplers = [vk::Sampler::null(); 8];
            for (i, t) in draw.textures.iter().enumerate() {
                if let Some(image) = self.textures.get(&t.id) {
                    views[i] = image.view;
                }
                samplers[i] = self.sampler(t.sampler)?;
            }
            let buffer_info = [vk::DescriptorBufferInfo { buffer: self.frames[f].consts.buffer, offset: 0, range: vk::WHOLE_SIZE }];
            let image_infos: [[vk::DescriptorImageInfo; 1]; 8] = std::array::from_fn(|i| {
                [vk::DescriptorImageInfo { sampler: vk::Sampler::null(), image_view: views[i], image_layout: vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL }]
            });
            let sampler_infos: [[vk::DescriptorImageInfo; 1]; 8] = std::array::from_fn(|i| {
                [vk::DescriptorImageInfo { sampler: samplers[i], image_view: vk::ImageView::null(), image_layout: vk::ImageLayout::UNDEFINED }]
            });
            let mut writes = vec![
                vk::WriteDescriptorSet::default()
                    .dst_binding(0)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&buffer_info),
            ];
            for i in 0..8 {
                writes.push(
                    vk::WriteDescriptorSet::default()
                        .dst_binding(1 + i as u32)
                        .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                        .image_info(&image_infos[i]),
                );
                writes.push(
                    vk::WriteDescriptorSet::default()
                        .dst_binding(9 + i as u32)
                        .descriptor_type(vk::DescriptorType::SAMPLER)
                        .image_info(&sampler_infos[i]),
                );
            }
            unsafe { self.gpu.push_fn.cmd_push_descriptor_set(cmd, vk::PipelineBindPoint::GRAPHICS, self.layout, 0, &writes) };
            *bound_textures = Some(draw.textures);
        }

        let blocks = sb4_gx::frame::Blocks { scale: self.settings.scale, ..draw.blocks };
        let blocks: &[u8] = unsafe {
            std::slice::from_raw_parts((&blocks as *const sb4_gx::frame::Blocks).cast(), std::mem::size_of::<sb4_gx::frame::Blocks>())
        };
        unsafe {
            d.cmd_push_constants(cmd, self.layout, vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT, 0, blocks);
            d.cmd_draw_indexed(cmd, draw.index_count, 1, draw.first_index, 0, 0);
        }
        Ok(())
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        let d = self.gpu.device.clone();
        unsafe {
            let _ = d.device_wait_idle();
            for (_, p) in self.pipelines.drain() {
                d.destroy_pipeline(p, None);
            }
            for (_, s) in self.samplers.drain() {
                d.destroy_sampler(s, None);
            }
        }
        self.copy.destroy(&d);
        let textures: Vec<Image> = self.textures.drain().map(|(_, i)| i).collect();
        for image in textures {
            self.gpu.destroy_image(&mut self.alloc, &image);
        }
        for pf in &mut self.frames {
            for image in std::mem::take(&mut pf.garbage) {
                self.gpu.destroy_image(&mut self.alloc, &image);
            }
            for b in [&mut pf.vertices, &mut pf.indices, &mut pf.consts, &mut pf.staging] {
                self.gpu.destroy_host_buffer(b);
            }
            unsafe {
                d.destroy_fence(pf.fence, None);
                d.destroy_semaphore(pf.acquired, None);
            }
        }
        for image in [&self.efb_color, &self.efb_depth, &self.white] {
            self.gpu.destroy_image(&mut self.alloc, image);
        }
        self.gpu.destroy_host_buffer(&mut self.readback);
        if let Some(sc) = self.swapchain.take() {
            self.gpu.destroy_swapchain(&sc);
        }
        unsafe {
            d.destroy_pipeline_cache(self.cache, None);
            d.destroy_shader_module(self.shader, None);
            d.destroy_pipeline_layout(self.layout, None);
            d.destroy_descriptor_set_layout(self.set_layout, None);
            d.destroy_command_pool(self.pool, None);
        }
        self.alloc.destroy(&d);
    }
}

fn write_png(path: &std::path::Path, width: u32, height: u32, rgba: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let file = std::io::BufWriter::new(std::fs::File::create(path)?);
    let mut encoder = png::Encoder::new(file, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(std::io::Error::other)?;
    // The display ignores framebuffer alpha.
    let opaque: Vec<u8> = rgba.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2], 255]).collect();
    writer.write_image_data(&opaque).map_err(std::io::Error::other)?;
    Ok(())
}
