pub mod camera;
pub mod light;
mod point_cloud;

use point_cloud::PointCloud;
use light::Light;
use std::sync;
use tracing::debug;
use ash::vk;
use glam::Vec4Swizzles;

pub mod flags {
    pub const VOXEL_INFLATION: u32       = 1 << 0;  // Tecla 1: Inflação de Voxel (2.0x nos modelos vs 1.0x)
    pub const SMOOTH_NORMALS: u32        = 1 << 1;  // Tecla 2: Normais Suaves do PLY vs Normais Geométricas de Cubo
    pub const SHADOW_TERMINATOR_FIX: u32 = 1 << 2;  // Tecla 3: Correção do Shadow Terminator
    pub const DIFFUSE: u32               = 1 << 3;  // Tecla 4: Iluminação Difusa (Lambert)
    pub const SPECULAR: u32              = 1 << 4;  // Tecla 5: Iluminação Especular (Blinn-Phong)
    pub const SHADOWS: u32               = 1 << 5;  // Tecla 6: Sombras Projetadas (inShadow)
    pub const SOFT_SHADOWS: u32          = 1 << 6;  // Tecla 7: Soft Shadows (Monte Carlo) vs Hard Shadows
    pub const REFLECTIONS: u32           = 1 << 7;  // Tecla 8: Múltiplos Bounces (Reflexos / Refração)
    pub const TAA: u32                   = 1 << 8;  // Tecla 9: Acumulação Temporal (TAA) + Sub-pixel Jitter
    pub const TONE_MAPPING: u32          = 1 << 9;  // Tecla 0: Tone Mapping ACES Filmic + Exposição/Contraste
    pub const GAMMA_CORRECTION: u32      = 1 << 10; // Tecla -: Correção Gamma
    pub const SHOW_BBOX: u32             = 1 << 11; // Tecla B: Contorno da Bounding Box (AABB)
    pub const SHOW_FLOOR: u32            = 1 << 12; // Tecla F: Mostrar/Esconder Chão Reflexivo
    pub const SHOW_LIGHTS: u32           = 1 << 13; // Tecla L: Mostrar/Esconder Esferas de Luz
    pub const SHOW_FIBONACCI: u32        = 1 << 14; // Tecla K: Mostrar Esfera de Fibonacci (10 Câmeras)

    pub const DEFAULT_ALL: u32 = VOXEL_INFLATION
        | SMOOTH_NORMALS
        | SHADOW_TERMINATOR_FIX
        | DIFFUSE
        | SPECULAR
        | SHADOWS
        | SOFT_SHADOWS
        | REFLECTIONS
        | TAA
        | TONE_MAPPING
        | GAMMA_CORRECTION
        | SHOW_FLOOR
        | SHOW_LIGHTS;
}

pub const PRESET_NAMES: [&str; 13] = [
    "Customizado (Manual)",
    "Etapa 1: Compute Shader Inicial (Grid Xadrez UV)",
    "Etapa 2: Linear Octree Subdivisão (Nível 4 + AABB)",
    "Etapa 3: Linear Octree Subdivisão (Nível 7 + AABB)",
    "Etapa 4: Heatmap de Travessia da Octree",
    "Etapa 5: Voxels Brutos sem Inflação (1.0x - Com Rachaduras)",
    "Etapa 6: Selagem de Rachaduras (Voxel Inflation 2.0x)",
    "Etapa 7: Iluminação Local com Normais de Cubo (geo_normal)",
    "Etapa 8: Iluminação com Normais Suaves + Fix Shadow Terminator",
    "Etapa 9: Sombras Duras na Octree (Raytraced Hard Shadows)",
    "Etapa 10: Soft Shadows Monte Carlo (1 SPP sem TAA - Ruído)",
    "Etapa 11: Acumulação Temporal (TAA + Sub-pixel Jitter)",
    "Etapa 12: Path Tracing Completo (Multi-Bounce + ACES Tone Mapping)",
];

