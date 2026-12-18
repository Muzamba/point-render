use anyhow::Context;
use ash::{khr, vk};
use raw_window_handle::{HasDisplayHandle, HasWindowHandle};

#[derive(Clone)]
pub struct SurfaceContext {
    pub loader_instance: khr::surface::Instance,
    pub surface: vk::SurfaceKHR,
}

impl SurfaceContext {
    pub fn new<H>(entry: &ash::Entry, instance: &ash::Instance, window: &H) -> anyhow::Result<Self>
    where
        H: HasDisplayHandle + HasWindowHandle,
    {
        let surface = unsafe {
            ash_window::create_surface(
                entry,
                instance,
                window
                    .display_handle()
                    .context("Window sem display_handle")?
                    .as_raw(),
                window
                    .window_handle()
                    .context("Window sem window_handle")?
                    .as_raw(),
                None,
            )
            .context("Falha ao criar a Surface")?
        };
        let surface_loader = ash::khr::surface::Instance::new(entry, instance);
        Ok(Self {
            loader_instance: surface_loader,
            surface,
        })
    }
}
