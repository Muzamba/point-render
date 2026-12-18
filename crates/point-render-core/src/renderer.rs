mod frame;
mod pass;
mod swapchain;

use ash::khr::{push_descriptor, synchronization2};
use ash::vk;
use tracing::debug;

use crate::{
    constants, context,
    renderer::pass::{compute_pass, gui_pass},
    resources,
};
use std::sync;

pub struct Renderer {
    vulkan_ctx: sync::Arc<context::VulkanContext>,

    push_descriptor_loader: push_descriptor::Device,
    synchronization2: synchronization2::Device,

    swapchain_ctx: swapchain::SwapchainContext,

    storage_image_ping: resources::image::Texture,
    storage_image_pong: resources::image::Texture,

    first_compute_pass: pass::compute_pass::ComputePass_RT,
    last_compute_pass: pass::compute_pass::ComputePass_TM,

    // inter_passes: Vec<Box<dyn pass::Pass>>,

    // final_compute_pass: pass::compute_pass::ComputePass,

    pub gui_pass: pass::gui_pass::GuiPass,
    frames: Vec<frame::FrameData>,

    frame_index: usize,

    is_framebuffer_resized: bool,

    swapchain_semaphores: Vec<vk::Semaphore>,

    old_target_width: u32,
    old_target_height: u32,

    pub target_width: u32,
    pub target_height: u32,
    pub render_width: u32,
    pub render_height: u32,
    pub lock_render_resolution: bool,

    already_destroyed: bool,

    pub ping_pong_state: bool,
    pub camera_moved_this_frame: bool,
}

