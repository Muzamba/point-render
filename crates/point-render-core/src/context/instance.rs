use super::debug;
use crate::constants;
use anyhow::Context;
use ash::vk;
use raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use std::ffi::CString;

pub fn create_instance<H>(
    window: H,
) -> anyhow::Result<(ash::Entry, ash::Instance, Option<debug::DebugContext>)>
where
    H: HasDisplayHandle + HasWindowHandle,
{
    let entry = unsafe { ash::Entry::load()? };

    let instance = create_instance_aux(&entry, window)?;

    let debug_context = if cfg!(feature = "debug_layers") {
        tracing::debug!("Vulkan Validation Layers Ativas");
        Some(debug::DebugContext::new(&entry, &instance)?)
    } else {
        None
    };

    Ok((entry, instance, debug_context))
}

fn create_instance_aux<H>(entry: &ash::Entry, window: H) -> anyhow::Result<ash::Instance>
where
    H: HasDisplayHandle + HasWindowHandle,
{
    #[cfg(feature = "debug_layers")]
    {
        if !debug::check_validation_layer_support(entry) {
            anyhow::bail!("Validation layers requested, but not available!");
        }
    }

    let app_name = CString::new(constants::APPLICATION_NAME)?;
    let engine_name = CString::new(constants::ENGINE_NAME)?;
    let app_info = vk::ApplicationInfo::default()
        .application_name(&app_name)
        .application_version(constants::APPLICATION_VERSION)
        .engine_name(&engine_name)
        .engine_version(constants::ENGINE_VERSION)
        .api_version(constants::API_VERSION);

    let temp = ash_window::enumerate_required_extensions(window.display_handle().unwrap().as_raw())
        .context("Failed to enumerate extension_names")?;

    let mut vec_temp = temp.to_vec();

    #[cfg(feature = "debug_layers")]
    {
        let debug_extension = ash::ext::debug_utils::NAME.as_ptr();

        vec_temp.push(debug_extension);
    }

    let extension_names = vec_temp;

    let layer_names: Vec<*const i8> = constants::VALIDATION_LAYERS_NAMES
        .iter()
        .map(|layer_name| layer_name.as_ptr())
        .collect();

    let validation_features_enable = [
        vk::ValidationFeatureEnableEXT::DEBUG_PRINTF,
        // vk::ValidationFeatureEnableEXT::GPU_ASSISTED,
        vk::ValidationFeatureEnableEXT::BEST_PRACTICES,
    ];
    let mut validation_features_info = if cfg!(feature = "debug_layers") {
        Some(
            vk::ValidationFeaturesEXT::default()
                .enabled_validation_features(&validation_features_enable),
        )
    } else {
        None
    };
    let mut create_info = vk::InstanceCreateInfo::default()
        .application_info(&app_info)
        .enabled_extension_names(&extension_names);

    let mut debug_utils_create_info = if cfg!(feature = "debug_layers") {
        create_info = create_info.enabled_layer_names(&layer_names);
        Some(debug::populate_debug_messenger_create_info())
    } else {
        None
    };

    if let Some(ref mut dbg_info) = debug_utils_create_info {
        create_info = create_info.push_next(dbg_info);
    }
    if let Some(ref mut vld_info) = validation_features_info {
        create_info = create_info.push_next(vld_info);
    }

    Ok(unsafe { entry.create_instance(&create_info, None)? })
}