pub const DEBUG_MODE_NAMES: [&str; 9] = [
    "0: Path Tracing (Pipeline Principal)",
    "1: Grid Xadrez UV (Teste Inicial Compute Shader)",
    "2: Cor Base / Albedo Puro (Unlit)",
    "3: Normais Geométricas dos Voxels (geo_normal)",
    "4: Normais Suaves da Nuvem (visual_normal)",
    "5: Heatmap de Travessia da Octree (Passos por Raio)",
    "6: Mapa de Profundidade (Z-Buffer Primário)",
    "7: Células / Octantes da Linear Octree",
    "8: Curva de Morton / Localidade de Memória (Z-Order)",
];

pub struct Scene {
    pub camera: camera::Camera,
    pub point_cloud: PointCloud,
    pub lights_buffer: crate::resources::buffer::Buffer,
    pub lights_data: Vec<Light>,
    pub active_light_index: usize,
    already_destroyed: bool,
    pub light_moved_this_frame: bool,
    pub post_exposure: f32,
    pub post_contrast: f32,
    pub post_gamma: f32,
    pub generated_cameras: Vec<camera::Camera>,
    pub active_generated_cam: usize,
    pub render_flags: u32,
    pub debug_mode: u32,
    pub max_octree_depth: u32,
    pub max_bounces: u32,
    pub active_preset: usize,
    pub bookmark_pose: (glam::Vec3, f32, f32),
}

impl Scene {
    pub fn new(vulkan_ctx: sync::Arc<crate::context::VulkanContext>, models: &[String]) -> anyhow::Result<Self> {
        let mut camera = camera::Camera::new(glam::Vec3::new(0.0, 1.2, 5.0));
        camera.pitch = -10.0;
        camera.update_vectors();
        let point_cloud = PointCloud::new(vulkan_ctx.clone(), models)?;

        let mut bookmark_pose = (glam::Vec3::new(0.0, 1.2, 5.0), -90.0, -10.0);
        if models.first().map(|m| m == "plane" || m == "diagonal").unwrap_or(false) {
            // Câmera alinhada à normal (0.5, 0.707, 0.5) do plano diagonal 3D
            camera.position = glam::Vec3::new(0.65, 0.92, 0.65);
            camera.yaw = -135.0;
            camera.pitch = -45.0;
            camera.update_vectors();
            bookmark_pose = (camera.position, camera.yaw, camera.pitch);
        } else if point_cloud.data_metas.len() > 2 && point_cloud.data_metas[1].is_glass == 1 {
            // Enquadramento padrão para o modo Dielétrico (Thai3 à esquerda + Esfera de Vidro ao lado refratando o modelo)
            camera.position = glam::Vec3::new(0.72, 0.18, 1.15);
            camera.yaw = -122.0;
            camera.pitch = -7.0;
            camera.update_vectors();
            bookmark_pose = (camera.position, camera.yaw, camera.pitch);
        }

        let lights_data = vec![
            Light::new(glam::vec3(1.0, 1.5, 1.0), glam::vec3(1.0, 0.9, 0.8), 0.5, 8.0), // Luz principal grande (Soft Shadow evidente)
            Light::new(glam::vec3(-1.0, 0.5, -1.0), glam::vec3(1.0, 0.1, 0.1), 0.8, 4.0), // Luz VERMELHA de preenchimento
        ];

        let size_lights = (std::mem::size_of::<Light>() * lights_data.len()) as u64;
        let lights_buffer = crate::resources::buffer::Buffer::new(
            vulkan_ctx.clone(),
            size_lights,
            vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::TRANSFER_DST,
            gpu_allocator::MemoryLocation::CpuToGpu,
            "buffer lights",
        )?;

        let mut generated_cameras = Vec::new();
        let center = glam::vec3(0.0, 0.0, 0.0);
        let radius = 6.0;
        let num_cams = 10;
        let golden_ratio = (1.0 + 5.0_f32.sqrt()) / 2.0;
        for i in 0..num_cams {
            let theta = 2.0 * std::f32::consts::PI * (i as f32) / golden_ratio;
            let phi = (1.0 - 2.0 * (i as f32 + 0.5) / (num_cams as f32)).acos();
            
            let x = center.x + radius * phi.sin() * theta.cos();
            let y = center.y + radius * phi.sin() * theta.sin();
            let z = center.z + radius * phi.cos();
            
            let mut cam = camera::Camera::new(glam::vec3(x, y, z));
            let dir = (center - cam.position).normalize_or_zero();
            cam.front = dir;
            cam.pitch = dir.y.asin().to_degrees();
            cam.yaw = dir.z.atan2(dir.x).to_degrees();
            cam.update_vectors();
            generated_cameras.push(cam);
        }

        Ok(Self {
            camera,
            point_cloud,
            lights_buffer,
            lights_data,
            active_light_index: 0,
            already_destroyed: false,
            light_moved_this_frame: false,
            post_exposure: 1.1,
            post_contrast: 1.15,
            post_gamma: 2.4,
            generated_cameras,
            active_generated_cam: 0,
            render_flags: flags::DEFAULT_ALL,
            debug_mode: 0,
            max_octree_depth: 10,
            max_bounces: 3,
            active_preset: 12,
            bookmark_pose,
        })
    }

