use ash::vk;
use gpu_allocator::vulkan;
use std::sync;
use tracing::debug;

pub struct Texture {
    pub image: vk::Image,
    pub view: vk::ImageView,
    pub allocation: Option<vulkan::Allocation>,
    pub format: vk::Format,
    pub extent: vk::Extent3D,

    vulkan_ctx: sync::Arc<crate::context::VulkanContext>,
    //device: sync::Arc<ash::Device>,
    //allocator: sync::Arc<sync::Mutex<vulkan::Allocator>>,
    already_destroyed: bool,
}

impl Texture {
    pub fn new(
        vulkan_ctx: sync::Arc<crate::context::VulkanContext>,
        //device: ash::Device>,
        //allocator: sync::Arc<sync::Mutex<vulkan::Allocator>>,
        width: u32,
        height: u32,
        format: vk::Format, // Geralmente R8G8B8A8_UNORM
        name: &str,
    ) -> anyhow::Result<Self> {
        let extent = vk::Extent3D {
            width,
            height,
            depth: 1,
        };

        let image_info = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(format)
            .extent(extent)
            .mip_levels(1)
            .array_layers(1)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(
                vk::ImageUsageFlags::STORAGE
                    | vk::ImageUsageFlags::SAMPLED
                    | vk::ImageUsageFlags::TRANSFER_SRC,
            )
            .sharing_mode(vk::SharingMode::EXCLUSIVE)
            .initial_layout(vk::ImageLayout::UNDEFINED);
        let image = unsafe { vulkan_ctx.device.create_image(&image_info, None)? };

        let requirements = unsafe { vulkan_ctx.device.get_image_memory_requirements(image) };

        let allocation_desc = vulkan::AllocationCreateDesc {
            name,
            requirements,
            location: gpu_allocator::MemoryLocation::GpuOnly,
            linear: false,
            allocation_scheme: gpu_allocator::vulkan::AllocationScheme::GpuAllocatorManaged,
        };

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
            vulkan_ctx
                .device
                .bind_image_memory(image, allocation.memory(), allocation.offset())?;
        }

        let view_info = vk::ImageViewCreateInfo::default()
            .view_type(vk::ImageViewType::TYPE_2D)
            .format(format)
            .components(vk::ComponentMapping {
                r: vk::ComponentSwizzle::IDENTITY,
                g: vk::ComponentSwizzle::IDENTITY,
                b: vk::ComponentSwizzle::IDENTITY,
                a: vk::ComponentSwizzle::IDENTITY,
            })
            .subresource_range(vk::ImageSubresourceRange {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                base_mip_level: 0,
                level_count: 1,
                base_array_layer: 0,
                layer_count: 1,
            })
            .image(image);
        let view = unsafe { vulkan_ctx.device.create_image_view(&view_info, None)? };

        Ok(Self {
            image,
            view,
            allocation: Some(allocation),
            format,
            extent,

            vulkan_ctx,
            // device,
            // allocator,
            already_destroyed: false,
        })
    }

    pub fn destroy(&mut self) {
        if !self.already_destroyed {
            let device = &self.vulkan_ctx.device;

            unsafe {
                device.destroy_image_view(self.view, None);
                device.destroy_image(self.image, None);
            }

            if let Some(allocation) = self.allocation.take()
                && let Some(allocator) = &self.vulkan_ctx.allocator
            {
                let mut lock = allocator.lock().unwrap();
                lock.free(allocation).unwrap();
            }

            self.already_destroyed = true;
        }
    }
}

impl Drop for Texture {
    fn drop(&mut self) {
        debug!(target: "drop", "Iniciando Drop Texture");
        self.destroy();
        debug!(target: "drop", "Finalizando Drop Texture");
    }
}
