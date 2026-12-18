use bytemuck::{Pod, Zeroable};
use glam::{Vec3, Vec4};

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Light {
    pub position: Vec4, // xyz = position, w = radius/size
    pub color: Vec4,    // xyz = color, w = power
}

impl Light {
    pub fn new(position: Vec3, color: Vec3, size: f32, power: f32) -> Self {
        Self {
            position: Vec4::new(position.x, position.y, position.z, size),
            color: Vec4::new(color.x, color.y, color.z, power),
        }
    }
}
