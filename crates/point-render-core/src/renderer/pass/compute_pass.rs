use crate::{context, scene::camera};
use ash::vk;
use std::sync;

use anyhow::Context;

use tracing::debug;

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct PostProcessUniforms {
    pub exposure: f32,
    pub contrast: f32,
    pub gamma: f32,
    pub render_flags: u32,
    pub debug_mode: u32,
}

pub struct ComputePass_RT {
    pipelines: Vec<vk::Pipeline>,
    layout: vk::PipelineLayout,
    descriptor_set_layout: Option<vk::DescriptorSetLayout>,
    // dynamic_descriptor_set_layout: Option<vk::DescriptorSetLayout>,
    vulkan_ctx: sync::Arc<context::VulkanContext>,
    already_destroyed: bool,
}

impl ComputePass_RT {
    pub fn new(vulkan_ctx: sync::Arc<context::VulkanContext>) -> anyhow::Result<Self> {
        let dsl = create_compute_descriptor_set_layout_rt(&vulkan_ctx.device)?;
        vulkan_ctx.set_debug_name(dsl, "RT dsl");
        // vulkan_ctx.set_debug_name(dynamic_dsl, "RT dynamic descriptor set layout");
        let (pipeline_layout, compute_pipelines) =
            compute_pipeline_all_rt(&vulkan_ctx.device, &dsl)?;

        Ok(Self {
            pipelines: compute_pipelines,
            layout: pipeline_layout,
            descriptor_set_layout: Some(dsl),
            // dynamic_descriptor_set_layout: Some(dynamic_dsl),
            vulkan_ctx,
            already_destroyed: false,
        })
    }
    pub fn record_command_buffer(
        &self,
        push_descriptor_loader: &ash::khr::push_descriptor::Device,
        command_buffer: &vk::CommandBuffer,
        dst_tex: &crate::resources::image::Texture,
        history_tex: &crate::resources::image::Texture,
        scene: &crate::scene::Scene,
        width: u32,
        height: u32,
    ) {
        let barrier_to_compute = vk::ImageMemoryBarrier2::default()
            .src_stage_mask(vk::PipelineStageFlags2::TOP_OF_PIPE)
            .src_access_mask(vk::AccessFlags2::NONE)
            .old_layout(vk::ImageLayout::GENERAL)
            .dst_stage_mask(vk::PipelineStageFlags2::COMPUTE_SHADER)
            .dst_access_mask(vk::AccessFlags2::SHADER_READ | vk::AccessFlags2::SHADER_WRITE)
            .new_layout(vk::ImageLayout::GENERAL)
            .image(dst_tex.image)
            .subresource_range(vk::ImageSubresourceRange {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                base_mip_level: 0,
                level_count: 1,
                base_array_layer: 0,
                layer_count: 1,
            })
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED);

        let dependency_info = vk::DependencyInfo::default()
            .image_memory_barriers(std::slice::from_ref(&barrier_to_compute));

        unsafe {
            // Talvez precise passar o loaader do synchronization2 que esta em renderer
            self.vulkan_ctx
                .device
                .cmd_pipeline_barrier2(*command_buffer, &dependency_info);
        }

        unsafe {
            self.vulkan_ctx.device.cmd_bind_pipeline(
                *command_buffer,
                vk::PipelineBindPoint::COMPUTE,
                self.pipelines[0],
            );
        }

        // Push Descripotors
        let point_buffer_nodes_info = vk::DescriptorBufferInfo::default()
            .buffer(scene.point_cloud.buffer_nodes.handler)
            .offset(0)
            .range(scene.point_cloud.buffer_nodes.size);
        let point_buffer_points_info = vk::DescriptorBufferInfo::default()
            .buffer(scene.point_cloud.buffer_points.handler)
            .offset(0)
            .range(scene.point_cloud.buffer_points.size);
        let storage_image_info = vk::DescriptorImageInfo::default()
            .image_layout(vk::ImageLayout::GENERAL)
            .image_view(dst_tex.view)
            .sampler(vk::Sampler::null());
        let history_image_info = vk::DescriptorImageInfo::default()
            .image_layout(vk::ImageLayout::GENERAL)
            .image_view(history_tex.view)
            .sampler(vk::Sampler::null());
        let lights_buffer_info = vk::DescriptorBufferInfo::default()
            .buffer(scene.lights_buffer.handler)
            .offset(0)
            .range(scene.lights_buffer.size);
        let meta_buffer_info = vk::DescriptorBufferInfo::default()
            .buffer(scene.point_cloud.buffer_metas.handler)
            .offset(0)
            .range(scene.point_cloud.buffer_metas.size);

