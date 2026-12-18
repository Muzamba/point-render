use crate::context;
use ash::vk;
use std::sync;

pub struct GuiPass {
    pub egui_ctx: egui::Context,
    pub egui_winit: egui_winit::State,
    pub egui_renderer: egui_ash_renderer::Renderer,
    pub current_ui_primitives: Option<Vec<egui::ClippedPrimitive>>,
    pub textures_delta: Option<egui::TexturesDelta>,

    vulkan_ctx: sync::Arc<context::VulkanContext>,
    allocator: sync::Arc<sync::Mutex<gpu_allocator::vulkan::Allocator>>,
}

impl GuiPass {
    pub fn new(
        vulkan_ctx: sync::Arc<context::VulkanContext>,
        allocator: sync::Arc<sync::Mutex<gpu_allocator::vulkan::Allocator>>,
        window: &winit::window::Window,
        ppi: f32,
        swapchain_format: vk::Format,
    ) -> anyhow::Result<Self> {
        let egui_ctx = egui::Context::default();

        let viewport_id = egui::ViewportId::ROOT;
        let native_pixel_per_point = Some(ppi);

        let egui_winit = egui_winit::State::new(
            egui_ctx.clone(),
            viewport_id,
            window,
            native_pixel_per_point,
            None,
            None,
        );

        let dynamic_rendering = egui_ash_renderer::DynamicRendering {
            color_attachment_format: swapchain_format,
            depth_attachment_format: None,
        };
        let options = egui_ash_renderer::Options {
            in_flight_frames: crate::constants::MAX_FRAMES_INFLIGHT,
            ..Default::default()
        };

        let egui_renderer = egui_ash_renderer::Renderer::with_gpu_allocator(
            allocator.clone(),
            vulkan_ctx.device.clone(),
            dynamic_rendering,
            options,
        )?;

        Ok(Self {
            egui_ctx,
            egui_winit,
            egui_renderer,
            current_ui_primitives: None,
            textures_delta: None,

            vulkan_ctx,
            allocator,
        })
    }

    pub fn append_textures_delta(&mut self, mut new_delta: egui::TexturesDelta) {
        if let Some(existing) = &mut self.textures_delta {
            existing.set.append(&mut new_delta.set);
            existing.free.append(&mut new_delta.free);
        } else {
            self.textures_delta = Some(new_delta);
        }
    }

    pub fn record_command_buffer(
        &mut self,
        command_buffer: &vk::CommandBuffer,
        swapchain_image_view: &vk::ImageView,
        width: u32,
        height: u32,
    ) {
        if let (Some(primitives), Some(textures_delta)) = (
            self.current_ui_primitives.as_ref(),
            self.textures_delta.take(),
        ) {
            self.egui_renderer
                .set_textures(
                    self.vulkan_ctx.graphic_queue.queue,
                    self.vulkan_ctx.immediate_command_pool,
                    &textures_delta.set,
                )
                .expect("Failed to set egui textures");

            let color_attachment_info = vk::RenderingAttachmentInfo::default()
                .image_view(*swapchain_image_view)
                .image_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
                .load_op(vk::AttachmentLoadOp::LOAD)
                .store_op(vk::AttachmentStoreOp::STORE);

            let rendering_info = vk::RenderingInfo::default()
                .render_area(vk::Rect2D {
                    offset: vk::Offset2D { x: 0, y: 0 },
                    extent: vk::Extent2D { width, height },
                })
                .layer_count(1)
                .color_attachments(std::slice::from_ref(&color_attachment_info));

            unsafe {
                self.vulkan_ctx
                    .device
                    .cmd_begin_rendering(*command_buffer, &rendering_info);
            }

            self.egui_renderer
                .cmd_draw(
                    *command_buffer,
                    vk::Extent2D { width, height },
                    self.egui_ctx.pixels_per_point(),
                    primitives,
                )
                .expect("Failed to record egui command buffer");

            unsafe {
                self.vulkan_ctx.device.cmd_end_rendering(*command_buffer);
            }

            self.egui_renderer
                .free_textures(&textures_delta.free)
                .expect("Failed to free egui textures");
        }
    }

    pub fn destroy(&mut self) {
        // egui_renderer automatically destroyed by Drop
    }
}