impl Renderer {
    pub fn new(
        vulkan_ctx: sync::Arc<context::VulkanContext>,
        window: &winit::window::Window,
        fallback_width: u32,
        fallback_height: u32,
    ) -> anyhow::Result<Self> {
        let swapchain_ctx =
            swapchain::SwapchainContext::new(vulkan_ctx.clone(), fallback_width, fallback_height)?;

        let storage_image_ping = resources::image::Texture::new(
            vulkan_ctx.clone(),
            fallback_width,
            fallback_height,
            vk::Format::R16G16B16A16_SFLOAT,
            "imagem_ping",
        )?;

        let storage_image_pong = resources::image::Texture::new(
            vulkan_ctx.clone(),
            fallback_width,
            fallback_height,
            vk::Format::R16G16B16A16_SFLOAT,
            "image_pong",
        )?;

        vulkan_ctx.execute_one_time_cmd(|command_buffer| {
            let barrier_ping = vk::ImageMemoryBarrier2::default()
                .src_stage_mask(vk::PipelineStageFlags2::TOP_OF_PIPE)
                .src_access_mask(vk::AccessFlags2::NONE)
                .old_layout(vk::ImageLayout::UNDEFINED)
                .dst_stage_mask(vk::PipelineStageFlags2::COMPUTE_SHADER)
                .dst_access_mask(vk::AccessFlags2::SHADER_READ | vk::AccessFlags2::SHADER_WRITE)
                .new_layout(vk::ImageLayout::GENERAL)
                .image(storage_image_ping.image) 
                .subresource_range(vk::ImageSubresourceRange {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    base_mip_level: 0,
                    level_count: 1,
                    base_array_layer: 0,
                    layer_count: 1,
                });

            let barrier_pong = vk::ImageMemoryBarrier2::default()
                .src_stage_mask(vk::PipelineStageFlags2::TOP_OF_PIPE)
                .src_access_mask(vk::AccessFlags2::NONE)
                .old_layout(vk::ImageLayout::UNDEFINED)
                .dst_stage_mask(vk::PipelineStageFlags2::COMPUTE_SHADER)
                .dst_access_mask(vk::AccessFlags2::SHADER_READ | vk::AccessFlags2::SHADER_WRITE)
                .new_layout(vk::ImageLayout::GENERAL)
                .image(storage_image_pong.image) 
                .subresource_range(vk::ImageSubresourceRange {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    base_mip_level: 0,
                    level_count: 1,
                    base_array_layer: 0,
                    layer_count: 1,
                });

            let barriers = [barrier_ping, barrier_pong];
            let dependency_info = vk::DependencyInfo::default()
                .image_memory_barriers(&barriers);

            unsafe {
                vulkan_ctx.device.cmd_pipeline_barrier2(command_buffer, &dependency_info);
            }
        });

        let push_descriptor_loader =
            push_descriptor::Device::new(&vulkan_ctx.instance, &vulkan_ctx.device);

        let synchronization2 =
            ash::khr::synchronization2::Device::new(&vulkan_ctx.instance, &vulkan_ctx.device);

        let first_compute_pass = compute_pass::ComputePass_RT::new(vulkan_ctx.clone())?;
        let last_compute_pass = compute_pass::ComputePass_TM::new(vulkan_ctx.clone())?;

        let gui_pass = pass::gui_pass::GuiPass::new(
            vulkan_ctx.clone(),
            vulkan_ctx.allocator.as_ref().unwrap().clone(),
            window,
            window.scale_factor() as f32,
            swapchain_ctx.format,
        )?;

        let mut frames: Vec<frame::FrameData> = Vec::with_capacity(constants::MAX_FRAMES_INFLIGHT);

        for _ in 0..crate::constants::MAX_FRAMES_INFLIGHT {
            frames.push(frame::FrameData::new(
                vulkan_ctx.device.clone(),
                vulkan_ctx.graphic_queue.clone(),
            )?);
        }

        let swapchain_semaphores =
            create_swapchain_semaphores(&vulkan_ctx, swapchain_ctx.images.len())?;

        Ok(Self {
            vulkan_ctx,
            push_descriptor_loader,
            synchronization2,
            swapchain_ctx,

            storage_image_ping,
            storage_image_pong,

            first_compute_pass,
            last_compute_pass,
            // inter_passes:,
            // final_compute_pass:,
            gui_pass,
            frames,
            frame_index: 0,
            is_framebuffer_resized: false,

            swapchain_semaphores,

            target_width: fallback_width,
            target_height: fallback_height,
            render_width: fallback_width,
            render_height: fallback_height,
            lock_render_resolution: false,
            old_target_width: fallback_width,
            old_target_height: fallback_height,

            already_destroyed: false,

            camera_moved_this_frame: true,
            ping_pong_state: false,
        })
    }

    pub fn at_begin(&self) {}