        let descriptor_writes = [
            vk::WriteDescriptorSet::default()
                .dst_binding(3)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .buffer_info(std::slice::from_ref(&lights_buffer_info)),
            vk::WriteDescriptorSet::default()
                .dst_binding(2)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .buffer_info(std::slice::from_ref(&point_buffer_points_info)),
            vk::WriteDescriptorSet::default()
                .dst_binding(1)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .buffer_info(std::slice::from_ref(&point_buffer_nodes_info)),
            vk::WriteDescriptorSet::default()
                .dst_binding(0)
                .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
                .image_info(std::slice::from_ref(&storage_image_info)),
            vk::WriteDescriptorSet::default()
                .dst_binding(4)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .buffer_info(std::slice::from_ref(&meta_buffer_info)),
            vk::WriteDescriptorSet::default()
                .dst_binding(5)
                .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
                .image_info(std::slice::from_ref(&history_image_info)),
        ];
        unsafe {
            push_descriptor_loader.cmd_push_descriptor_set(
                *command_buffer,
                vk::PipelineBindPoint::COMPUTE,
                self.layout,
                0,
                &descriptor_writes,
            );
        }

        // Push Constants
        // let push_constants = [3_u32];
        // let push_ptr = push_constants.as_ptr() as *const u8;

        let push_constants = scene.camera.get_matrices_with_settings(
            width as f32 / height as f32,
            scene.light_moved_this_frame,
            scene.render_flags,
            scene.debug_mode,
            scene.max_octree_depth,
            scene.max_bounces,
        );
        unsafe {
            self.vulkan_ctx.device.cmd_push_constants(
                *command_buffer,
                self.layout,
                vk::ShaderStageFlags::COMPUTE,
                0,
                bytemuck::bytes_of(&push_constants),
            );
        }

        // Dispatch
        // let width = 800_u32;
        // let height = 600_u32;

        let group_x = (width as f32 / 8.0_f32).ceil() as u32;
        let group_y = (height as f32 / 8.0_f32).ceil() as u32;
        unsafe {
            self.vulkan_ctx
                .device
                .cmd_dispatch(*command_buffer, group_x, group_y, 1_u32);
        }
    }

    pub fn destroy(&mut self) {
        if !self.already_destroyed {
            self.pipelines.iter().for_each(|pipeline| unsafe {
                self.vulkan_ctx.device.destroy_pipeline(*pipeline, None);
            });

            unsafe {
                self.vulkan_ctx
                    .device
                    .destroy_pipeline_layout(self.layout, None);
                if let Some(dsl) = self.descriptor_set_layout.take() {
                    self.vulkan_ctx
                        .device
                        .destroy_descriptor_set_layout(dsl, None);
                }
            }
            self.already_destroyed = true;
        }
    }
}

impl Drop for ComputePass_RT {
    fn drop(&mut self) {
        debug!(target: "drop", "Iniciando Drop ComputePass_RT");
        self.destroy();
        debug!(target: "drop", "Finalizando Drop ComputePass_RT");
    }
}

// impl Pass for ComputePass_RT {
//     fn destroy(&self) {}
// }

pub struct ComputePass_TM {
    pipelines: Vec<vk::Pipeline>,
    layout: vk::PipelineLayout,
    static_descriptor_set_layout: Option<vk::DescriptorSetLayout>,
    dynamic_descriptor_set_layout: Option<vk::DescriptorSetLayout>,
    vulkan_ctx: sync::Arc<context::VulkanContext>,
    already_destroyed: bool,
}

impl ComputePass_TM {
    pub fn new(vulkan_ctx: sync::Arc<context::VulkanContext>) -> anyhow::Result<Self> {
        let static_dsl = create_compute_descriptor_set_layout_tm(&vulkan_ctx.device)?;
        let (pipeline_layout, compute_pipelines) =
            compute_pipeline_all_tm(&vulkan_ctx.device, &static_dsl)?;

        Ok(Self {
            pipelines: compute_pipelines,
            layout: pipeline_layout,
            static_descriptor_set_layout: Some(static_dsl),
            dynamic_descriptor_set_layout: None,
            vulkan_ctx,
            already_destroyed: false,
        })
    }

