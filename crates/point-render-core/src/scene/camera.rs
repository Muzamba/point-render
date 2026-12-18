use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3, Vec4};

use crate::input::action;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct CameraUniforms {
    pub inverse_view: Mat4,
    pub inverse_proj: Mat4,
    pub prev_view_proj: Mat4,
    pub frame_counting: u32,
    pub light_moved: u32,
    pub render_flags: u32,
    pub debug_mode: u32,
    pub max_octree_depth: u32,
    pub max_bounces: u32,
    pub extra_pad: [u32; 2],
}

pub struct Camera {
    pub position: Vec3,
    pub yaw: f32,   // Rotação Horizontal
    pub pitch: f32, // Rotação Vertical
    pub front: Vec3,
    pub right: Vec3,
    pub up: Vec3,
    pub speed: f32,
    pub sensitivity: f32,

    pub frame_counting: u32,
    pub prev_view_proj: std::cell::Cell<Option<Mat4>>,
}

impl Camera {
    pub fn new(position: glam::Vec3) -> Self {
        let mut cam = Self {
            position,
            yaw: -90.0, // Olhando para -Z
            pitch: 0.0,
            front: glam::vec3(0.0, 0.0, -1.0),
            right: glam::vec3(0.0, 0.0, 0.0), // Calculado no update
            up: glam::vec3(0.0, 1.0, 0.0),
            speed: 2.0,
            sensitivity: 0.07,
            frame_counting: 0,
            prev_view_proj: std::cell::Cell::new(None),
        };
        cam.update_vectors();
        cam
    }

    pub fn update_vectors(&mut self) {
        // Matematica padrao de Euler Angles para camera 3D
        let front = glam::vec3(
            self.yaw.to_radians().cos() * self.pitch.to_radians().cos(),
            self.pitch.to_radians().sin(),
            self.yaw.to_radians().sin() * self.pitch.to_radians().cos(),
        );
        self.front = front.normalize();

        // Recalcula Right e Up baseados no novo Front
        self.right = self.front.cross(glam::vec3(0.0, 1.0, 0.0)).normalize();
        self.up = self.right.cross(self.front).normalize();
    }

    pub fn get_matrices(
        &self, 
        aspect_ratio: f32, 
        light_moved: bool,
    ) -> CameraUniforms {
        self.get_matrices_with_settings(aspect_ratio, light_moved, 0, 0, 10, 3)
    }

    pub fn get_matrices_with_settings(
        &self,
        aspect_ratio: f32,
        light_moved: bool,
        render_flags: u32,
        debug_mode: u32,
        max_octree_depth: u32,
        max_bounces: u32,
    ) -> CameraUniforms {
        let view = glam::Mat4::look_at_rh(self.position, self.position + self.front, self.up);
        let mut proj = glam::Mat4::perspective_rh(45.0_f32.to_radians(), aspect_ratio, 0.1, 100.0);
        proj.y_axis.y *= -1.0;

        let current_view_proj = proj * view;
        let prev_vp = self.prev_view_proj.get().unwrap_or(current_view_proj);
        
        self.prev_view_proj.set(Some(current_view_proj));

        CameraUniforms {
            inverse_view: view.inverse(),
            inverse_proj: proj.inverse(),
            prev_view_proj: prev_vp,
            frame_counting: self.frame_counting,
            light_moved: if light_moved { 1 } else { 0 },
            render_flags,
            debug_mode,
            max_octree_depth,
            max_bounces,
            extra_pad: [0, 0],
        }
    }

    pub fn process_mouse(&mut self, dx: f32, dy: f32) {
        self.yaw += dx * self.sensitivity;
        self.pitch -= dy * self.sensitivity;

        self.pitch = self.pitch.clamp(-89.0, 89.0);
        // Trava para n dar mortal para trás (Gimbal Lock)
        // if self.pitch > 89.0 {
        //     self.pitch = 89.0;
        // }
        // if self.pitch < -89.0 {
        //     self.pitch = -89.0;
        // }

        self.update_vectors();
    }

    pub fn process_move(&mut self, action: action::Action, dt: f32) {
        let velocity = self.speed * dt;

        match action {
            action::Action::MoveCam(mov) => match mov {
                action::CamMove::Forward => {
                    self.position += self.front * velocity;
                }
                action::CamMove::Backward => {
                    self.position -= self.front * velocity;
                }
                action::CamMove::Right => {
                    self.position += self.right * velocity;
                }
                action::CamMove::Left => {
                    self.position -= self.right * velocity;
                }
                action::CamMove::Up => {
                    self.position += self.up * velocity;
                }
                action::CamMove::Down => {
                    self.position -= self.up * velocity;
                }
            },
            _ => {}
        }
    }

    pub fn at_begin(&self) {}

    // pub fn process_keyboard(&mut self, direction: &str, delta_time: f32) {
    //     let velocity = self.speed * delta_time;
    //
    //     if direction == "FORWARD" {
    //         self.position += self.front * velocity;
    //     }
    //     if direction == "BACKWARD" {
    //         self.position -= self.front * velocity;
    //     }
    //     if direction == "LEFT" {
    //         self.position -= self.right * velocity;
    //     }
    //     if direction == "RIGHT" {
    //         self.position += self.right * velocity;
    //     }
    //     if direction == "UP" {
    //         self.position += self.up * velocity;
    //     }
    //     if direction == "DOWN" {
    //         self.position -= self.up * velocity;
    //     }
    // }
}