    pub fn draw(&mut self, scene: &mut crate::scene::Scene) {
        let taa_enabled = (scene.render_flags & crate::scene::flags::TAA) != 0 && scene.debug_mode == 0;
        if !taa_enabled || self.camera_moved_this_frame || scene.light_moved_this_frame {
            scene.camera.frame_counting = 1;
        } else {
            scene.camera.frame_counting += 1;
        }

        let current_frame = &mut self.frames[self.frame_index];

        unsafe {
            self.vulkan_ctx
                .device
                .wait_for_fences(&[current_frame.in_flight_fence], true, u64::MAX)
                .expect("Erro ao esperar fences");
        }

        let result = unsafe {
            self.swapchain_ctx.loader.acquire_next_image(
                self.swapchain_ctx.swapchain,
                u64::MAX,
                current_frame.image_available_semaphore,
                vk::Fence::null(),
            )
        };

        let image_index = match result {
            Ok((image_index, is_sub_optmal)) => {
                if is_sub_optmal || self.is_framebuffer_resized {
                    self.is_framebuffer_resized = false;
                    self.recreate_swapchain();
                    return;
                }
                image_index
            }
            Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => {
                self.recreate_swapchain();
                return;
            }
            Err(e) => {
                panic!("Erro ao adiquirir a proxima imagem: {:?}", e);
            }
        };

        unsafe {
            self.vulkan_ctx
                .device
                .reset_fences(&[current_frame.in_flight_fence])
                .expect("Erro ao resetar a fence");
            self.vulkan_ctx
                .device
                .reset_command_buffer(
                    current_frame.command_buffer,
                    vk::CommandBufferResetFlags::from_raw(0),
                )
                .expect("Erro ao resetar o command_buffer");
        }

        current_frame.record_command_buffer(|command_buffer| {
            self.ping_pong_state = !self.ping_pong_state;
            let (current_img, history_img) = if self.ping_pong_state {
                (&self.storage_image_ping, &self.storage_image_pong)
            } else {
                (&self.storage_image_pong, &self.storage_image_ping)
            };

            self.first_compute_pass.record_command_buffer(
                &self.push_descriptor_loader,
                &command_buffer,
                current_img,
                history_img,
                scene,
                self.render_width,
                self.render_height,
            );
            self.last_compute_pass.record_command_buffer(
                &self.push_descriptor_loader,
                &command_buffer,
                current_img,
                scene,
                &self.swapchain_ctx.images[image_index as usize],
                &self.swapchain_ctx.image_views[image_index as usize],
                self.target_width,
                self.target_height,
            );

            self.gui_pass.record_command_buffer(
                &command_buffer,
                &self.swapchain_ctx.image_views[image_index as usize],
                self.target_width,
                self.target_height,
            );

            let barrier_present = vk::ImageMemoryBarrier2::default()
                .src_stage_mask(vk::PipelineStageFlags2::COLOR_ATTACHMENT_OUTPUT)
                .src_access_mask(vk::AccessFlags2::COLOR_ATTACHMENT_WRITE)
                .dst_stage_mask(vk::PipelineStageFlags2::NONE)
                .dst_access_mask(vk::AccessFlags2::NONE)
                .old_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
                .new_layout(vk::ImageLayout::PRESENT_SRC_KHR)
                .image(self.swapchain_ctx.images[image_index as usize])
                .subresource_range(vk::ImageSubresourceRange {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    level_count: 1,
                    layer_count: 1,
                    ..Default::default()
                });
            let dep_info_post = vk::DependencyInfo::default()
                .image_memory_barriers(std::slice::from_ref(&barrier_present));

            unsafe {
                self.vulkan_ctx
                    .device
                    .cmd_pipeline_barrier2(command_buffer, &dep_info_post);
            }
        });

        let wait_stages = [vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT];
        let wait_semaphores = [current_frame.image_available_semaphore];
        let signal_semaphores = [self.swapchain_semaphores[image_index as usize]];
        let command_buffers = [current_frame.command_buffer];

        let submit_info = vk::SubmitInfo::default()
            .wait_dst_stage_mask(&wait_stages)
            .wait_semaphores(&wait_semaphores)
            .signal_semaphores(&signal_semaphores)
            .command_buffers(&command_buffers);

        unsafe {
            self.vulkan_ctx
                .device
                .queue_submit(
                    self.vulkan_ctx.graphic_queue.queue,
                    &[submit_info],
                    current_frame.in_flight_fence,
                )
                .expect("Falha ao submit no command_buffer");
        }

        let swapchains = [self.swapchain_ctx.swapchain];
        let image_indexes = [image_index];
        let present_info = vk::PresentInfoKHR::default()
            .wait_semaphores(&signal_semaphores)
            .swapchains(&swapchains)
            .image_indices(&image_indexes);

        let result = unsafe {
            self.swapchain_ctx
                .loader
                .queue_present(self.vulkan_ctx.present_queue.queue, &present_info)
        };

        let is_resize = match result {
            Ok(is_sub_optimal) => is_sub_optimal,
            Err(vk::Result::ERROR_OUT_OF_DATE_KHR) | Err(vk::Result::SUBOPTIMAL_KHR) => true,
            Err(e) => panic!("Erro ao present queue: {:?}", e),
        };

        if is_resize || self.is_framebuffer_resized {
            self.is_framebuffer_resized = false;
            self.recreate_swapchain();
        }

        self.frame_index = (self.frame_index + 1) % constants::MAX_FRAMES_INFLIGHT;
        // TODO: Mover para local correto
        self.camera_moved_this_frame = false;
        scene.light_moved_this_frame = false;
    }