    pub fn record_command_buffer(
        &self,
        push_descriptor_loader: &ash::khr::push_descriptor::Device,
        command_buffer: &vk::CommandBuffer,
        dst_tex: &crate::resources::image::Texture,
        scene: &crate::scene::Scene,
        swapchain_image: &vk::Image,
        swapchain_view: &vk::ImageView,
        width: u32,
        height: u32,
    ) {
        // Barreita da HDR
        let barrier_to_compute = vk::ImageMemoryBarrier2::default()
            .src_stage_mask(vk::PipelineStageFlags2::COMPUTE_SHADER)
            .src_access_mask(vk::AccessFlags2::SHADER_WRITE)
            .old_layout(vk::ImageLayout::GENERAL)
            .dst_stage_mask(vk::PipelineStageFlags2::COMPUTE_SHADER)
            .dst_access_mask(vk::AccessFlags2::SHADER_READ)
            .new_layout(vk::ImageLayout::GENERAL)
            .image(dst_tex.image)
            .subresource_range(vk::ImageSubresourceRange {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                base_mip_level: 0,
                level_count: 1,
                base_array_layer: 0,
                layer_count: 1,
            })
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED);

        // Barreira da swapchain
        let barrier_swap_image = vk::ImageMemoryBarrier2::default()
            .src_stage_mask(vk::PipelineStageFlags2::TOP_OF_PIPE)
            .src_access_mask(vk::AccessFlags2::NONE)
            .dst_stage_mask(vk::PipelineStageFlags2::COMPUTE_SHADER)
            .dst_access_mask(vk::AccessFlags2::SHADER_WRITE)
            .old_layout(vk::ImageLayout::UNDEFINED)
            .new_layout(vk::ImageLayout::GENERAL)
            .image(*swapchain_image)
            .subresource_range(vk::ImageSubresourceRange {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                level_count: 1,
                layer_count: 1,
                ..Default::default()
            });

        let barriers = [barrier_to_compute, barrier_swap_image];
        let dependency_info = vk::DependencyInfo::default().image_memory_barriers(&barriers);

        unsafe {
            // Talvez precise passar o loaader do synchronization2 que esta em renderer
            self.vulkan_ctx
                .device
                .cmd_pipeline_barrier2(*command_buffer, &dependency_info);
        }

        unsafe {
            self.vulkan_ctx.device.cmd_bind_pipeline(
                *command_buffer,
                vk::PipelineBindPoint::COMPUTE,
                self.pipelines[0],
            );
        }

        // Push Descripotors
        // let point_dst_image_info = vk::DescriptorBufferInfo::default()
        //     .buffer(scene.point_cloud.buffer.handler)
        //     .offset(0)
        //     .range(vk::WHOLE_SIZE);
        let dst_image_write = vk::DescriptorImageInfo::default()
            .image_layout(vk::ImageLayout::GENERAL)
            .image_view(dst_tex.view)
            .sampler(vk::Sampler::null());
        let swap_image_info = vk::DescriptorImageInfo::default()
            .image_layout(vk::ImageLayout::GENERAL)
            .image_view(*swapchain_view)
            .sampler(vk::Sampler::null());

        let descriptor_writes = [
            vk::WriteDescriptorSet::default()
                .dst_binding(0)
                .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
                .image_info(std::slice::from_ref(&dst_image_write)),
            vk::WriteDescriptorSet::default()
                .dst_binding(1)
                .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
                .image_info(std::slice::from_ref(&swap_image_info)),
        ];
        unsafe {
            push_descriptor_loader.cmd_push_descriptor_set(
                *command_buffer,
                vk::PipelineBindPoint::COMPUTE,
                self.layout,
                0,
                &descriptor_writes,
            );
        }

        // Push Constants
        let push_constants = [PostProcessUniforms {
            exposure: scene.post_exposure,
            contrast: scene.post_contrast,
            gamma: scene.post_gamma,
            render_flags: scene.render_flags,
            debug_mode: scene.debug_mode,
        }];
        let push_ptr = push_constants.as_ptr() as *const u8;
        
        unsafe {
            self.vulkan_ctx.device.cmd_push_constants(
                *command_buffer,
                self.layout,
                vk::ShaderStageFlags::COMPUTE,
                0,
                std::slice::from_raw_parts(
                    push_ptr,
                    std::mem::size_of::<PostProcessUniforms>(),
                ),
            );
        }

        // Dispatch
        // let width = 800_u32;
        // let height = 600_u32;