    pub fn apply_preset(&mut self, preset: usize) {
        self.active_preset = preset.min(PRESET_NAMES.len() - 1);
        match self.active_preset {
            1 => {
                // Etapa 1: Compute Shader Inicial (Grid Xadrez UV)
                self.debug_mode = 1;
                self.max_octree_depth = 10;
                self.render_flags = flags::GAMMA_CORRECTION;
            }
            2 => {
                // Etapa 2: Linear Octree Subdivisão (Nível 4 + AABB)
                self.debug_mode = 7;
                self.max_octree_depth = 4;
                self.render_flags = flags::SHOW_BBOX | flags::TONE_MAPPING | flags::GAMMA_CORRECTION;
            }
            3 => {
                // Etapa 3: Linear Octree Subdivisão (Nível 7 + AABB)
                self.debug_mode = 7;
                self.max_octree_depth = 7;
                self.render_flags = flags::SHOW_BBOX | flags::TONE_MAPPING | flags::GAMMA_CORRECTION;
            }
            4 => {
                // Etapa 4: Heatmap de Travessia da Octree
                self.debug_mode = 5;
                self.max_octree_depth = 10;
                self.render_flags = flags::GAMMA_CORRECTION;
            }
            5 => {
                // Etapa 5: Voxels Brutos sem Inflação (1.0x - Com Rachaduras)
                self.debug_mode = 2;
                self.max_octree_depth = 10;
                self.render_flags = flags::GAMMA_CORRECTION;
            }
            6 => {
                // Etapa 6: Selagem de Rachaduras (Voxel Inflation 2.0x)
                self.debug_mode = 2;
                self.max_octree_depth = 10;
                self.render_flags = flags::VOXEL_INFLATION | flags::GAMMA_CORRECTION;
            }
            7 => {
                // Etapa 7: Iluminação Local com Normais de Cubo (geo_normal)
                self.debug_mode = 0;
                self.max_octree_depth = 10;
                self.render_flags = flags::VOXEL_INFLATION
                    | flags::DIFFUSE
                    | flags::SPECULAR
                    | flags::TONE_MAPPING
                    | flags::GAMMA_CORRECTION;
            }
            8 => {
                // Etapa 8: Iluminação com Normais Suaves + Fix Shadow Terminator
                self.debug_mode = 0;
                self.max_octree_depth = 10;
                self.render_flags = flags::VOXEL_INFLATION
                    | flags::SMOOTH_NORMALS
                    | flags::SHADOW_TERMINATOR_FIX
                    | flags::DIFFUSE
                    | flags::SPECULAR
                    | flags::TONE_MAPPING
                    | flags::GAMMA_CORRECTION;
            }
            9 => {
                // Etapa 9: Sombras Duras na Octree (Raytraced Hard Shadows)
                self.debug_mode = 0;
                self.max_octree_depth = 10;
                self.render_flags = flags::VOXEL_INFLATION
                    | flags::SMOOTH_NORMALS
                    | flags::SHADOW_TERMINATOR_FIX
                    | flags::DIFFUSE
                    | flags::SPECULAR
                    | flags::SHADOWS
                    | flags::SHOW_FLOOR
                    | flags::SHOW_LIGHTS
                    | flags::TONE_MAPPING
                    | flags::GAMMA_CORRECTION;
            }
            10 => {
                // Etapa 10: Soft Shadows Monte Carlo (1 SPP sem TAA - Ruído)
                self.debug_mode = 0;
                self.max_octree_depth = 10;
                self.render_flags = flags::VOXEL_INFLATION
                    | flags::SMOOTH_NORMALS
                    | flags::SHADOW_TERMINATOR_FIX
                    | flags::DIFFUSE
                    | flags::SPECULAR
                    | flags::SHADOWS
                    | flags::SOFT_SHADOWS
                    | flags::SHOW_FLOOR
                    | flags::SHOW_LIGHTS
                    | flags::TONE_MAPPING
                    | flags::GAMMA_CORRECTION;
            }
            11 => {
                // Etapa 11: Acumulação Temporal (TAA + Sub-pixel Jitter)
                self.debug_mode = 0;
                self.max_octree_depth = 10;
                self.render_flags = flags::VOXEL_INFLATION
                    | flags::SMOOTH_NORMALS
                    | flags::SHADOW_TERMINATOR_FIX
                    | flags::DIFFUSE
                    | flags::SPECULAR
                    | flags::SHADOWS
                    | flags::SOFT_SHADOWS
                    | flags::TAA
                    | flags::SHOW_FLOOR
                    | flags::SHOW_LIGHTS
                    | flags::TONE_MAPPING
                    | flags::GAMMA_CORRECTION;
            }
            12 => {
                // Etapa 12: Path Tracing Completo (Multi-Bounce + ACES Tone Mapping)
                self.debug_mode = 0;
                self.max_octree_depth = 10;
                self.max_bounces = 3;
                self.render_flags = flags::DEFAULT_ALL;
            }
            _ => {}
        }
        self.light_moved_this_frame = true;
        tracing::info!("Preset aplicado: {}", PRESET_NAMES[self.active_preset]);
    }

