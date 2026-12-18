use super::surface;
use crate::{constants, context::debug};
use anyhow::Context;
use ash::vk;
use std::{collections, ffi};
use tracing::info;

#[derive(Clone)]
pub struct QueueContainer {
    pub queue: vk::Queue,
    pub index: u32,
}

impl QueueContainer {
    pub fn new(device: &ash::Device, index: u32) -> anyhow::Result<Self> {
        let queue = unsafe { device.get_device_queue(index, 0) };

        Ok(Self { queue, index })
    }
}

struct QueueFamilyIndices {
    pub graphics_family: Option<u32>,
    pub present_family: Option<u32>,
}

impl QueueFamilyIndices {
    fn new() -> QueueFamilyIndices {
        QueueFamilyIndices {
            graphics_family: None,
            present_family: None,
        }
    }

    fn is_complete(&self) -> bool {
        self.graphics_family.is_some() && self.present_family.is_some()
    }
}

pub struct SwapChainSupportDetail {
    pub capabilities: vk::SurfaceCapabilitiesKHR,
    pub formats: Vec<vk::SurfaceFormatKHR>,
    pub present_modes: Vec<vk::PresentModeKHR>,
}

pub fn pick_physical_device(
    instance: &ash::Instance,
    surface_context: &surface::SurfaceContext,
    // required_device_extensions: &DeviceExtension,
) -> anyhow::Result<vk::PhysicalDevice> {
    let physical_devices = unsafe {
        instance
            .enumerate_physical_devices()
            .context("Failed to enumerate Physical Devices!")?
    };

    let result = physical_devices.iter().find(|physical_device| {
        let is_suitable = is_physical_device_suitable(
            instance,
            physical_device,
            surface_context,
            // required_device_extensions,
        );

        let is_suitable = match is_suitable {
            Ok(is_suitable) => is_suitable,
            Err(e) => {
                eprint!(
                    "Falha ao verificar o dispositivo {:?}: {}",
                    physical_device, e
                );
                false
            }
        };
        let props = unsafe { instance.get_physical_device_properties(**physical_device) };
        let is_discrete = props.device_type == vk::PhysicalDeviceType::DISCRETE_GPU;

        is_suitable && is_discrete
    });

    if let Some(p_physical_device) = result {
        // let features = vk::PhysicalDeviceFeatures::default();
        let mut features11 = vk::PhysicalDeviceVulkan11Features::default();
        let mut features12 = vk::PhysicalDeviceVulkan12Features::default();
        let mut features13 = vk::PhysicalDeviceVulkan13Features::default();

        let mut features2 = vk::PhysicalDeviceFeatures2::default()
            // .features(features)
            .push_next(&mut features11)
            .push_next(&mut features12)
            .push_next(&mut features13);

        unsafe {
            instance.get_physical_device_features2(*p_physical_device, &mut features2);
        }

        let props = unsafe { instance.get_physical_device_properties(*p_physical_device) };
        let device_name = unsafe {
            ffi::CStr::from_ptr(props.device_name.as_ptr()).to_string_lossy()
        };
        let api_v = props.api_version;
        info!(
            "Hardware Vulkan: {} | API {}.{}.{} | DynamicRendering: {} | Sync2: {} | BufferDeviceAddress: {}",
            device_name,
            vk::api_version_major(api_v),
            vk::api_version_minor(api_v),
            vk::api_version_patch(api_v),
            features13.dynamic_rendering.as_sim_nao(),
            features13.synchronization2.as_sim_nao(),
            features12.buffer_device_address.as_sim_nao(),
        );

        Ok(*p_physical_device)
    } else {
        panic!("Falha para encontrar uma GPU adequada!")
    }
}