    fn recreate_swapchain(&mut self) {
        let width = self.target_width;
        let height = self.target_height;
        let r_width = self.render_width;
        let r_height = self.render_height;
        if width == 0 || height == 0 || r_width == 0 || r_height == 0 {
            return;
        }

        unsafe {
            self.vulkan_ctx
                .device
                .device_wait_idle()
                .expect("Erro ao esperar o device");
        }

        self.swapchain_ctx.destroy();
        self.storage_image_ping.destroy();
        self.storage_image_pong.destroy();

        let new_swapchain_ctx =
            swapchain::SwapchainContext::new(self.vulkan_ctx.clone(), width, height)
                .expect("Erro ao criar nova swapchain");

        self.swapchain_ctx = new_swapchain_ctx;

        self.storage_image_ping = resources::image::Texture::new(
            self.vulkan_ctx.clone(),
            r_width,
            r_height,
            vk::Format::R16G16B16A16_SFLOAT,
            "ping tex",
        )
        .expect("Erro ao criar nova imagem ping");

        self.vulkan_ctx.execute_one_time_cmd(|command_buffer| {
            let barrier = vk::ImageMemoryBarrier2::default()
                .src_stage_mask(vk::PipelineStageFlags2::TOP_OF_PIPE)
                .src_access_mask(vk::AccessFlags2::NONE)
                .old_layout(vk::ImageLayout::UNDEFINED)
                .dst_stage_mask(vk::PipelineStageFlags2::COMPUTE_SHADER)
                .dst_access_mask(vk::AccessFlags2::SHADER_READ | vk::AccessFlags2::SHADER_WRITE)
                .new_layout(vk::ImageLayout::GENERAL)
                .image(self.storage_image_ping.image) 
                .subresource_range(vk::ImageSubresourceRange {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    base_mip_level: 0,
                    level_count: 1,
                    base_array_layer: 0,
                    layer_count: 1,
                });

            let dependency_info = vk::DependencyInfo::default()
                .image_memory_barriers(std::slice::from_ref(&barrier));

            unsafe {
                self.vulkan_ctx.device.cmd_pipeline_barrier2(command_buffer, &dependency_info);
            }
        });



        self.storage_image_pong = resources::image::Texture::new(
            self.vulkan_ctx.clone(),
            r_width,
            r_height,
            vk::Format::R16G16B16A16_SFLOAT,
            "pong tex",
        )
        .expect("Erro ao criar nova imagem pong");

        self.vulkan_ctx.execute_one_time_cmd(|command_buffer| {
            let barrier = vk::ImageMemoryBarrier2::default()
                .src_stage_mask(vk::PipelineStageFlags2::TOP_OF_PIPE)
                .src_access_mask(vk::AccessFlags2::NONE)
                .old_layout(vk::ImageLayout::UNDEFINED)
                .dst_stage_mask(vk::PipelineStageFlags2::COMPUTE_SHADER)
                .dst_access_mask(vk::AccessFlags2::SHADER_READ | vk::AccessFlags2::SHADER_WRITE)
                .new_layout(vk::ImageLayout::GENERAL)
                .image(self.storage_image_pong.image) 
                .subresource_range(vk::ImageSubresourceRange {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    base_mip_level: 0,
                    level_count: 1,
                    base_array_layer: 0,
                    layer_count: 1,
                });

            let dependency_info = vk::DependencyInfo::default()
                .image_memory_barriers(std::slice::from_ref(&barrier));

            unsafe {
                self.vulkan_ctx.device.cmd_pipeline_barrier2(command_buffer, &dependency_info);
            }
        });

        self.swapchain_semaphores.iter().for_each(|s| unsafe {
            self.vulkan_ctx.device.destroy_semaphore(*s, None);
        });

        self.swapchain_semaphores =
            create_swapchain_semaphores(&self.vulkan_ctx, self.swapchain_ctx.images.len())
                .expect("Erro ao recriar semaphores para a swapchain");
        // self.swapchain_semaphores = new_swapchain_semaphores;

        self.frames.iter_mut().for_each(|frame_data| {
            frame_data.recreate_sync_objs();
        });

        self.is_framebuffer_resized = false;
        self.camera_moved_this_frame = true;
    }

