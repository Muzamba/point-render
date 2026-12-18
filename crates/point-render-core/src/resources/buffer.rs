use ash::vk;
use gpu_allocator::vulkan;
use point_render_data as data;
use std::sync;
use tracing::debug;

// #[allow(dead_code)]
pub struct Buffer {
    pub handler: vk::Buffer,
    pub allocation: Option<vulkan::Allocation>,
    pub size: vk::DeviceSize,
    pub name: String,
    pub device_address: u64,

    vulkan_ctx: sync::Arc<crate::context::VulkanContext>,
    // device: ash::Device,
    // allocator: sync::Arc<sync::Mutex<vulkan::Allocator>>,
}
// #[allow(dead_code)]
impl Buffer {
    pub fn new(
        vulkan_ctx: sync::Arc<crate::context::VulkanContext>,
        size: vk::DeviceSize,
        usage: vk::BufferUsageFlags,
        location: gpu_allocator::MemoryLocation,
        name: &str,
    ) -> anyhow::Result<Self> {
        let usage = if location == gpu_allocator::MemoryLocation::GpuOnly {
            usage | vk::BufferUsageFlags::SHADER_DEVICE_ADDRESS
        } else {
            usage
        };

        let buffer_info = vk::BufferCreateInfo::default()
            .size(size)
            .usage(usage)
            .sharing_mode(vk::SharingMode::EXCLUSIVE);

        let handler = unsafe { vulkan_ctx.device.create_buffer(&buffer_info, None)? };

        let requirements = unsafe { vulkan_ctx.device.get_buffer_memory_requirements(handler) };

        let allocation_desc = vulkan::AllocationCreateDesc {
            name,
            requirements,
            location,
            linear: true,
            allocation_scheme: gpu_allocator::vulkan::AllocationScheme::GpuAllocatorManaged,
        };

        // let mut alloc = vulkan_ctx
        //     .allocator
        //     .lock()
        //     .map_err(|_| anyhow::anyhow!("Erro ao dar Lock no Allocator"))?;
        // let allocation = alloc.allocate(&allocation_desc)?;

        // let allocation = {
        //     let mut alloc = vulkan_ctx
        //         .allocator
        //         .lock()
        //         .map_err(|_| anyhow::anyhow!("Erro ao dar Lock no Allocator"))?;
        //     alloc.allocate(&allocation_desc)?
        // };

        let allocation = {
            if let Some(allocator) = &vulkan_ctx.allocator {
                allocator
                    .lock()
                    .map_err(|_| anyhow::anyhow!("Erro ao dar Lock no Allocator"))?
                    .allocate(&allocation_desc)?
            } else {
                panic!("Allocator Vazio");
            }
        };

        unsafe {
            vulkan_ctx.device.bind_buffer_memory(
                handler,
                allocation.memory(),
                allocation.offset(),
            )?
        }

        let device_address = if usage.contains(vk::BufferUsageFlags::SHADER_DEVICE_ADDRESS) {
            let address_info = vk::BufferDeviceAddressInfo::default().buffer(handler);
            unsafe { vulkan_ctx.device.get_buffer_device_address(&address_info) }
        } else {
            0
        };

        if let Some(debug_ctx) = &vulkan_ctx.debug_ctx {
            debug_ctx.set_name(handler, name);
        }
        Ok(Self {
            handler,
            allocation: Some(allocation),
            size,
            name: name.to_string(),
            device_address,
            vulkan_ctx,
            // device: vulkan_ctx.device.clone(),
            // allocator: vulkan_ctx.allocator.clone(),
        })
    }

    pub fn destroy(&mut self) {
        if self.handler != vk::Buffer::null() {
            unsafe {
                self.vulkan_ctx.device.destroy_buffer(self.handler, None);
            }
            self.handler = vk::Buffer::null();
        }

        if let Some(allocation) = self.allocation.take()
            && let Some(alloc) = &self.vulkan_ctx.allocator
        {
            let mut lock = alloc.lock().expect("Erro ao dar lock no Allocator");

            lock.free(allocation).unwrap();
        }
    }

