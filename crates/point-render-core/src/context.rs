pub mod debug;
pub mod device;
mod instance;
pub mod surface;

use anyhow::Context;
use ash::vk;
use gpu_allocator::vulkan;
use raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use std::sync;
use tracing::debug;

// #[derive(Clone)]
pub struct VulkanContext {
    pub entry: ash::Entry,
    pub instance: ash::Instance,

    pub debug_ctx: Option<debug::DebugContext>,

    pub surface_ctx: surface::SurfaceContext,

    pub physical_device: vk::PhysicalDevice,
    pub physical_device_memory_properties: vk::PhysicalDeviceMemoryProperties,
    pub device: ash::Device,

    pub graphic_queue: device::QueueContainer,
    pub present_queue: device::QueueContainer,

    pub immediate_command_pool: vk::CommandPool,

    pub allocator: Option<sync::Arc<sync::Mutex<vulkan::Allocator>>>,

    already_destroyed: bool,
}

impl VulkanContext {
    pub fn new<H>(window: H) -> anyhow::Result<Self>
    where
        H: HasDisplayHandle + HasWindowHandle,
    {
        let (entry, instance, mut debug_ctx) = instance::create_instance(&window)?;

        let surface_ctx = surface::SurfaceContext::new(&entry, &instance, &window)?;

        let physical_device = device::pick_physical_device(&instance, &surface_ctx)?;

        let physical_device_memory_properties =
            unsafe { instance.get_physical_device_memory_properties(physical_device) };

        let (device, graphical_q_index, present_q_index) = device::create_logical_device(
            &instance,
            &physical_device,
            &surface_ctx,
            &mut debug_ctx,
        )?;

        let graphic_queue = device::QueueContainer::new(&device, graphical_q_index)?;
        let present_queue = device::QueueContainer::new(&device, present_q_index)?;

        let immediate_command_pool = create_immediate_command_pool(&device, graphic_queue.index)?;

        let allocator_create_info = vulkan::AllocatorCreateDesc {
            instance: instance.clone(),
            device: device.clone(),
            physical_device,
            debug_settings: Default::default(),
            buffer_device_address: true,
            allocation_sizes: Default::default(),
        };
        let allocator = vulkan::Allocator::new(&allocator_create_info)
            .context("Erro ao criar o gpu_allocator")?;

        let alloc_container = Some(sync::Arc::new(sync::Mutex::new(allocator)));

        // let arc_device = sync::Arc::new(device);

        Ok(Self {
            entry,
            instance,

            debug_ctx,

            surface_ctx,

            physical_device,
            physical_device_memory_properties,
            device,

            graphic_queue,
            present_queue,

            immediate_command_pool,

            allocator: alloc_container,
            already_destroyed: false,
        })
    }
    // TODO: Troca print por tracing
    pub fn set_debug_name<T: vk::Handle>(&self, object_handle: T, name: &str) {
        if let Some(debug_ctx) = &self.debug_ctx {
            #[cfg(feature = "debug_layers")]
            debug_ctx.set_name(object_handle, name);

            // let msg = if cfg!(feature = "debug_layers") {
            //     format!("O objeto {} foi renomeado", name)
            // } else {
            //     format!(
            //         "O objeto {} nao foi renomeado pois a debug layer esta desligada",
            //         name
            //     )
            // };
            // println!("{}", msg);
        }
    }

    // Helper
    pub fn execute_one_time_cmd<F>(&self, f: F)
    where
        F: FnOnce(vk::CommandBuffer),
    {
        let alloc_info = vk::CommandBufferAllocateInfo::default()
            .command_pool(self.immediate_command_pool)
            .level(vk::CommandBufferLevel::PRIMARY)
            .command_buffer_count(1);
        let command_buffer = unsafe {
            self.device
                .allocate_command_buffers(&alloc_info)
                .expect("Erro ao alocar Command Buffer temporario")[0]
        };

        let begin_info = vk::CommandBufferBeginInfo::default()
            .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
        unsafe {
            self.device
                .begin_command_buffer(command_buffer, &begin_info)
                .expect("Erro ao iniciar a gravação do CommandBuffer temporario");
        }

        f(command_buffer);

        unsafe {
            self.device
                .end_command_buffer(command_buffer)
                .expect("Erro ao finalizar gravação do CommandBuffer temporario");

            let command_buffers = [command_buffer];

            let submit_info = vk::SubmitInfo::default().command_buffers(&command_buffers);

            let fence = self
                .device
                .create_fence(&vk::FenceCreateInfo::default(), None)
                .unwrap();

            self.device
                .queue_submit(self.graphic_queue.queue, &[submit_info], fence)
                .expect("Falha ao enviar CommandBuffer temporario para queue");

            self.device
                .wait_for_fences(&[fence], true, u64::MAX)
                .unwrap();

            // self.device
            //     .queue_wait_idle(self.graphic_queue.queue)
            //     .expect("Falha ao esperar a queue");

            self.device
                .free_command_buffers(self.immediate_command_pool, &[command_buffer]);
            self.device.destroy_fence(fence, None);
        }
    }

    pub fn destroy(&mut self) {
        if !self.already_destroyed {
            unsafe {
                let _ = self.allocator.take();
                self.device
                    .destroy_command_pool(self.immediate_command_pool, None);
                self.device.destroy_device(None);
                if let Some(mut debug_ctx) = self.debug_ctx.take() {
                    debug_ctx.destroy();
                }
                self.surface_ctx
                    .loader_instance
                    .destroy_surface(self.surface_ctx.surface, None);
                self.instance.destroy_instance(None);
            }

            self.already_destroyed = true;
        }
    }
}

impl Drop for VulkanContext {
    fn drop(&mut self) {
        debug!(target = "drop", "Iniciando Drop VulkanContext");
        unsafe {
            self.device.device_wait_idle().unwrap();
        }
        self.destroy();
        debug!(target = "drop", "Finalizando Drop VulkanContext");
    }
}

fn create_immediate_command_pool(
    device: &ash::Device,
    q_family_index: u32,
) -> anyhow::Result<vk::CommandPool> {
    let pool_info = vk::CommandPoolCreateInfo::default()
        .queue_family_index(q_family_index)
        .flags(
            vk::CommandPoolCreateFlags::TRANSIENT
                | vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER,
        ); // Talvez não precise desse reset buffer
    let immediate_command_pool = unsafe { device.create_command_pool(&pool_info, None)? };

    Ok(immediate_command_pool)
}