    pub fn at_begin(&mut self) {
        self.camera.at_begin();
        self.point_cloud.at_begin();
        self.lights_buffer.write_mapped(&self.lights_data);
    }

    pub fn process_move(&mut self, action: crate::input::action::Action, dt: f32) {
        match action {
            crate::input::action::Action::MoveCam(_) => {
                self.camera.process_move(action, dt);
            }
            crate::input::action::Action::SwitchLight => {
                if !self.lights_data.is_empty() {
                    self.active_light_index = (self.active_light_index + 1) % self.lights_data.len();
                    tracing::info!("Controle alterado para a luz de índice {}", self.active_light_index);
                }
            }
            crate::input::action::Action::MoveLight(mov) => {
                if self.lights_data.is_empty() { return; }
                let velocity = 2.0 * dt; 
                let dir = match mov {
                    crate::input::action::LightMove::Left => -self.camera.right,
                    crate::input::action::LightMove::Right => self.camera.right,
                    crate::input::action::LightMove::Forward => self.camera.front,
                    crate::input::action::LightMove::Backward => -self.camera.front,
                    crate::input::action::LightMove::Up => self.camera.up,
                    crate::input::action::LightMove::Down => -self.camera.up,
                };
                
                let idx = self.active_light_index;
                self.lights_data[idx].position.x += dir.x * velocity;
                self.lights_data[idx].position.y += dir.y * velocity;
                self.lights_data[idx].position.z += dir.z * velocity;
                
                self.lights_data[idx].position.x = self.lights_data[idx].position.x.clamp(-5.0, 5.0);
                self.lights_data[idx].position.y = self.lights_data[idx].position.y.clamp(-0.4, 5.0);
                self.lights_data[idx].position.z = self.lights_data[idx].position.z.clamp(-5.0, 5.0);

                self.lights_buffer.write_mapped(&self.lights_data);
                self.light_moved_this_frame = true;
            }
            crate::input::action::Action::NextCamera => {
                if !self.generated_cameras.is_empty() {
                    self.active_generated_cam = (self.active_generated_cam + 1) % self.generated_cameras.len();
                    tracing::info!("Mudando para a câmera {}", self.active_generated_cam);
                    let gen_cam = &self.generated_cameras[self.active_generated_cam];
                    self.camera.position = gen_cam.position;
                    self.camera.yaw = gen_cam.yaw;
                    self.camera.pitch = gen_cam.pitch;
                    self.camera.update_vectors();
                }
            }
            crate::input::action::Action::PrevCamera => {
                if !self.generated_cameras.is_empty() {
                    if self.active_generated_cam == 0 {
                        self.active_generated_cam = self.generated_cameras.len() - 1;
                    } else {
                        self.active_generated_cam -= 1;
                    }
                    tracing::info!("Mudando para a câmera {}", self.active_generated_cam);
                    let gen_cam = &self.generated_cameras[self.active_generated_cam];
                    self.camera.position = gen_cam.position;
                    self.camera.yaw = gen_cam.yaw;
                    self.camera.pitch = gen_cam.pitch;
                    self.camera.update_vectors();
                }
            }
            crate::input::action::Action::PrintPLY => {
                self.print_ply();
            }
            crate::input::action::Action::ToggleFlag(flag, name) => {
                self.render_flags ^= flag;
                self.active_preset = 0;
                self.light_moved_this_frame = true;
                let state = if (self.render_flags & flag) != 0 { "LIGADO" } else { "DESLIGADO" };
                tracing::info!("[Feature Toggle] {}: {}", name, state);
            }
            crate::input::action::Action::SetDebugMode(mode) => {
                self.debug_mode = mode.min(8);
                self.active_preset = 0;
                self.light_moved_this_frame = true;
                tracing::info!("[Modo de Visualização] {}", DEBUG_MODE_NAMES[self.debug_mode as usize]);
            }
            crate::input::action::Action::SaveBookmarkCamera => {
                self.bookmark_pose = (self.camera.position, self.camera.yaw, self.camera.pitch);
                tracing::info!(
                    "[Câmera] Pose de referência salva: pos=({:.2}, {:.2}, {:.2}), yaw={:.1}°, pitch={:.1}°",
                    self.camera.position.x,
                    self.camera.position.y,
                    self.camera.position.z,
                    self.camera.yaw,
                    self.camera.pitch
                );
            }
            crate::input::action::Action::RestoreBookmarkCamera => {
                let (pos, yaw, pitch) = self.bookmark_pose;
                self.camera.position = pos;
                self.camera.yaw = yaw;
                self.camera.pitch = pitch;
                self.camera.update_vectors();
                self.light_moved_this_frame = true;
                tracing::info!(
                    "[Câmera] Pose de referência restaurada: pos=({:.2}, {:.2}, {:.2}), yaw={:.1}°, pitch={:.1}°",
                    pos.x,
                    pos.y,
                    pos.z,
                    yaw,
                    pitch
                );
            }
            crate::input::action::Action::OctreeDepthUp => {
                if self.max_octree_depth < 10 {
                    self.max_octree_depth += 1;
                    self.active_preset = 0;
                    self.light_moved_this_frame = true;
                    tracing::info!("[Octree LOD] Profundidade máxima: {}", self.max_octree_depth);
                }
            }
            crate::input::action::Action::OctreeDepthDown => {
                if self.max_octree_depth > 1 {
                    self.max_octree_depth -= 1;
                    self.active_preset = 0;
                    self.light_moved_this_frame = true;
                    tracing::info!("[Octree LOD] Profundidade máxima: {}", self.max_octree_depth);
                }
            }
            crate::input::action::Action::NextPreset => {
                let next = if self.active_preset >= 12 || self.active_preset == 0 {
                    1
                } else {
                    self.active_preset + 1
                };
                self.apply_preset(next);
            }
            crate::input::action::Action::PrevPreset => {
                let prev = if self.active_preset <= 1 {
                    12
                } else {
                    self.active_preset - 1
                };
                self.apply_preset(prev);
            }
            crate::input::action::Action::ToggleGlass => {
                let target_idx = if self.point_cloud.data_metas.len() > 2 { 1 } else { 0 };
                if let Some(meta) = self.point_cloud.data_metas.get_mut(target_idx) {
                    meta.is_glass = if meta.is_glass == 1 { 0 } else { 1 };
                    if meta.is_glass == 1 && meta.ior <= 1.01 {
                        meta.ior = 1.5;
                        meta.opacity = 0.96;
                    }
                    let is_glass = meta.is_glass == 1;
                    self.point_cloud.buffer_metas.write_mapped(&self.point_cloud.data_metas);
                    self.light_moved_this_frame = true;
                    tracing::info!(
                        "[Material] Vidro/Refração na Nuvem {}: {}",
                        target_idx,
                        if is_glass { "LIGADO (IOR=1.5)" } else { "DESLIGADO (Opaco)" }
                    );
                }
            }
            crate::input::action::Action::ResetAllFeatures => {
                self.apply_preset(12);
                let target_idx = if self.point_cloud.data_metas.len() > 2 { 1 } else { 0 };
                if let Some(meta) = self.point_cloud.data_metas.get_mut(target_idx) {
                    meta.is_glass = if target_idx == 1 { 1 } else { 0 };
                    self.point_cloud.buffer_metas.write_mapped(&self.point_cloud.data_metas);
                }
            }
        }
    }

