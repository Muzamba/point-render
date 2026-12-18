use ash::vk;
use std::ffi;

pub const WINDOW_TITLE: &str = "Nome da Janela";
pub const WINDOW_NAME: &str = "tcc";

pub const APPLICATION_NAME: &str = "Raytracing de Point Cloud";
pub const APPLICATION_VERSION: u32 = vk::make_api_version(0, 1, 0, 0);

pub const ENGINE_NAME: &str = "RustVulkanEngine";
pub const ENGINE_VERSION: u32 = vk::make_api_version(0, 1, 0, 0);
pub const API_VERSION: u32 = vk::API_VERSION_1_3;

pub const INITIAL_WINDOW_WIDTH: u32 = 800;
pub const INITIAL_WINDOW_HEIGHT: u32 = 600;

// pub const VALIDATION: debug::ValidationInfo = debug::ValidationInfo {
//     is_enable: true,
//     required_validation_layers: ["VK_LAYER_KHRONOS_validation"],
// };

pub const VALIDATION_LAYERS_NAMES: [&ffi::CStr; 1] = [c"VK_LAYER_KHRONOS_validation"];

pub const DEVICE_EXTENSIONS: [&ffi::CStr; 3] = [
    // vk::KHR_SWAPCHAIN_NAME,
    ash::khr::swapchain::NAME,
    ash::khr::push_descriptor::NAME,
    ash::khr::shader_non_semantic_info::NAME,
    // ash::khr::buffer_device_address::NAME,
];

// pub const DEVICE_EXTENSIONS: crate::core::device::DeviceExtension =
//     crate::core::device::DeviceExtension {
//         names: [vk::KHR_SWAPCHAIN_NAME],
//     };
//
pub const MAX_FRAMES_INFLIGHT: usize = 2;