        let group_x = (width as f32 / 8.0_f32).ceil() as u32;
        let group_y = (height as f32 / 8.0_f32).ceil() as u32;
        unsafe {
            self.vulkan_ctx
                .device
                .cmd_dispatch(*command_buffer, group_x, group_y, 1_u32);
        }

        let barrier_present = vk::ImageMemoryBarrier2::default()
            .src_stage_mask(vk::PipelineStageFlags2::COMPUTE_SHADER)
            .src_access_mask(vk::AccessFlags2::SHADER_WRITE)
            .dst_stage_mask(vk::PipelineStageFlags2::NONE)
            .dst_access_mask(vk::AccessFlags2::NONE)
            .old_layout(vk::ImageLayout::GENERAL)
            .new_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
            .image(*swapchain_image)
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
                .cmd_pipeline_barrier2(*command_buffer, &dep_info_post);
        }
    }

    pub fn destroy(&mut self) {
        if !self.already_destroyed {
            self.pipelines.iter().for_each(|pipeline| unsafe {
                self.vulkan_ctx.device.destroy_pipeline(*pipeline, None);
            });

            unsafe {
                self.vulkan_ctx
                    .device
                    .destroy_pipeline_layout(self.layout, None);
                if let Some(dsl) = self.static_descriptor_set_layout.take() {
                    self.vulkan_ctx
                        .device
                        .destroy_descriptor_set_layout(dsl, None);
                }
                if let Some(dsl) = self.dynamic_descriptor_set_layout.take() {
                    self.vulkan_ctx
                        .device
                        .destroy_descriptor_set_layout(dsl, None);
                }
            }
            self.already_destroyed = true;
        }
    }
}

impl Drop for ComputePass_TM {
    fn drop(&mut self) {
        debug!(target: "drop", "Iniciando Drop ComputePass_TM");
        self.destroy();
        debug!(target: "drop", "Finalizando Drop ComputePass_TM");
    }
}

fn create_compute_descriptor_set_layout_rt(
    device: &ash::Device,
) -> anyhow::Result<vk::DescriptorSetLayout> {
    let image_binding = vk::DescriptorSetLayoutBinding::default()
        .binding(0)
        .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
        .descriptor_count(1)
        .stage_flags(vk::ShaderStageFlags::COMPUTE);

    let buffer_binding_one = vk::DescriptorSetLayoutBinding::default()
        .binding(1)
        .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
        .descriptor_count(1)
        .stage_flags(vk::ShaderStageFlags::COMPUTE);

    let buffer_binding_two = vk::DescriptorSetLayoutBinding::default()
        .binding(2)
        .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
        .descriptor_count(1)
        .stage_flags(vk::ShaderStageFlags::COMPUTE);

    let buffer_binding_three = vk::DescriptorSetLayoutBinding::default()
        .binding(3)
        .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
        .descriptor_count(1)
        .stage_flags(vk::ShaderStageFlags::COMPUTE);

    let buffer_binding_four = vk::DescriptorSetLayoutBinding::default()
        .binding(4)
        .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
        .descriptor_count(1)
        .stage_flags(vk::ShaderStageFlags::COMPUTE);

    let image_binding_history = vk::DescriptorSetLayoutBinding::default()
        .binding(5)
        .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
        .descriptor_count(1)
        .stage_flags(vk::ShaderStageFlags::COMPUTE);

    let bindings = [
        image_binding,
        buffer_binding_one,
        buffer_binding_two,
        buffer_binding_three,
        buffer_binding_four,
        image_binding_history,
    ];

    let layout_info = vk::DescriptorSetLayoutCreateInfo::default()
        .bindings(&bindings)
        .flags(vk::DescriptorSetLayoutCreateFlags::PUSH_DESCRIPTOR_KHR);

    let descriptor_set_layout = unsafe {
        device
            .create_descriptor_set_layout(&layout_info, None)
            .context("Erro ao criar o descriptor set layout do compute shader")?
    };

    // let dynamic_bindings = [image_binding];
    //
    // let dynamic_layout_info = vk::DescriptorSetLayoutCreateInfo::default()
    //     .bindings(&dynamic_bindings)
    //     .flags(vk::DescriptorSetLayoutCreateFlags::PUSH_DESCRIPTOR_KHR);
    //
    // let dynamic_descriptor_set_layout =
    //     unsafe { device.create_descriptor_set_layout(&dynamic_layout_info, None)? };

    Ok(descriptor_set_layout)
}

