use crate::constants;
use anyhow::Context;
use ash::{ext, vk};
use std::ffi;
use std::os::raw::c_void;
use tracing::{debug, error, info, trace, warn};

// TODO: Usar o tracing ao inves de println!
#[cfg(feature = "debug_layers")]
unsafe extern "system" fn vulkan_debug_utils_callback(
    message_severity: vk::DebugUtilsMessageSeverityFlagsEXT,
    message_type: vk::DebugUtilsMessageTypeFlagsEXT,
    p_callback_data: *const vk::DebugUtilsMessengerCallbackDataEXT,
    _p_user_data: *mut c_void,
) -> vk::Bool32 {
    let message = unsafe { ffi::CStr::from_ptr((*p_callback_data).p_message).to_string_lossy() };

    let types = match message_type {
        vk::DebugUtilsMessageTypeFlagsEXT::GENERAL => "[General]",
        vk::DebugUtilsMessageTypeFlagsEXT::PERFORMANCE => "[Performance]",
        vk::DebugUtilsMessageTypeFlagsEXT::VALIDATION => "[Validation]",
        _ => "[Unknown]",
    };

    match message_severity {
        vk::DebugUtilsMessageSeverityFlagsEXT::VERBOSE => {
            trace!(vulkan_type = types, "{}", message);
            // "[Verbose]"
        }
        vk::DebugUtilsMessageSeverityFlagsEXT::WARNING => {
            warn!(vulkan_type = types, "{}", message);
            // "[Warning]"
        }
        vk::DebugUtilsMessageSeverityFlagsEXT::ERROR => {
            error!(vulkan_type = types, "{}", message);
            // "[Error]"
        }
        vk::DebugUtilsMessageSeverityFlagsEXT::INFO => {
            trace!(target: "vulkan", vulkan_type = types, "{}", message);
        }
        _ => {
            warn!(vulkan_type = types, severity = ?message_severity, "{}", message);
            // "[Unknown]"
        }
    };

    // let message = unsafe { ffi::CStr::from_ptr((*p_callback_data).p_message) };
    // println!("[Debug]{}{}{:?}", severity, types, message);

    vk::FALSE
}

#[derive(Clone)]
pub struct DebugContext {
    debug_utils_instance: ext::debug_utils::Instance,
    debug_utils_device: Option<ext::debug_utils::Device>,
    debug_messenger: vk::DebugUtilsMessengerEXT,
    already_destroyed: bool,
}

#[cfg(feature = "debug_layers")]
impl DebugContext {
    pub fn new(entry: &ash::Entry, instance: &ash::Instance) -> anyhow::Result<Self> {
        let debug_utils_loader = ash::ext::debug_utils::Instance::new(entry, instance);

        let messenger_ci = populate_debug_messenger_create_info();

        let utils_messenger = unsafe {
            debug_utils_loader
                .create_debug_utils_messenger(&messenger_ci, None)
                .context("Debug Utils Callback")?
        };

        Ok(Self {
            debug_utils_instance: debug_utils_loader,
            debug_utils_device: None,
            debug_messenger: utils_messenger,
            already_destroyed: false,
        })
    }

    pub fn create_debug_device(&mut self, instance: &ash::Instance, device: &ash::Device) {
        self.debug_utils_device = Some(ash::ext::debug_utils::Device::new(instance, device));
    }

    pub fn set_name<T: vk::Handle>(&self, object_handle: T, name: &str) {
        if let Some(loader) = &self.debug_utils_device {
            let name_cstr = std::ffi::CString::new(name).unwrap();

            let name_info = vk::DebugUtilsObjectNameInfoEXT::default()
                // .object_type(object_type)
                .object_handle(object_handle)
                .object_name(&name_cstr);

            unsafe {
                // A função agora é chamada a partir do loader de Device
                if let Err(e) = loader.set_debug_utils_object_name(&name_info) {
                    eprintln!("Falha ao nomear objeto: {}", e);
                }
            }
        }
    }

    pub fn destroy(&mut self) {
        if !self.already_destroyed {
            unsafe {
                self.debug_utils_instance
                    .destroy_debug_utils_messenger(self.debug_messenger, None);
            }
            self.already_destroyed = true;
        }
    }
}

#[cfg(feature = "debug_layers")]
pub fn check_validation_layer_support(
    entry: &ash::Entry,
    // required_validation_layers: &Vec<&str>,
) -> bool {
    // if support validation layer, then return true

    let layer_properties = unsafe {
        entry
            .enumerate_instance_layer_properties()
            .expect("Failed to enumerate Instance Layers Properties")
    };

    if layer_properties.is_empty() {
        eprintln!("No available layers.");
        return false;
    }

    for required_layer_name in constants::VALIDATION_LAYERS_NAMES.iter() {
        let mut is_layer_found = false;

        for layer_property in layer_properties.iter() {
            let test_layer_name =
                unsafe { ffi::CStr::from_ptr(layer_property.layer_name.as_ptr()) };

            if *required_layer_name == test_layer_name {
                is_layer_found = true;
                break;
            }
        }

        if !is_layer_found {
            return false;
        }
    }

    true
}

#[cfg(feature = "debug_layers")]
pub fn populate_debug_messenger_create_info() -> vk::DebugUtilsMessengerCreateInfoEXT<'static> {
    vk::DebugUtilsMessengerCreateInfoEXT::default()
        .message_severity(
            vk::DebugUtilsMessageSeverityFlagsEXT::WARNING
                | vk::DebugUtilsMessageSeverityFlagsEXT::ERROR,
        )
        .message_type(
            vk::DebugUtilsMessageTypeFlagsEXT::GENERAL
                | vk::DebugUtilsMessageTypeFlagsEXT::PERFORMANCE
                | vk::DebugUtilsMessageTypeFlagsEXT::VALIDATION,
        )
        .pfn_user_callback(Some(vulkan_debug_utils_callback))
}