fn is_physical_device_suitable(
    instance: &ash::Instance,
    physical_device: &vk::PhysicalDevice,
    surface_context: &surface::SurfaceContext,
    // required_device_extensions: &DeviceExtension,
) -> anyhow::Result<bool> {
    let device_features = unsafe { instance.get_physical_device_features(*physical_device) };

    let indices = find_queue_family(instance, physical_device, surface_context)?;

    let is_queue_family_supported = indices.is_complete();
    let is_device_extension_supported = check_device_extension_support(instance, physical_device)?;
    let is_swapchain_supported = if is_device_extension_supported {
        let swapchain_support = query_swapchain_support(physical_device, surface_context);
        !swapchain_support.formats.is_empty() && !swapchain_support.present_modes.is_empty()
    } else {
        false
    };
    let is_support_sampler_anisotropy = device_features.sampler_anisotropy == 1;

    Ok(is_queue_family_supported
        && is_device_extension_supported
        && is_swapchain_supported
        && is_support_sampler_anisotropy)
}

fn find_queue_family(
    instance: &ash::Instance,
    physical_device: &vk::PhysicalDevice,
    surface_context: &surface::SurfaceContext,
) -> anyhow::Result<QueueFamilyIndices> {
    let queue_families =
        unsafe { instance.get_physical_device_queue_family_properties(*physical_device) };

    let mut queue_family_indices = QueueFamilyIndices::new();

    // let mut index = 0;
    for (index, queue_family) in queue_families.iter().enumerate() {
        if queue_family.queue_count > 0
            && queue_family.queue_flags.contains(vk::QueueFlags::GRAPHICS)
        {
            queue_family_indices.graphics_family = Some(index as u32);
        }

        let is_present_support = unsafe {
            surface_context
                .loader_instance
                .get_physical_device_surface_support(
                    *physical_device,
                    index as u32,
                    surface_context.surface,
                )
                .context("Failed to find suitable GPU Surface!")?
        };
        if queue_family.queue_count > 0 && is_present_support {
            queue_family_indices.present_family = Some(index as u32);
        }

        if queue_family_indices.is_complete() {
            break;
        }
    }

    Ok(queue_family_indices)
}

fn check_device_extension_support(
    instance: &ash::Instance,
    physical_device: &vk::PhysicalDevice,
    // device_extension: &DeviceExtension,
) -> anyhow::Result<bool> {
    let device_properties = unsafe { instance.get_physical_device_properties(*physical_device) };
    let device_api_version = device_properties.api_version;

    let available_extensions = unsafe {
        instance
            .enumerate_device_extension_properties(*physical_device)
            .context("Failed to get device extension properties.")?
    };

    let available_extension_names: collections::HashSet<&ffi::CStr> = available_extensions
        .iter()
        .map(|ext| unsafe { ffi::CStr::from_ptr(ext.extension_name.as_ptr()) })
        .collect();

    for &required_ext_name in &constants::DEVICE_EXTENSIONS {
        if available_extension_names.contains(required_ext_name) {
            continue;
        }

        if required_ext_name == vk::EXT_DEBUG_UTILS_NAME
            && device_api_version >= vk::API_VERSION_1_1
        {
            continue;
        }
        println!(
            "GPU esta falatando a extensao requerida: {:?}",
            required_ext_name
        );
        return Ok(false);
    }
    Ok(true)
}

fn query_swapchain_support(
    physical_device: &vk::PhysicalDevice,
    surface_context: &surface::SurfaceContext,
) -> SwapChainSupportDetail {
    unsafe {
        let capabilities = surface_context
            .loader_instance
            .get_physical_device_surface_capabilities(*physical_device, surface_context.surface)
            .expect("Failed to query for surface capabilities.");
        let formats = surface_context
            .loader_instance
            .get_physical_device_surface_formats(*physical_device, surface_context.surface)
            .expect("Failed to query for surface formats.");
        let present_modes = surface_context
            .loader_instance
            .get_physical_device_surface_present_modes(*physical_device, surface_context.surface)
            .expect("Failed to query for surface present mode.");

        SwapChainSupportDetail {
            capabilities,
            formats,
            present_modes,
        }
    }
}