fn create_compute_descriptor_set_layout_tm(
    device: &ash::Device,
) -> anyhow::Result<vk::DescriptorSetLayout> {
    let dst_image_binding = vk::DescriptorSetLayoutBinding::default()
        .binding(0)
        .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
        .descriptor_count(1)
        .stage_flags(vk::ShaderStageFlags::COMPUTE);

    let swapchain_image_binding = vk::DescriptorSetLayoutBinding::default()
        .binding(1)
        .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
        .stage_flags(vk::ShaderStageFlags::COMPUTE)
        .descriptor_count(1);

    let static_bindings = [dst_image_binding, swapchain_image_binding];

    let static_layout_info = vk::DescriptorSetLayoutCreateInfo::default()
        .flags(vk::DescriptorSetLayoutCreateFlags::PUSH_DESCRIPTOR_KHR)
        .bindings(&static_bindings);

    let static_descriptor_set_layout = unsafe {
        device
            .create_descriptor_set_layout(&static_layout_info, None)
            .context("Erro ao criar o descriptor set layout do compute shader")?
    };

    Ok(static_descriptor_set_layout)
}

fn compute_pipeline_all_rt(
    device: &ash::Device,
    static_descriptor_set_layout: &vk::DescriptorSetLayout,
    // dynamic_descriptor_set_layout: &vk::DescriptorSetLayout,
) -> anyhow::Result<(vk::PipelineLayout, Vec<vk::Pipeline>)> {
    unsafe {
        let mut file = std::fs::File::open("crates/point-render-core/shaders/spv/ray.comp.spv")
            .expect("Falha ao abrir o arquivo do shader");
        let code = ash::util::read_spv(&mut file).expect("Falha ao ler o SPV");

        let shader_module_info = vk::ShaderModuleCreateInfo {
            s_type: vk::StructureType::SHADER_MODULE_CREATE_INFO,
            p_next: std::ptr::null(),
            flags: vk::ShaderModuleCreateFlags::empty(),
            code_size: code.len() * 4, // Tamanho em bytes
            p_code: code.as_ptr(),
            _marker: Default::default(),
        };

        let shader_module = device
            .create_shader_module(&shader_module_info, None)
            .expect("Falha ao criar o shader module do compute shader");
        // let main_function_name = CStr::from_bytes_with_nul(b"main\0").unwrap();
        let main_function_name = c"main"; // Possivel bug, n sei se é igual a parte de cima

        let stage_info = vk::PipelineShaderStageCreateInfo {
            s_type: vk::StructureType::PIPELINE_SHADER_STAGE_CREATE_INFO,
            p_next: std::ptr::null(),
            flags: vk::PipelineShaderStageCreateFlags::empty(),
            stage: vk::ShaderStageFlags::COMPUTE,
            module: shader_module,
            p_name: main_function_name.as_ptr(),
            p_specialization_info: std::ptr::null(),
            _marker: Default::default(),
        };

        let set_layouts = [
            *static_descriptor_set_layout,
            // *dynamic_descriptor_set_layout,
        ];

        let push_constant_range = vk::PushConstantRange::default()
            .stage_flags(vk::ShaderStageFlags::COMPUTE)
            .offset(0)
            .size(std::mem::size_of::<crate::scene::camera::CameraUniforms>() as u32);
        let push_constant_ranges = [push_constant_range];

        // let pipelinelayout_info = vk::PipelineLayoutCreateInfo {
        //     s_type: vk::StructureType::PIPELINE_LAYOUT_CREATE_INFO,
        //     p_next: std::ptr::null(),
        //     flags: vk::PipelineLayoutCreateFlags::empty(),
        //     set_layout_count: set_layouts.len() as u32,
        //     p_set_layouts: set_layouts.as_ptr(),
        //     push_constant_range_count: 0,
        //     p_push_constant_ranges: std::ptr::null(),
        //     _marker: Default::default(),
        // };
        let pipelinelayout_info = vk::PipelineLayoutCreateInfo::default()
            .set_layouts(&set_layouts)
            .push_constant_ranges(&push_constant_ranges);

        let compute_pipeline_layout = device
            .create_pipeline_layout(&pipelinelayout_info, None)
            .expect("Falha ao criar Compute Pipeline Layout");

        let pipeline_info = vk::ComputePipelineCreateInfo {
            s_type: vk::StructureType::COMPUTE_PIPELINE_CREATE_INFO,
            p_next: std::ptr::null(),
            flags: vk::PipelineCreateFlags::empty(),
            stage: stage_info,
            layout: compute_pipeline_layout,
            base_pipeline_handle: vk::Pipeline::null(),
            base_pipeline_index: -1,
            _marker: Default::default(),
        };
        // Nota: create_compute_pipelines retorna um Vec, pois pode criar várias de uma vez
        let compute_pipelines = device
            .create_compute_pipelines(vk::PipelineCache::null(), &[pipeline_info], None)
            .expect("Falha ao criar Compute Pipeline");

        device.destroy_shader_module(shader_module, None);

        Ok((compute_pipeline_layout, compute_pipelines))
    }
}