    pub fn resize(&mut self, new_width: u32, new_height: u32) {
        self.target_width = new_width;
        self.target_height = new_height;
        if !self.lock_render_resolution {
            self.render_width = new_width;
            self.render_height = new_height;
        }
        self.is_framebuffer_resized = true;
    }

    pub fn set_render_resolution(&mut self, width: u32, height: u32, lock: bool) {
        self.render_width = width;
        self.render_height = height;
        self.lock_render_resolution = lock;
        self.is_framebuffer_resized = true;
        self.camera_moved_this_frame = true;
    }

    pub fn destroy(&mut self) {
        if !self.already_destroyed {
            unsafe {
                self.vulkan_ctx.device.device_wait_idle().unwrap();
            }
            self.swapchain_semaphores.iter().for_each(|s| unsafe {
                self.vulkan_ctx.device.destroy_semaphore(*s, None);
            });
            self.already_destroyed = true;
        }
    }

    pub fn update_ui<F>(&mut self, window: &winit::window::Window, run_ui: F)
    where
        F: FnOnce(&egui::Context),
    {
        let raw_input = self.gui_pass.egui_winit.take_egui_input(window);
        self.gui_pass.egui_ctx.begin_pass(raw_input);

        run_ui(&self.gui_pass.egui_ctx);

        let full_output = self.gui_pass.egui_ctx.end_pass();
        
        self.gui_pass
            .egui_winit
            .handle_platform_output(window, full_output.platform_output);

        let clipped_primitives = self
            .gui_pass
            .egui_ctx
            .tessellate(full_output.shapes, self.gui_pass.egui_ctx.pixels_per_point());

        self.gui_pass.current_ui_primitives = Some(clipped_primitives);
        self.gui_pass.append_textures_delta(full_output.textures_delta);
    }

    pub fn process_window_event(
        &mut self,
        window: &winit::window::Window,
        event: &winit::event::WindowEvent,
    ) -> bool {
        let response = self.gui_pass.egui_winit.on_window_event(window, event);
        response.consumed
    }