pub fn create_logical_device(
    // Final
    instance: &ash::Instance,
    physical_device: &vk::PhysicalDevice,
    // validation: &crate::core::debug::ValidationInfo,
    // device_extension: &DeviceExtension,
    surface_context: &surface::SurfaceContext,
    debug_ctx: &mut Option<debug::DebugContext>,
) -> anyhow::Result<(ash::Device, u32, u32)> {
    let indices = find_queue_family(instance, physical_device, surface_context)?;

    use std::collections::HashSet;
    let mut unique_queue_families = HashSet::new();
    unique_queue_families.insert(indices.graphics_family.unwrap());
    unique_queue_families.insert(indices.present_family.unwrap());

    let queue_priorities = [1.0_f32];
    let mut queue_create_infos = vec![];
    for &queue_family in unique_queue_families.iter() {
        let queue_create_info = vk::DeviceQueueCreateInfo {
            s_type: vk::StructureType::DEVICE_QUEUE_CREATE_INFO,
            p_next: std::ptr::null(),
            flags: vk::DeviceQueueCreateFlags::empty(),
            queue_family_index: queue_family,
            p_queue_priorities: queue_priorities.as_ptr(),
            queue_count: queue_priorities.len() as u32,
            _marker: Default::default(),
        };
        queue_create_infos.push(queue_create_info);
    }

    // let physical_device_features = vk::PhysicalDeviceFeatures {
    //     sampler_anisotropy: vk::TRUE,
    //     ..Default::default() // default just enable no feature.
    // };

    let features_1_0 = vk::PhysicalDeviceFeatures::default()
        .sampler_anisotropy(true)
        .shader_int64(true)
        .fragment_stores_and_atomics(true)
        .vertex_pipeline_stores_and_atomics(true);

    let mut features_1_2 = vk::PhysicalDeviceVulkan12Features::default()
        .buffer_device_address(true)
        .timeline_semaphore(true)
        .scalar_block_layout(true)
        .vulkan_memory_model(true)
        .vulkan_memory_model_device_scope(true)
        .storage_buffer8_bit_access(true)
        // .descriptor_indexing(true)
        // .runtime_descriptor_array(true)
        ;
    let mut features_1_3 = vk::PhysicalDeviceVulkan13Features::default()
        .dynamic_rendering(true)
        .synchronization2(true);

    let mut features_2 = vk::PhysicalDeviceFeatures2::default()
        .features(features_1_0)
        .push_next(&mut features_1_2)
        .push_next(&mut features_1_3);

    let enable_extension_names = constants::DEVICE_EXTENSIONS;

    let enable_extension_names: Vec<*const std::os::raw::c_char> =
        enable_extension_names.iter().map(|s| s.as_ptr()).collect();

    // vk::PhysicalDeviceBufferDeviceAddressFeatures::default().buffer_device_address(true);

    // let device_create_info = vk::DeviceCreateInfo {
    //     s_type: vk::StructureType::DEVICE_CREATE_INFO,
    //     flags: vk::DeviceCreateFlags::empty(),
    //     queue_create_info_count: queue_create_infos.len() as u32,
    //     p_queue_create_infos: queue_create_infos.as_ptr(),
    //     enabled_extension_count: enable_extension_names.len() as u32,
    //     pp_enabled_extension_names: enable_extension_names.as_ptr(),
    //     p_enabled_features: &physical_device_features,
    //     _marker: Default::default(),
    //     ..Default::default()
    // };

    let device_create_info = vk::DeviceCreateInfo::default()
        .queue_create_infos(&queue_create_infos)
        .enabled_extension_names(&enable_extension_names)
        // .enabled_features(None)
        .push_next(&mut features_2);

    let device: ash::Device = unsafe {
        instance
            .create_device(*physical_device, &device_create_info, None)
            .expect("Failed to create logical device!")
    };

    #[cfg(feature = "debug_layers")]
    {
        if let Some(ctx_interno) = debug_ctx.as_mut() {
            ctx_interno.create_debug_device(instance, &device);
        }
    }

    let graphics_queue_index = indices
        .graphics_family
        .context("Erro ao extrair o graphic queue index")?;
    let present_queue_index = indices
        .present_family
        .context("Erro ao extrair o graphic queue index")?;

    Ok((device, graphics_queue_index, present_queue_index))
}

trait BoolExt {
    fn as_sim_nao(&self) -> &'static str;
}
impl BoolExt for vk::Bool32 {
    fn as_sim_nao(&self) -> &'static str {
        if *self == vk::TRUE { "Sim" } else { "Não" }
    }
}