fn compute_pipeline_all_tm(
    device: &ash::Device,
    static_descriptor_set_layout: &vk::DescriptorSetLayout,
    // dynamic_descriptor_set_layout: &vk::DescriptorSetLayout,
) -> anyhow::Result<(vk::PipelineLayout, Vec<vk::Pipeline>)> {
    unsafe {
        let mut file = std::fs::File::open("crates/point-render-core/shaders/spv/present.comp.spv")
            .expect("Falha ao abrir o arquivo do shader");
        let code = ash::util::read_spv(&mut file).expect("Falha ao ler o SPV");

        let shader_module_info = vk::ShaderModuleCreateInfo {
            s_type: vk::StructureType::SHADER_MODULE_CREATE_INFO,
            p_next: std::ptr::null(),
            flags: vk::ShaderModuleCreateFlags::empty(),
            code_size: code.len() * 4, // Tamanho em bytes
            p_code: code.as_ptr(),
            _marker: Default::default(),
        };

        let shader_module = device
            .create_shader_module(&shader_module_info, None)
            .expect("Falha ao criar o shader module do compute shader");
        // let main_function_name = CStr::from_bytes_with_nul(b"main\0").unwrap();
        let main_function_name = c"main"; // Possivel bug, n sei se é igual a parte de cima

        let stage_info = vk::PipelineShaderStageCreateInfo {
            s_type: vk::StructureType::PIPELINE_SHADER_STAGE_CREATE_INFO,
            p_next: std::ptr::null(),
            flags: vk::PipelineShaderStageCreateFlags::empty(),
            stage: vk::ShaderStageFlags::COMPUTE,
            module: shader_module,
            p_name: main_function_name.as_ptr(),
            p_specialization_info: std::ptr::null(),
            _marker: Default::default(),
        };

        let set_layouts = [
            *static_descriptor_set_layout,
            // *dynamic_descriptor_set_layout,
        ];

        let push_constant_ranges = [vk::PushConstantRange {
            stage_flags: vk::ShaderStageFlags::COMPUTE,
            offset: 0,
            size: std::mem::size_of::<PostProcessUniforms>() as u32,
        }];

        let pipelinelayout_info = vk::PipelineLayoutCreateInfo {
            s_type: vk::StructureType::PIPELINE_LAYOUT_CREATE_INFO,
            p_next: std::ptr::null(),
            flags: vk::PipelineLayoutCreateFlags::empty(),
            set_layout_count: set_layouts.len() as u32,
            p_set_layouts: set_layouts.as_ptr(),
            push_constant_range_count: push_constant_ranges.len() as u32,
            p_push_constant_ranges: push_constant_ranges.as_ptr(),
            _marker: Default::default(),
        };

        let compute_pipeline_layout = device
            .create_pipeline_layout(&pipelinelayout_info, None)
            .expect("Falha ao criar Compute Pipeline Layout");

        let pipeline_info = vk::ComputePipelineCreateInfo {
            s_type: vk::StructureType::COMPUTE_PIPELINE_CREATE_INFO,
            p_next: std::ptr::null(),
            flags: vk::PipelineCreateFlags::empty(),
            stage: stage_info,
            layout: compute_pipeline_layout,
            base_pipeline_handle: vk::Pipeline::null(),
            base_pipeline_index: -1,
            _marker: Default::default(),
        };
        // Nota: create_compute_pipelines retorna um Vec, pois pode criar várias de uma vez
        let compute_pipelines = device
            .create_compute_pipelines(vk::PipelineCache::null(), &[pipeline_info], None)
            .expect("Falha ao criar Compute Pipeline");

        device.destroy_shader_module(shader_module, None);

        Ok((compute_pipeline_layout, compute_pipelines))
    }
}