    pub fn print_ply(&self) {
        tracing::info!("Iniciando exportação de PLY com múltiplas câmeras em background...");
        
        let aspect_ratio = 1.0;
        let mut vp_matrices = Vec::new();
        for cam in &self.generated_cameras {
            let uniforms = cam.get_matrices(aspect_ratio, false);
            let view = uniforms.inverse_view.inverse();
            let proj = uniforms.inverse_proj.inverse();
            vp_matrices.push(proj * view);
        }

        let data_points = self.point_cloud.data_points.clone();
        let data_metas = self.point_cloud.data_metas.clone();
        let num_cams = self.generated_cameras.len();

        let lights_data = self.lights_data.clone();
        let post_exposure = self.post_exposure;
        let post_contrast = self.post_contrast;
        let post_gamma = self.post_gamma;
        let mut cam_positions = Vec::new();
        for cam in &self.generated_cameras {
            cam_positions.push(cam.position);
        }

        std::thread::spawn(move || {
            let res = 1024;
            let mut visibility = vec![vec![false; num_cams]; data_points.len()];

            // Pre-calculate min and size for each meta
            let mut meta_bounds = Vec::new();
            for m in &data_metas {
                let start = m.point_offset as usize;
                let end = start + m.point_count as usize;
                let mut min = glam::Vec3::splat(f32::MAX);
                let mut max = glam::Vec3::splat(f32::MIN);
                for i in start..end {
                    let p = &data_points[i];
                    let pos = glam::vec3(p.position[0], p.position[1], p.position[2]);
                    min = min.min(pos);
                    max = max.max(pos);
                }
                let size = (max - min).max_element() * 1.001;
                meta_bounds.push((min, size));
            }

            for (cam_idx, vp) in vp_matrices.into_iter().enumerate() {
                tracing::info!("Calculando visibilidade: câmera {} de {}...", cam_idx + 1, num_cams);
                let mut depth_buffer = vec![f32::MAX; res * res];

                // Pass 1: Depth
                for (m_idx, m) in data_metas.iter().enumerate() {
                    let start = m.point_offset as usize;
                    let end = start + m.point_count as usize;
                    let (min, size) = meta_bounds[m_idx];
                    for i in start..end {
                        let p = &data_points[i];
                        let pos = glam::vec3(p.position[0], p.position[1], p.position[2]);
                        let norm_a = (pos - min) / size;
                        let world_pos = (norm_a - 0.5) * m.full_size + glam::Vec3::new(m.center[0], m.center[1], m.center[2]);
                        
                        let clip = vp * world_pos.extend(1.0);
                        if clip.w <= 0.0 { continue; }
                        let ndc = clip.xyz() / clip.w;
                        if ndc.x < -1.0 || ndc.x > 1.0 || ndc.y < -1.0 || ndc.y > 1.0 || ndc.z < -1.0 || ndc.z > 1.0 {
                            continue;
                        }
                        let px = ((ndc.x + 1.0) * 0.5 * (res as f32)) as isize;
                        let py = ((ndc.y + 1.0) * 0.5 * (res as f32)) as isize;
                        
                        let linear_depth = clip.w;
                        
                        for dy in -2..=2 {
                            for dx in -2..=2 {
                                let cx = px + dx;
                                let cy = py + dy;
                                if cx >= 0 && cx < res as isize && cy >= 0 && cy < res as isize {
                                    let idx = (cy * res as isize + cx) as usize;
                                    if linear_depth < depth_buffer[idx] {
                                        depth_buffer[idx] = linear_depth;
                                    }
                                }
                            }
                        }
                    }
                }

                // Pass 2: Visibility
                for (m_idx, m) in data_metas.iter().enumerate() {
                    let start = m.point_offset as usize;
                    let end = start + m.point_count as usize;
                    let (min, size) = meta_bounds[m_idx];
                    for i in start..end {
                        let p = &data_points[i];
                        let pos = glam::vec3(p.position[0], p.position[1], p.position[2]);
                        let norm_a = (pos - min) / size;
                        let world_pos = (norm_a - 0.5) * m.full_size + glam::Vec3::new(m.center[0], m.center[1], m.center[2]);

                        let clip = vp * world_pos.extend(1.0);
                        if clip.w <= 0.0 { continue; }
                        let ndc = clip.xyz() / clip.w;
                        if ndc.x < -1.0 || ndc.x > 1.0 || ndc.y < -1.0 || ndc.y > 1.0 || ndc.z < -1.0 || ndc.z > 1.0 {
                            continue;
                        }
                        let px = ((ndc.x + 1.0) * 0.5 * (res as f32)) as isize;
                        let py = ((ndc.y + 1.0) * 0.5 * (res as f32)) as isize;
                        
                        let linear_depth = clip.w;
                        
                        if px >= 0 && px < res as isize && py >= 0 && py < res as isize {
                            let idx = (py * res as isize + px) as usize;
                            if linear_depth <= depth_buffer[idx] + 0.02 {
                                visibility[i][cam_idx] = true;
                            }
                        }
                    }
                }
            }

            let mut export_points_count = 0;
            for m in &data_metas {
                if m.full_size > 19.0 { continue; } // Pula o chão na hora de gravar
                export_points_count += m.point_count;
            }

            // Export ASCII PLY
            tracing::info!("Gerando arquivo PLY com {} pontos (cores cozidas)...", export_points_count);
            use std::io::Write;
            let mut file = std::fs::File::create("output_multicam.ply").expect("Falha ao criar o arquivo ply");
            writeln!(file, "ply").unwrap();
            writeln!(file, "format ascii 1.0").unwrap();
            writeln!(file, "element vertex {}", export_points_count).unwrap();
            writeln!(file, "property float x").unwrap();
            writeln!(file, "property float y").unwrap();
            writeln!(file, "property float z").unwrap();
            writeln!(file, "property uchar red").unwrap();
            writeln!(file, "property uchar green").unwrap();
            writeln!(file, "property uchar blue").unwrap();
            for i in 0..num_cams {
                writeln!(file, "property uchar r_cam{}", i).unwrap();
                writeln!(file, "property uchar g_cam{}", i).unwrap();
                writeln!(file, "property uchar b_cam{}", i).unwrap();
                writeln!(file, "property uchar vis_cam{}", i).unwrap();
            }
            writeln!(file, "end_header").unwrap();

            for (m_idx, m) in data_metas.iter().enumerate() {
                if m.full_size > 19.0 { continue; } // Não escreve o chão no arquivo

                let start = m.point_offset as usize;
                let end = start + m.point_count as usize;
                let (min, size) = meta_bounds[m_idx];
                
                for i in start..end {
                    let p = &data_points[i];
                    
                    let pos = glam::vec3(p.position[0], p.position[1], p.position[2]);
                    let norm_a = (pos - min) / size;
                    let world_pos = (norm_a - 0.5) * m.full_size + glam::Vec3::new(m.center[0], m.center[1], m.center[2]);
                    
                    // Exporta na posição original do modelo
                    write!(file, "{} {} {}", p.position[0], p.position[1], p.position[2]).unwrap();
                    
                    let mut baked_colors = Vec::new();
                    for c in 0..num_cams {
                        if visibility[i][c] {
                            let cam_pos = cam_positions[c];
                            let view_dir = (cam_pos - world_pos).normalize_or_zero();
                            let mut visual_normal = glam::vec3(p.mcv_data.r_a, p.mcv_data.g_a, p.mcv_data.b_a).normalize_or_zero();
                            if m.double_sided == 1 && visual_normal.dot(view_dir) < 0.0 {
                                visual_normal = -visual_normal;
                            }
                            
                            let albedo = glam::vec3(
                                p.mcv_data.r_t.max(0.0).powf(2.2),
                                p.mcv_data.g_t.max(0.0).powf(2.2),
                                p.mcv_data.b_t.max(0.0).powf(2.2),
                            );
                            let ambient_light = glam::vec3(m.ambient, m.ambient, m.ambient);
                            let mut total_diffuse = glam::Vec3::ZERO;
                            let mut total_specular = glam::Vec3::ZERO;
                            
                            for light in &lights_data {
                                let light_pos = light.position.truncate();
                                let light_color = light.color.truncate();
                                let light_power = light.color.w;
                                
                                let light_vec = light_pos - world_pos;
                                let dist = light_vec.length().max(1e-4);
                                let light_dir = light_vec / dist;
                                let attenuation = 1.0 / (1.0 + dist * dist);
                                let diff = visual_normal.dot(light_dir).max(0.0);
                                
                                let mut spec = 0.0;
                                if diff > 0.0 {
                                    let half_vec = (light_dir + view_dir).normalize_or_zero();
                                    let horizon = (diff / 0.20).clamp(0.0, 1.0);
                                    let smooth_horizon = horizon * horizon * (3.0 - 2.0 * horizon);
                                    spec = visual_normal.dot(half_vec).max(0.0).powf(m.shininess) * smooth_horizon;
                                }
                                
                                total_diffuse += diff * light_color * light_power * attenuation;
                                total_specular += m.specular * spec * light_color * light_power * attenuation;
                            }
                            
                            let mut color = (ambient_light * albedo) + (total_diffuse * albedo) + total_specular;
                            
                            let aces = |x: f32| -> f32 {
                                let a = 2.51;
                                let b = 0.03;
                                let c = 2.43;
                                let d = 0.59;
                                let e = 0.14;
                                ((x * (a * x + b)) / (x * (c * x + d) + e)).clamp(0.0, 1.0)
                            };
                            let inv_gamma = 1.0 / post_gamma.max(0.01);
                            color = glam::vec3(
                                aces(color.x * post_exposure).powf(post_contrast).clamp(0.0, 1.0).powf(inv_gamma),
                                aces(color.y * post_exposure).powf(post_contrast).clamp(0.0, 1.0).powf(inv_gamma),
                                aces(color.z * post_exposure).powf(post_contrast).clamp(0.0, 1.0).powf(inv_gamma),
                            );
                            
                            let r = (color.x.clamp(0.0, 1.0) * 255.0) as u8;
                            let g = (color.y.clamp(0.0, 1.0) * 255.0) as u8;
                            let b = (color.z.clamp(0.0, 1.0) * 255.0) as u8;
                            baked_colors.push((r, g, b, 1));
                        } else {
                            baked_colors.push((0, 0, 0, 0));
                        }
                    }
                    
                    // Calcular a cor média de todas as câmeras que veem o ponto
                    let mut sum_r = 0u32;
                    let mut sum_g = 0u32;
                    let mut sum_b = 0u32;
                    let mut count = 0u32;
                    
                    for &(r, g, b, vis) in &baked_colors {
                        if vis == 1 {
                            sum_r += r as u32;
                            sum_g += g as u32;
                            sum_b += b as u32;
                            count += 1;
                        }
                    }
                    
                    let (avg_r, avg_g, avg_b) = if count > 0 {
                        ((sum_r / count) as u8, (sum_g / count) as u8, (sum_b / count) as u8)
                    } else {
                        // Se não é visto por ninguém, usa a cor base original (sem iluminação) ou preto
                        let base_r = (p.mcv_data.r_t.clamp(0.0, 1.0) * 255.0) as u8;
                        let base_g = (p.mcv_data.g_t.clamp(0.0, 1.0) * 255.0) as u8;
                        let base_b = (p.mcv_data.b_t.clamp(0.0, 1.0) * 255.0) as u8;
                        (base_r, base_g, base_b)
                    };
                    
                    write!(file, " {} {} {}", avg_r, avg_g, avg_b).unwrap();
                    
                    for (r, g, b, vis) in baked_colors {
                        write!(file, " {} {} {} {}", r, g, b, vis).unwrap();
                    }
                    writeln!(file).unwrap();
                }
            }
            tracing::info!("Exportação concluída: output_multicam.ply salvo.");
        });
    }

    pub fn destroy(&mut self) {
        if !self.already_destroyed {
            self.already_destroyed = true;
        }
    }
}

impl Drop for Scene {
    fn drop(&mut self) {
        debug!(target: "drop", "Iniciando Drop Scene");
        self.destroy();
        debug!(target: "drop", "Finalizando Drop Scene");
    }
}
