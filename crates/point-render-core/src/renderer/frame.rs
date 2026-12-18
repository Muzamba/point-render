use crate::context::device;
use anyhow::Context;
use ash::vk;
use tracing::debug;

pub struct FrameData {
    pub command_pool: vk::CommandPool,
    pub command_buffer: vk::CommandBuffer,
    pub image_available_semaphore: vk::Semaphore,
    // pub render_finished_semaphore: vk::Semaphore,
    pub in_flight_fence: vk::Fence,
    device: ash::Device,
    queue: device::QueueContainer,
}

impl FrameData {
    pub fn new(device: ash::Device, queue: device::QueueContainer) -> anyhow::Result<Self> {
        let command_pool = create_command_pool(&device, &queue)?;

        let command_buffer = create_command_buffer(&device, &command_pool)?;

        let (image_available_semaphore, in_flight_fence) = create_sync_objects(&device)?;

        Ok(Self {
            command_pool,
            command_buffer,
            image_available_semaphore,
            // render_finished_semaphore,
            in_flight_fence,

            device,
            queue,
        })
    }
    pub fn recreate_sync_objs(&mut self) {
        unsafe {
            self.device
                .destroy_semaphore(self.image_available_semaphore, None);
            self.device.destroy_fence(self.in_flight_fence, None);
        }
        (self.image_available_semaphore, self.in_flight_fence) =
            create_sync_objects(&self.device).expect("Erro ao recriar SyncObjs do FrameData");
    }

    pub fn destroy(&self) {
        unsafe {
            self.device
                .destroy_semaphore(self.image_available_semaphore, None);
            // self.device
            //     .destroy_semaphore(self.render_finished_semaphore, None);
            self.device.destroy_fence(self.in_flight_fence, None);

            self.device.destroy_command_pool(self.command_pool, None);
        }
    }

    pub fn record_command_buffer<F>(&mut self, passes: F)
    where
        F: FnOnce(vk::CommandBuffer),
    {
        let command_buffer_begin_info = vk::CommandBufferBeginInfo::default()
            .flags(vk::CommandBufferUsageFlags::SIMULTANEOUS_USE);

        unsafe {
            self.device
                .begin_command_buffer(self.command_buffer, &command_buffer_begin_info)
                .expect("Erro ao iniciar o gravamento do comamnd buffer");
        }

        passes(self.command_buffer);

        unsafe {
            self.device
                .end_command_buffer(self.command_buffer)
                .expect("Erro ao finalizar a gravação do command buffer");
        }
    }
}

impl Drop for FrameData {
    fn drop(&mut self) {
        debug!(target: "drop", "Iniciando Drop FrameData");
        self.destroy();
        debug!(target: "drop", "Finalizando Drop FrameData");
    }
}

fn create_command_pool(
    device: &ash::Device,
    queue: &device::QueueContainer,
) -> anyhow::Result<vk::CommandPool> {
    let command_pool_create_info = vk::CommandPoolCreateInfo::default()
        .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER)
        .queue_family_index(queue.index);

    unsafe {
        device
            .create_command_pool(&command_pool_create_info, None)
            .context("Failed to create Command Pool!")
    }
}

fn create_command_buffer(
    device: &ash::Device,
    command_pool: &vk::CommandPool,
) -> anyhow::Result<vk::CommandBuffer> {
    let alloc_info = vk::CommandBufferAllocateInfo::default()
        .command_pool(*command_pool)
        .level(vk::CommandBufferLevel::PRIMARY)
        .command_buffer_count(1);

    let command_buffers = unsafe { device.allocate_command_buffers(&alloc_info)? };
    if command_buffers.len() != 1 {
        anyhow::bail!("Erro, alocou mais de um command buffer")
    } else {
        Ok(command_buffers[0])
    }
}

fn create_sync_objects(device: &ash::Device) -> anyhow::Result<(vk::Semaphore, vk::Fence)> {
    let semaphore_create_info = vk::SemaphoreCreateInfo::default();

    let fence_create_info = vk::FenceCreateInfo::default().flags(vk::FenceCreateFlags::SIGNALED);

    let image_available_semaphore =
        unsafe { device.create_semaphore(&semaphore_create_info, None)? };
    // let render_finished_semaphore =
    //     unsafe { device.create_semaphore(&semaphore_create_info, None)? };
    let in_flight_fence = unsafe { device.create_fence(&fence_create_info, None)? };

    Ok((
        image_available_semaphore,
        // render_finished_semaphore,
        in_flight_fence,
    ))
}