    pub fn save_screenshot_png(&self, scene: &crate::scene::Scene) -> anyhow::Result<String> {
        let width = self.render_width;
        let height = self.render_height;
        if width == 0 || height == 0 {
            anyhow::bail!("Dimensões inválidas para captura de tela");
        }

        unsafe {
            self.vulkan_ctx.device.device_wait_idle()?;
        }

        let current_img = if self.ping_pong_state {
            &self.storage_image_ping
        } else {
            &self.storage_image_pong
        };

        let byte_size = (width as u64) * (height as u64) * 8; // R16G16B16A16_SFLOAT = 8 bytes/pixel
        let readback_buf = resources::buffer::Buffer::new(
            self.vulkan_ctx.clone(),
            byte_size,
            vk::BufferUsageFlags::TRANSFER_DST,
            gpu_allocator::MemoryLocation::GpuToCpu,
            "screenshot readback buffer",
        )?;

        self.vulkan_ctx.execute_one_time_cmd(|cmd| {
            let region = vk::BufferImageCopy::default()
                .buffer_offset(0)
                .buffer_row_length(0)
                .buffer_image_height(0)
                .image_subresource(vk::ImageSubresourceLayers {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    mip_level: 0,
                    base_array_layer: 0,
                    layer_count: 1,
                })
                .image_offset(vk::Offset3D { x: 0, y: 0, z: 0 })
                .image_extent(vk::Extent3D {
                    width,
                    height,
                    depth: 1,
                });

            unsafe {
                self.vulkan_ctx.device.cmd_copy_image_to_buffer(
                    cmd,
                    current_img.image,
                    vk::ImageLayout::GENERAL,
                    readback_buf.handler,
                    std::slice::from_ref(&region),
                );
            }
        });

        let mapped_ptr = readback_buf
            .allocation
            .as_ref()
            .and_then(|a| a.mapped_ptr())
            .ok_or_else(|| anyhow::anyhow!("Falha ao mapear buffer de screenshot"))?;

        let raw_u16 = unsafe {
            std::slice::from_raw_parts(
                mapped_ptr.as_ptr() as *const u16,
                (width as usize) * (height as usize) * 4,
            )
        };

        let use_tonemap = (scene.render_flags & crate::scene::flags::TONE_MAPPING) != 0;
        let use_gamma = (scene.render_flags & crate::scene::flags::GAMMA_CORRECTION) != 0;
        let exposure = scene.post_exposure;
        let contrast = scene.post_contrast;
        let inv_gamma = 1.0 / scene.post_gamma.max(0.01);

        let mut rgb_bytes = Vec::with_capacity((width as usize) * (height as usize) * 3);
        for px in raw_u16.chunks_exact(4) {
            let mut r = f16_to_f32(px[0]).max(0.0);
            let mut g = f16_to_f32(px[1]).max(0.0);
            let mut b = f16_to_f32(px[2]).max(0.0);

            if scene.debug_mode == 0 {
                if use_tonemap {
                    r *= exposure;
                    g *= exposure;
                    b *= exposure;
                    r = aces_film(r).powf(contrast).clamp(0.0, 1.0);
                    g = aces_film(g).powf(contrast).clamp(0.0, 1.0);
                    b = aces_film(b).powf(contrast).clamp(0.0, 1.0);
                } else {
                    r = (r * exposure * 2.4).clamp(0.0, 1.0);
                    g = (g * exposure * 2.4).clamp(0.0, 1.0);
                    b = (b * exposure * 2.4).clamp(0.0, 1.0);
                }

                if use_gamma {
                    r = r.powf(inv_gamma);
                    g = g.powf(inv_gamma);
                    b = b.powf(inv_gamma);
                }
            } else {
                r = r.clamp(0.0, 1.0);
                g = g.clamp(0.0, 1.0);
                b = b.clamp(0.0, 1.0);
            }

            rgb_bytes.push((r.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
            rgb_bytes.push((g.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
            rgb_bytes.push((b.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
        }

        drop(readback_buf);

        std::fs::create_dir_all("screenshots")?;
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let filename = format!(
            "screenshots/tcc_etapa{:02}_modo{}_lod{}_{}x{}_{}spp_{}.png",
            scene.active_preset,
            scene.debug_mode,
            scene.max_octree_depth,
            width,
            height,
            scene.camera.frame_counting,
            ts % 100000
        );

        write_rgb_png(&filename, width, height, &rgb_bytes)?;
        tracing::info!(
            "[Screenshot Salvo] {} ({}x{}, {} samples acumulados)",
            filename,
            width,
            height,
            scene.camera.frame_counting
        );
        Ok(filename)
    }
}

fn f16_to_f32(h: u16) -> f32 {
    let sign = ((h >> 15) & 1) as u32;
    let exp = ((h >> 10) & 0x1F) as u32;
    let mant = (h & 0x03FF) as u32;

    let bits = if exp == 0 {
        if mant == 0 {
            sign << 31
        } else {
            let mut m = mant;
            let mut e = 127u32 - 14u32;
            while (m & 0x0400) == 0 {
                m <<= 1;
                e -= 1;
            }
            m &= 0x03FF;
            (sign << 31) | (e << 23) | (m << 13)
        }
    } else if exp == 31 {
        (sign << 31) | (0xFF << 23) | (mant << 13)
    } else {
        let e = exp + (127 - 15);
        (sign << 31) | (e << 23) | (mant << 13)
    };
    f32::from_bits(bits)
}

fn aces_film(x: f32) -> f32 {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    ((x * (a * x + b)) / (x * (c * x + d) + e)).clamp(0.0, 1.0)
}

fn write_rgb_png(path: &str, width: u32, height: u32, rgb: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut out = Vec::new();
    // PNG signature
    out.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);

    let write_chunk = |buf: &mut Vec<u8>, chunk_type: &[u8; 4], data: &[u8]| {
        buf.extend_from_slice(&(data.len() as u32).to_be_bytes());
        buf.extend_from_slice(chunk_type);
        buf.extend_from_slice(data);
        let mut crc = 0xFFFF_FFFFu32;
        for &b in chunk_type.iter().chain(data.iter()) {
            crc ^= b as u32;
            for _ in 0..8 {
                crc = if (crc & 1) != 0 {
                    (crc >> 1) ^ 0xEDB8_8320
                } else {
                    crc >> 1
                };
            }
        }
        buf.extend_from_slice(&(!crc).to_be_bytes());
    };

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]); // 8-bit RGB
    write_chunk(&mut out, b"IHDR", &ihdr);

    // Prepare raw scanlines with filter byte 0 per row
    let row_bytes = (width as usize) * 3;
    let mut raw_scanlines = Vec::with_capacity((row_bytes + 1) * (height as usize));
    for row in rgb.chunks_exact(row_bytes) {
        raw_scanlines.push(0u8);
        raw_scanlines.extend_from_slice(row);
    }

    // Wrap in zlib uncompressed deflate blocks
    let mut zlib = Vec::with_capacity(raw_scanlines.len() + (raw_scanlines.len() / 65535 + 1) * 5 + 6);
    zlib.extend_from_slice(&[0x78, 0x01]);
    let chunks: Vec<&[u8]> = raw_scanlines.chunks(65535).collect();
    for (i, blk) in chunks.iter().enumerate() {
        let is_last = if i + 1 == chunks.len() { 1u8 } else { 0u8 };
        zlib.push(is_last);
        let len = blk.len() as u16;
        zlib.extend_from_slice(&len.to_le_bytes());
        zlib.extend_from_slice(&(!len).to_le_bytes());
        zlib.extend_from_slice(blk);
    }
    let mut s1 = 1u32;
    let mut s2 = 0u32;
    for &b in &raw_scanlines {
        s1 = (s1 + b as u32) % 65521;
        s2 = (s2 + s1) % 65521;
    }
    let adler = (s2 << 16) | s1;
    zlib.extend_from_slice(&adler.to_be_bytes());

    write_chunk(&mut out, b"IDAT", &zlib);
    write_chunk(&mut out, b"IEND", &[]);

    let mut file = std::fs::File::create(path)?;
    file.write_all(&out)
}

impl Drop for Renderer {
    fn drop(&mut self) {
        debug!(target: "drop", "Iniciando Drop Renderer");
        self.destroy();
        debug!(target: "drop", "Finalizando Drop Renderer");
    }
}

fn create_swapchain_semaphores(
    vk_ctx: &context::VulkanContext,
    size: usize,
) -> anyhow::Result<Vec<vk::Semaphore>> {
    let mut swapchain_semaphores = Vec::new();

    for i in 0..size {
        let create_info = vk::SemaphoreCreateInfo::default();
        let semaphore = unsafe { vk_ctx.device.create_semaphore(&create_info, None)? };
        vk_ctx.set_debug_name(semaphore, format!("Swapchain Semaphore {}", i).as_str());
        swapchain_semaphores.push(semaphore);
    }
    Ok(swapchain_semaphores)
}