    pub fn write_mapped<T>(&self, data: &[T]) {
        if let Some(allocation) = &self.allocation {
            if let Some(mapped_ptr) = allocation.mapped_ptr() {
                let ptr = mapped_ptr.as_ptr() as *mut T;
                unsafe {
                    std::ptr::copy_nonoverlapping(data.as_ptr(), ptr, data.len());
                }
            } else {
                tracing::warn!("Buffer {} não está mapeado na CPU", self.name);
            }
        }
    }

    pub fn copy_mem_points<T>(&mut self, points_vec: &[T]) {
        let staging_info = vk::BufferCreateInfo::default()
            .size(self.size)
            .usage(vk::BufferUsageFlags::TRANSFER_SRC)
            .sharing_mode(vk::SharingMode::EXCLUSIVE);

        let staging_buffer = unsafe {
            self.vulkan_ctx
                .device
                .create_buffer(&staging_info, None)
                .expect("Erro ao criar o staging buffer")
        };

        let allocation_desc = gpu_allocator::vulkan::AllocationCreateDesc {
            name: "Staging Buffer",
            requirements: unsafe {
                self.vulkan_ctx
                    .device
                    .get_buffer_memory_requirements(staging_buffer)
            },
            location: gpu_allocator::MemoryLocation::CpuToGpu,
            linear: true,
            allocation_scheme: gpu_allocator::vulkan::AllocationScheme::GpuAllocatorManaged,
        };

        // let staging_allocation = self
        //     .vulkan_ctx
        //     .allocator
        //     .lock()
        //     .expect("Erro ao lockar o Allocator")
        //     .allocate(&allocation_desc)
        //     .expect("Erro ao alocar Memoria para o staging buffer");

        let staging_allocation = {
            if let Some(allocator) = &self.vulkan_ctx.allocator {
                allocator
                    .lock()
                    .map_err(|_| anyhow::anyhow!("Erro ao dar Lock no Allocator"))
                    .expect("Erro ao mapear erro do Mutex do Allocator")
                    .allocate(&allocation_desc)
                    .expect("Erro ao alocar a memória")
            } else {
                panic!("Allocator Vazio");
            }
        };

        unsafe {
            self.vulkan_ctx
                .device
                .bind_buffer_memory(
                    staging_buffer,
                    staging_allocation.memory(),
                    staging_allocation.offset(),
                )
                .expect("Erro ao Bindar a memoria do staging_buffer");
        }

        let ptr = staging_allocation.mapped_ptr().unwrap().as_ptr() as *mut T;

        unsafe {
            std::ptr::copy_nonoverlapping(points_vec.as_ptr(), ptr, points_vec.len());
        }

        self.vulkan_ctx.execute_one_time_cmd(|command_buffer| {
            let copy_region = vk::BufferCopy::default()
                .src_offset(0)
                .dst_offset(0)
                .size(self.size);
            unsafe {
                self.vulkan_ctx.device.cmd_copy_buffer(
                    command_buffer,
                    staging_buffer,
                    self.handler,
                    &[copy_region],
                );
            }
        });

        unsafe {
            self.vulkan_ctx.device.destroy_buffer(staging_buffer, None);
            if let Some(allocator) = &self.vulkan_ctx.allocator {
                let mut lock = allocator.lock().expect("Erro ao dar Lock no allocator");
                lock.free(staging_allocation).expect("Erro ao dar free");
            }
            // self.vulkan_ctx
            //     .allocator
            //     .lock()
            //     .unwrap()
            //     .free(staging_allocation);
        }
    }
}

impl Drop for Buffer {
    fn drop(&mut self) {
        // tracing::info!("Dropando o buffer: {}", self.name);
        debug!(target: "drop", "Iniciando Drop Buffer {}", self.name);
        self.destroy();
        debug!(target: "drop", "Finalizando Drop Buffer {}", self.name);

        // unsafe {
        //     self.device.destroy_buffer(self.buffer, None);
        //     self.device.free_memory(self.memory, None);
        // }
    }
}
// fn find_memory_type(
//     type_filter: u32,
//     required_properties: vk::MemoryPropertyFlags,
//     mem_properties: &vk::PhysicalDeviceMemoryProperties,
// ) -> anyhow::Result<u32> {
//     for (i, memory_type) in mem_properties.memory_types.iter().enumerate() {
//         if (type_filter & (1 << i)) > 0 && memory_type.property_flags.contains(required_properties)
//         {
//             return Ok(i as u32);
//         }
//     }
//
//     bail!("Failed to find suitable memory type!")
// }
