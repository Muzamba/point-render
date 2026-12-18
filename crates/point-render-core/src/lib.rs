mod constants;
mod context;
pub mod input;
mod renderer;
mod resources;
pub mod scene;

use tracing::debug;

//use context;
// use renderer;
// use scene;
use std::sync;

pub struct VulkanEngine {
    vulkan_ctx: sync::Arc<context::VulkanContext>,
    pub renderer: renderer::Renderer,
    pub scenes: Vec<scene::Scene>,
    pub scene_index: usize,
    already_destroyed: bool,
}

impl VulkanEngine {
    pub fn new(window: &winit::window::Window, fallback_width: u32, fallback_height: u32, models: &[String]) -> anyhow::Result<Self>
    {
        let ctx = context::VulkanContext::new(window)?;

        let ctx_container = sync::Arc::new(ctx);

        let renderer =
            renderer::Renderer::new(ctx_container.clone(), window, fallback_width, fallback_height)?;

        let scene = scene::Scene::new(ctx_container.clone(), models)?;

        let scenes: Vec<scene::Scene> = vec![scene];

        Ok(Self {
            vulkan_ctx: ctx_container,
            renderer,
            scenes,
            scene_index: 0,
            already_destroyed: false,
        })
    }

    pub fn at_begin(&mut self) {
        self.renderer.at_begin();
        for scene in self.scenes.iter_mut() {
            scene.at_begin();
        }
    }

    pub fn draw(&mut self) {
        self.renderer.draw(&mut self.scenes[self.scene_index]);
    }

    pub fn resize_window(&mut self, new_width: u32, new_height: u32) {
        self.renderer.resize(new_width, new_height);
    }

    pub fn set_render_resolution(&mut self, width: u32, height: u32, lock: bool) {
        self.renderer.set_render_resolution(width, height, lock);
    }

    pub fn process_mouse(&mut self, dx: f32, dy: f32) {
        self.renderer.camera_moved_this_frame = true;
        self.scenes[self.scene_index].camera.process_mouse(dx, dy);
    }

    pub fn process_keyboard(&mut self, action: input::action::Action, dt: f32) {
        if !matches!(
            action,
            input::action::Action::SaveBookmarkCamera | input::action::Action::PrintPLY
        ) {
            self.renderer.camera_moved_this_frame = true;
        }
        self.scenes[self.scene_index].process_move(action, dt);
    }

    pub fn process_window_event(
        &mut self,
        window: &winit::window::Window,
        event: &winit::event::WindowEvent,
    ) -> bool {
        self.renderer.process_window_event(window, event)
    }

    pub fn update_ui<F>(&mut self, window: &winit::window::Window, run_ui: F)
    where
        F: FnOnce(&egui::Context),
    {
        self.renderer.update_ui(window, run_ui);
    }

    pub fn update_ui_with_scene<F>(&mut self, window: &winit::window::Window, run_ui: F)
    where
        F: FnOnce(&egui::Context, &mut scene::Scene),
    {
        let scene = &mut self.scenes[self.scene_index];
        self.renderer.update_ui(window, |ctx| run_ui(ctx, scene));
    }

    pub fn save_screenshot_png(&self) -> anyhow::Result<String> {
        let scene = &self.scenes[self.scene_index];
        self.renderer.save_screenshot_png(scene)
    }

    pub fn dimensions(&self) -> (u32, u32) {
        (self.renderer.render_width, self.renderer.render_height)
    }

    pub fn destroy(&mut self) {
        if !self.already_destroyed {
            self.already_destroyed = true;
        }
    }
}

impl Drop for VulkanEngine {
    fn drop(&mut self) {
        debug!(target: "drop","Iniciando Drop VulkanEngine");
        self.destroy();
        debug!(target: "drop","Finalizando Drop VulkanEngine");
    }
}
