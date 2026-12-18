use std::sync;

use anyhow::Context;
use ash::{khr, vk};
use tracing::debug;

struct SwapChainSupportDetail {
    pub capabilities: vk::SurfaceCapabilitiesKHR,
    pub formats: Vec<vk::SurfaceFormatKHR>,
    pub present_modes: Vec<vk::PresentModeKHR>,
}

pub struct SwapchainContext {
    pub loader: khr::swapchain::Device,
    pub swapchain: vk::SwapchainKHR,
    pub images: Vec<vk::Image>,
    pub format: vk::Format,
    pub extent: vk::Extent2D,
    pub image_views: Vec<vk::ImageView>,
    vk_ctx: sync::Arc<crate::context::VulkanContext>,
    already_destroyed: bool,
}

impl SwapchainContext {
    pub fn new(
        vulkan_ctx: sync::Arc<crate::context::VulkanContext>,
        fallback_width: u32,
        fallback_height: u32,
    ) -> anyhow::Result<Self> {
        let (loader, swapchain, images, format, extent) =
            create_swapchain(&vulkan_ctx, fallback_width, fallback_height)?;

        let image_views = create_image_views(&vulkan_ctx.device, &format, &images)?;

        vulkan_ctx.set_debug_name(swapchain, "swapchain");
        for (i, image) in images.iter().enumerate() {
            vulkan_ctx.set_debug_name(*image, format!("swapchain image {}", i).as_str());
        }
        for (i, view) in image_views.iter().enumerate() {
            vulkan_ctx.set_debug_name(*view, format!("swoachain image view {}", i).as_str());
        }

        Ok(Self {
            loader,
            swapchain,
            images,
            format,
            extent,
            image_views,
            vk_ctx: vulkan_ctx,
            already_destroyed: false,
        })
    }

    pub fn destroy(&mut self) {
        if !self.already_destroyed {
            unsafe {
                self.vk_ctx.device.device_wait_idle().unwrap();
                self.image_views.iter().for_each(|&iv| {
                    self.vk_ctx.device.destroy_image_view(iv, None);
                });
                // info!("Aqui");
                self.loader.destroy_swapchain(self.swapchain, None);
            }
            self.already_destroyed = true;
        }
    }
}

impl Drop for SwapchainContext {
    fn drop(&mut self) {
        debug!(target: "drop", "Iniciando Drop SwapchainContext");
        self.destroy();
        debug!(target: "drop", "Finalizando Drop SwapchainContext");
    }
}

fn create_swapchain(
    vulkan_ctx: &sync::Arc<crate::context::VulkanContext>,
    fallback_width: u32,
    fallback_height: u32,
) -> anyhow::Result<(
    ash::khr::swapchain::Device,
    vk::SwapchainKHR,
    Vec<vk::Image>,
    vk::Format,
    vk::Extent2D,
)> {
    let swapchain_support =
        query_swapchain_support(&vulkan_ctx.physical_device, &vulkan_ctx.surface_ctx)?;

    let surface_format = choose_swapchain_format(&swapchain_support.formats)?;
    let present_mode = choose_swapchain_present_mode(&swapchain_support.present_modes)?;
    let extent = choose_swapchain_extent(
        &swapchain_support.capabilities,
        fallback_width,
        fallback_height,
    )?;

    let image_count = swapchain_support.capabilities.min_image_count + 1;
    let image_count = if swapchain_support.capabilities.max_image_count > 0 {
        image_count.min(swapchain_support.capabilities.max_image_count)
    } else {
        image_count
    };
    // println!("Swapchain  {} image count", image_count);
    let (image_sharing_mode, queue_family_index_count, queue_family_indices) =
        // if queue_family.graphics_family != queue_family.present_family {
        if vulkan_ctx.graphic_queue.index != vulkan_ctx.present_queue.index {
            (
                vk::SharingMode::CONCURRENT,
                2,
                vec![
                    vulkan_ctx.graphic_queue.index,
                    vulkan_ctx.present_queue.index,
                ],
            )
        } else {
            (vk::SharingMode::EXCLUSIVE, 0, vec![])
        };

    let swapchain_create_info = vk::SwapchainCreateInfoKHR {
        s_type: vk::StructureType::SWAPCHAIN_CREATE_INFO_KHR,
        p_next: std::ptr::null(),
        flags: vk::SwapchainCreateFlagsKHR::empty(),
        surface: vulkan_ctx.surface_ctx.surface,
        min_image_count: image_count,
        image_color_space: surface_format.color_space,
        image_format: surface_format.format,
        image_extent: extent,
        image_usage: vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::STORAGE,
        image_sharing_mode,
        p_queue_family_indices: queue_family_indices.as_ptr(),
        queue_family_index_count,
        pre_transform: swapchain_support.capabilities.current_transform,
        composite_alpha: vk::CompositeAlphaFlagsKHR::OPAQUE,
        present_mode,
        clipped: vk::TRUE,
        old_swapchain: vk::SwapchainKHR::null(),
        image_array_layers: 1,
        _marker: Default::default(),
    };

    let swapchain_loader = khr::swapchain::Device::new(&vulkan_ctx.instance, &vulkan_ctx.device);
    let swapchain = unsafe {
        swapchain_loader
            .create_swapchain(&swapchain_create_info, None)
            .context("Failed to create Swapchain!")?
    };

    let swapchain_images = unsafe {
        swapchain_loader
            .get_swapchain_images(swapchain)
            .context("Failed to get Swapchain Images.")?
    };

    Ok((
        swapchain_loader,
        swapchain,
        swapchain_images,
        surface_format.format,
        extent,
    ))
}

fn query_swapchain_support(
    physical_device: &vk::PhysicalDevice,
    surface_context: &crate::context::surface::SurfaceContext,
) -> anyhow::Result<SwapChainSupportDetail> {
    unsafe {
        let capabilities = surface_context
            .loader_instance
            .get_physical_device_surface_capabilities(*physical_device, surface_context.surface)
            .context("Failed to query for surface capabilities.")?;
        let formats = surface_context
            .loader_instance
            .get_physical_device_surface_formats(*physical_device, surface_context.surface)
            .context("Failed to query for surface formats.")?;
        let present_modes = surface_context
            .loader_instance
            .get_physical_device_surface_present_modes(*physical_device, surface_context.surface)
            .context("Failed to query for surface present mode.")?;

        Ok(SwapChainSupportDetail {
            capabilities,
            formats,
            present_modes,
        })
    }
}

fn choose_swapchain_format(
    available_formats: &Vec<vk::SurfaceFormatKHR>,
) -> anyhow::Result<vk::SurfaceFormatKHR> {
    // check if list contains most widely used R8G8B8A8 format with nonlinear color space
    for available_format in available_formats {
        if available_format.format == vk::Format::B8G8R8A8_UNORM
            && available_format.color_space == vk::ColorSpaceKHR::SRGB_NONLINEAR
        {
            #[allow(clippy::clone_on_copy)]
            return Ok(available_format.clone());
        }
    }

    // return the first format from the list
    #[allow(clippy::clone_on_copy)]
    Ok(available_formats.first().unwrap().clone())
}

fn choose_swapchain_present_mode(
    available_present_modes: &[vk::PresentModeKHR],
) -> anyhow::Result<vk::PresentModeKHR> {
    for &available_present_mode in available_present_modes.iter() {
        if available_present_mode == vk::PresentModeKHR::MAILBOX {
            return Ok(available_present_mode);
        }
    }

    Ok(vk::PresentModeKHR::FIFO)
}

fn choose_swapchain_extent(
    capabilities: &vk::SurfaceCapabilitiesKHR,
    fallback_width: u32,
    fallback_height: u32,
) -> anyhow::Result<vk::Extent2D> {
    if capabilities.current_extent.width != u32::MAX {
        return Ok(capabilities.current_extent);
    } else {
        // use num::clamp;

        // let window_size = window.inner_size();
        // println!(
        //     "\t\tInner Window Size: ({}, {})",
        //     window_sizewidth, window_size.height
        // );

        Ok(vk::Extent2D {
            width: fallback_width.clamp(
                capabilities.min_image_extent.width,
                capabilities.max_image_extent.width,
            ),
            height: fallback_height.clamp(
                capabilities.min_image_extent.height,
                capabilities.max_image_extent.height,
            ),
        })
    }
}

fn create_image_views(
    device: &ash::Device,
    format: &vk::Format,
    images: &[vk::Image],
) -> anyhow::Result<Vec<vk::ImageView>> {
    let swapchain_imageviews: Vec<vk::ImageView> = images
        .iter()
        .map(|&image| create_image_view(device, &image, format, &vk::ImageAspectFlags::COLOR, 1))
        .collect();

    Ok(swapchain_imageviews)
}

fn create_image_view(
    device: &ash::Device,
    image: &vk::Image,
    format: &vk::Format,
    aspect_flags: &vk::ImageAspectFlags,
    mip_levels: u32,
) -> vk::ImageView {
    let imageview_create_info = vk::ImageViewCreateInfo {
        s_type: vk::StructureType::IMAGE_VIEW_CREATE_INFO,
        p_next: std::ptr::null(),
        flags: vk::ImageViewCreateFlags::empty(),
        view_type: vk::ImageViewType::TYPE_2D,
        format: *format,
        components: vk::ComponentMapping {
            r: vk::ComponentSwizzle::IDENTITY,
            g: vk::ComponentSwizzle::IDENTITY,
            b: vk::ComponentSwizzle::IDENTITY,
            a: vk::ComponentSwizzle::IDENTITY,
        },
        subresource_range: vk::ImageSubresourceRange {
            aspect_mask: *aspect_flags,
            base_mip_level: 0,
            level_count: mip_levels,
            base_array_layer: 0,
            layer_count: 1,
        },
        image: *image,
        _marker: Default::default(),
    };

    unsafe {
        device
            .create_image_view(&imageview_create_info, None)
            .expect("Failed to create Image View!")
    }
}
