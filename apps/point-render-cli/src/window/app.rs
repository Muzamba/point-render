use point_render_core as core;
use std::{collections::HashSet, num, sync};
use tracing::debug;
use winit::{
    application, dpi, event, event_loop,
    keyboard::{KeyCode, PhysicalKey},
    window,
};

use std::time::Instant;
use tracing::info;

#[derive(Debug, Clone, Copy)]
pub enum UserEvent {
    WakeUp,
    Other(f32),
}

pub struct App {
    window: Option<sync::Arc<sync::Mutex<window::Window>>>,
    vulkan_engine: Option<core::VulkanEngine>,
    models: Vec<String>,
    _proxy: event_loop::EventLoopProxy<UserEvent>,
    closing: bool,
    keys_pressed: HashSet<KeyCode>,
    last_frame_time: Instant,
    one_sec_acumulator: f32,
    ui_mode: bool,
    show_hud: bool,
    fps_display_value: f32,
    frame_time_ms: f32,
    frame_count: u32,
    initial_preset: Option<usize>,
    initial_mode: Option<u32>,
    initial_depth: Option<u32>,
    initial_no_floor: bool,
    initial_bbox: bool,
    initial_glass: bool,
    initial_res: (u32, u32),
    initial_res_locked: bool,
    res_index: usize,
    perf_rows_md: Vec<String>,
    perf_rows_latex: Vec<String>,
}

const RESOLUTIONS: [(u32, u32); 4] = [
    (800, 600),
    (1280, 720),
    (1600, 900),
    (1920, 1080),
];

impl App {
    pub fn new(proxy: event_loop::EventLoopProxy<UserEvent>, raw_args: Vec<String>) -> Self {
        let mut models = Vec::new();
        let mut initial_preset = None;
        let mut initial_mode = None;
        let mut initial_depth = None;
        let mut initial_no_floor = false;
        let mut initial_bbox = false;
        let mut initial_glass = false;
        let mut initial_glass_sphere = false;
        let mut show_hud = true;
        let mut initial_res = (800u32, 600u32);
        let mut initial_res_locked = false;

        let mut i = 0;
        while i < raw_args.len() {
            match raw_args[i].as_str() {
                "--preset" => {
                    if let Some(val) = raw_args.get(i + 1).and_then(|s| s.parse::<usize>().ok()) {
                        initial_preset = Some(val);
                        i += 1;
                    }
                }
                "--mode" => {
                    if let Some(val) = raw_args.get(i + 1).and_then(|s| s.parse::<u32>().ok()) {
                        initial_mode = Some(val);
                        i += 1;
                    }
                }
                "--depth" => {
                    if let Some(val) = raw_args.get(i + 1).and_then(|s| s.parse::<u32>().ok()) {
                        initial_depth = Some(val.clamp(1, 10));
                        i += 1;
                    }
                }
                "--res" => {
                    if let Some(val) = raw_args.get(i + 1) {
                        if let Some((w_str, h_str)) = val.split_once('x') {
                            if let (Ok(w), Ok(h)) = (w_str.parse::<u32>(), h_str.parse::<u32>()) {
                                initial_res = (w.max(320), h.max(240));
                                initial_res_locked = true;
                            }
                        }
                        i += 1;
                    }
                }
                "--no-floor" => {
                    initial_no_floor = true;
                }
                "--bbox" => {
                    initial_bbox = true;
                }
                "--glass" => {
                    initial_glass = true;
                }
                "--glass-sphere" => {
                    initial_glass_sphere = true;
                    initial_glass = true;
                }
                "--no-hud" => {
                    show_hud = false;
                }
                arg => {
                    models.push(arg.to_string());
                }
            }
            i += 1;
        }

        if initial_glass_sphere {
            if models.is_empty() {
                models.push("assets/thai3.ply".to_string());
            }
            if !models.iter().any(|m| m == "sphere") {
                models.push("sphere".to_string());
            }
        }

        Self {
            window: None,
            vulkan_engine: None,
            models,
            _proxy: proxy,
            closing: false,
            keys_pressed: HashSet::new(),
            last_frame_time: Instant::now(),
            one_sec_acumulator: 0.0,
            ui_mode: false,
            show_hud,
            fps_display_value: 0.0,
            frame_time_ms: 0.0,
            frame_count: 0,
            initial_preset,
            initial_mode,
            initial_depth,
            initial_no_floor,
            initial_bbox,
            initial_glass,
            initial_res,
            initial_res_locked,
            res_index: 0,
            perf_rows_md: Vec::new(),
            perf_rows_latex: Vec::new(),
        }
    }

    pub fn record_and_print_perf(&mut self) {
        use std::fmt::Write;
        let Some(vk_e) = self.vulkan_engine.as_ref() else {
            return;
        };
        let (cur_w, cur_h) = vk_e.dimensions();
        let scene = &vk_e.scenes[vk_e.scene_index];
        let preset_label = core::scene::PRESET_NAMES[scene.active_preset];

        self.perf_rows_md.push(format!(
            "| `{}x{}` | {}/10 | {} | {:.1} | {:.2} | {} | {} |",
            cur_w,
            cur_h,
            scene.max_octree_depth,
            scene.max_bounces,
            self.fps_display_value,
            self.frame_time_ms,
            scene.camera.frame_counting,
            preset_label
        ));
        self.perf_rows_latex.push(format!(
            "{}\\times{} & {}/10 & {} & {:.1} & {:.2} & {} & {} \\\\",
            cur_w,
            cur_h,
            scene.max_octree_depth,
            scene.max_bounces,
            self.fps_display_value,
            self.frame_time_ms,
            scene.camera.frame_counting,
            preset_label.replace('_', "\\_")
        ));

        let mut report = String::new();
        let _ = writeln!(
            report,
            "\n================== RELATÓRIO DE DESEMPENHO DE RENDERIZAÇÃO =================="
        );
        let _ = writeln!(report, "--- Tabela Markdown acumulada: ---");
        let _ = writeln!(
            report,
            "| Resolução | Octree LOD | Bounces | FPS | Tempo de Quadro (ms) | Samples (TAA) | Etapa / Configuração |"
        );
        let _ = writeln!(
            report,
            "| :---: | :---: | :---: | :---: | :---: | :---: | :--- |"
        );
        for row in &self.perf_rows_md {
            let _ = writeln!(report, "{}", row);
        }

        let _ = writeln!(
            report,
            "\n--- Linhas LaTeX acumuladas: ---"
        );
        let _ = writeln!(
            report,
            "% Resolução & Octree LOD & Bounces & FPS & Frame Time (ms) & Samples & Etapa \\\\"
        );
        for row in &self.perf_rows_latex {
            let _ = writeln!(report, "{}", row);
        }
        let _ = write!(
            report,
            "============================================================================="
        );
        info!("{}", report);
    }

    pub fn set_input_mode(&mut self, ui_mode: bool) {
        self.ui_mode = ui_mode;
        if let Some(window_arc) = &self.window {
            let win = window_arc.lock().unwrap();
            if ui_mode {
                let _ = win.set_cursor_grab(window::CursorGrabMode::None);
                win.set_cursor_visible(true);
            } else {
                let _ = win
                    .set_cursor_grab(window::CursorGrabMode::Locked)
                    .or_else(|_| win.set_cursor_grab(window::CursorGrabMode::Confined));
                win.set_cursor_visible(false);
            }
        }
    }

    pub fn process_keyboard(&mut self, dt: f32) {
        let Some(vk_e) = &mut self.vulkan_engine else {
            return;
        };
        // let dt = 0.016_f32;
        let speed_mult = 1.0_f32;

        use core::input::action;

        if self.keys_pressed.contains(&KeyCode::KeyW) {
            vk_e.process_keyboard(
                action::Action::MoveCam(action::CamMove::Forward),
                dt * speed_mult,
            );
        }
        if self.keys_pressed.contains(&KeyCode::KeyS) {
            vk_e.process_keyboard(
                action::Action::MoveCam(action::CamMove::Backward),
                dt * speed_mult,
            );
        }
        if self.keys_pressed.contains(&KeyCode::KeyA) {
            vk_e.process_keyboard(
                action::Action::MoveCam(action::CamMove::Left),
                dt * speed_mult,
            );
        }
        if self.keys_pressed.contains(&KeyCode::KeyD) {
            vk_e.process_keyboard(
                action::Action::MoveCam(action::CamMove::Right),
                dt * speed_mult,
            );
        }
        if self.keys_pressed.contains(&KeyCode::Space) {
            vk_e.process_keyboard(
                action::Action::MoveCam(action::CamMove::Up),
                dt * speed_mult,
            );
        }
        if self.keys_pressed.contains(&KeyCode::ShiftLeft) {
            vk_e.process_keyboard(
                action::Action::MoveCam(action::CamMove::Down),
                dt * speed_mult,
            );
        }

        if self.keys_pressed.contains(&KeyCode::ArrowLeft) {
            vk_e.process_keyboard(action::Action::MoveLight(action::LightMove::Left), dt);
        }
        if self.keys_pressed.contains(&KeyCode::ArrowRight) {
            vk_e.process_keyboard(action::Action::MoveLight(action::LightMove::Right), dt);
        }
        if self.keys_pressed.contains(&KeyCode::ArrowUp) {
            vk_e.process_keyboard(action::Action::MoveLight(action::LightMove::Forward), dt);
        }
        if self.keys_pressed.contains(&KeyCode::ArrowDown) {
            vk_e.process_keyboard(action::Action::MoveLight(action::LightMove::Backward), dt);
        }
        if self.keys_pressed.contains(&KeyCode::ControlRight) {
            vk_e.process_keyboard(action::Action::MoveLight(action::LightMove::Down), dt);
        }
        if self.keys_pressed.contains(&KeyCode::ShiftRight) {
            vk_e.process_keyboard(action::Action::MoveLight(action::LightMove::Up), dt);
        }
    }
}

impl application::ApplicationHandler<UserEvent> for App {
    fn user_event(&mut self, _event_loop: &event_loop::ActiveEventLoop, event: UserEvent) {
        match event {
            UserEvent::WakeUp => {
                println!("Evento WakeUp recebido por outra thread");
            }
            UserEvent::Other(number) => {
                println!("Evento Other({}) recebido por outra thread", number);
            }
        }
    }

    fn resumed(&mut self, event_loop: &event_loop::ActiveEventLoop) {
        if self.window.is_none() {
            let (init_w, init_h) = self.initial_res;
            let size = dpi::LogicalSize::new(init_w, init_h);
            let mut window_attributes = window::Window::default_attributes()
                .with_title("Point Render - TCC (Vulkan Path Tracer)")
                .with_inner_size(size);
            #[cfg(feature = "wayland")]
            {
                use winit::platform::wayland::WindowAttributesExtWayland;
                window_attributes = window_attributes.with_name("tcc", "");
            }
            let window_attributes = window_attributes;

            let win = event_loop
                .create_window(window_attributes)
                .expect("Erro ao criar Window");
            let mut vulkan_engine =
                core::VulkanEngine::new(&win, init_w, init_h, &self.models).expect("Erro ao criar a engine");
            if self.initial_res_locked {
                vulkan_engine.set_render_resolution(init_w, init_h, true);
            }
            vulkan_engine.at_begin();

            {
                let scene = &mut vulkan_engine.scenes[vulkan_engine.scene_index];
                if let Some(preset) = self.initial_preset {
                    scene.apply_preset(preset);
                }
                if let Some(mode) = self.initial_mode {
                    scene.debug_mode = mode.min(8);
                    scene.active_preset = 0;
                }
                if let Some(depth) = self.initial_depth {
                    scene.max_octree_depth = depth.clamp(1, 10);
                }
                if self.initial_no_floor {
                    scene.render_flags &= !core::scene::flags::SHOW_FLOOR;
                }
                if self.initial_bbox {
                    scene.render_flags |= core::scene::flags::SHOW_BBOX;
                }
                if self.initial_glass {
                    let target_idx = if scene.point_cloud.data_metas.len() > 2 { 1 } else { 0 };
                    if let Some(meta) = scene.point_cloud.data_metas.get_mut(target_idx) {
                        meta.is_glass = 1;
                        meta.ior = 1.5;
                        meta.opacity = 0.96;
                        scene.point_cloud.buffer_metas.write_mapped(&scene.point_cloud.data_metas);
                    }
                }
            }

            let _ = win
                .set_cursor_grab(window::CursorGrabMode::Locked)
                .or_else(|_| win.set_cursor_grab(window::CursorGrabMode::Confined));
            win.set_cursor_visible(false);
            self.vulkan_engine = Some(vulkan_engine);

            let window = sync::Arc::new(sync::Mutex::new(win));
            self.window = Some(window);
            self.set_input_mode(self.ui_mode);

            {
                let lock = self.window.as_ref().unwrap().lock().unwrap();
                lock.request_redraw();
            }
        }
    }

    fn window_event(
        &mut self,
        _event_loop: &event_loop::ActiveEventLoop,
        window_id: window::WindowId,
        event: winit::event::WindowEvent,
    ) {
        let window_arc = if let Some(arc) = self.window.as_ref() {
            arc.clone()
        } else {
            return;
        };

        let win = window_arc
            .lock()
            .expect("Erro ao travar window em window_event");

        // let Some(mutex) = &self.window else {
        //     return;
        // };
        // let win = mutex.lock().expect("Erro ao travar window em window_event");
        if win.id() != window_id {
            return;
        }

        if let Some(vk_e) = self.vulkan_engine.as_mut() {
            let consumed = vk_e.process_window_event(&win, &event);
            if consumed && self.ui_mode {
                return;
            }
        }

        match event {
            event::WindowEvent::CloseRequested => {
                // info!("Fechando a aplicação");
                self.closing = true;
            }
            event::WindowEvent::Resized(new_size) => {
                let (width, height) = (
                    num::NonZeroU32::new(new_size.width),
                    num::NonZeroU32::new(new_size.height),
                );
                if let (Some(renderer), Some(width), Some(height)) =
                    (self.vulkan_engine.as_mut(), width, height)
                {
                    renderer.resize_window(width.get(), height.get());
                }
                win.request_redraw();
            }
            event::WindowEvent::RedrawRequested => {
                let current_time = Instant::now();
                let delta_time = (current_time - self.last_frame_time).as_secs_f32();
                // info!("fps: {}", 1.0_f32 / delta_time);
                self.last_frame_time = current_time;
                self.one_sec_acumulator += delta_time;
                self.frame_count += 1;
                
                if self.one_sec_acumulator >= 1.0 {
                    self.fps_display_value = self.frame_count as f32 / self.one_sec_acumulator;
                    self.frame_time_ms = if self.fps_display_value > 0.01 {
                        1000.0 / self.fps_display_value
                    } else {
                        0.0
                    };
                    self.one_sec_acumulator = 0.0;
                    self.frame_count = 0;
                }

                if !self.ui_mode {
                    self.process_keyboard(delta_time);
                }

                let mut log_perf_now = false;
                if let Some(v_e) = self.vulkan_engine.as_mut() {
                    let show_hud = self.show_hud;
                    let fps_val = self.fps_display_value;
                    let ft_ms = self.frame_time_ms;
                    let (cur_w, cur_h) = v_e.dimensions();
                    let mut take_screenshot_now = false;

                    v_e.update_ui_with_scene(&win, |ctx, scene| {
                        use core::scene::{DEBUG_MODE_NAMES, PRESET_NAMES, flags};

                        if show_hud {
                            egui::Window::new("HUD - TCC Point Render")
                                .anchor(egui::Align2::LEFT_TOP, [10.0, 10.0])
                                .resizable(false)
                                .collapsible(true)
                                .default_width(370.0)
                                .show(ctx, |ui| {
                                    ui.label(
                                        egui::RichText::new(PRESET_NAMES[scene.active_preset])
                                            .strong()
                                            .color(egui::Color32::from_rgb(130, 210, 255)),
                                    );
                                    ui.label(format!(
                                        "Modo: {}",
                                        DEBUG_MODE_NAMES[scene.debug_mode as usize]
                                    ));
                                    ui.label(format!(
                                        "FPS: {:.1} ({:.2} ms) | Res: {}x{} | SPP: {}",
                                        fps_val,
                                        ft_ms,
                                        cur_w,
                                        cur_h,
                                        scene.camera.frame_counting,
                                    ));
                                    ui.label(format!(
                                        "Octree LOD: {}/10 | Bounces: {} | Cam: ({:.2}, {:.2}, {:.2})",
                                        scene.max_octree_depth,
                                        scene.max_bounces,
                                        scene.camera.position.x,
                                        scene.camera.position.y,
                                        scene.camera.position.z,
                                    ));
                                    ui.separator();
                                    let flag_badge = |f: u32| -> &'static str {
                                        if (scene.render_flags & f) != 0 { "ON" } else { "OFF" }
                                    };
                                    let is_glass = scene
                                        .point_cloud
                                        .data_metas
                                        .iter()
                                        .any(|m| m.is_glass == 1);
                                    ui.small(format!(
                                        "[1] Voxel 2.0x: {}  | [2] Normal Suave: {}  | [3] Fix Terminator: {}",
                                        flag_badge(flags::VOXEL_INFLATION),
                                        flag_badge(flags::SMOOTH_NORMALS),
                                        flag_badge(flags::SHADOW_TERMINATOR_FIX),
                                    ));
                                    ui.small(format!(
                                        "[4] Difusa: {}      | [5] Especular: {}     | [6] Sombras: {}",
                                        flag_badge(flags::DIFFUSE),
                                        flag_badge(flags::SPECULAR),
                                        flag_badge(flags::SHADOWS),
                                    ));
                                    ui.small(format!(
                                        "[7] Soft Shadow: {} | [8] Multi-Bounce: {}  | [9] TAA+Jitter: {}",
                                        flag_badge(flags::SOFT_SHADOWS),
                                        flag_badge(flags::REFLECTIONS),
                                        flag_badge(flags::TAA),
                                    ));
                                    ui.small(format!(
                                        "[0] ToneMap ACES: {}| [-] Gamma: {}         | [G] Vidro: {}",
                                        flag_badge(flags::TONE_MAPPING),
                                        flag_badge(flags::GAMMA_CORRECTION),
                                        if is_glass { "ON" } else { "OFF" },
                                    ));
                                    ui.small(format!(
                                        "[B] AABB: {} | [F] Chão: {} | [L] Luzes: {} | [K] Fibonacci: {}",
                                        flag_badge(flags::SHOW_BBOX),
                                        flag_badge(flags::SHOW_FLOOR),
                                        flag_badge(flags::SHOW_LIGHTS),
                                        flag_badge(flags::SHOW_FIBONACCI),
                                    ));
                                    ui.separator();
                                    ui.small("[F1..F9] Modos | [ [ / ] ] LOD | [PgUp/PgDn] Etapas | [M/V] Salvar/Ir Pose Cam");
                                    ui.small("[F10] Mudar Res | [F11] Log Tabela Perf | [F12] Salvar PNG | [H] Ocultar HUD");
                                });
                        }

                        if self.ui_mode {
                            egui::Window::new("Point Render GUI")
                                .vscroll(true)
                                .default_height(520.0)
                                .show(ctx, |ui| {
                                ui.label(format!(
                                    "FPS: {:.1} ({:.2} ms/frame) | Resolução: {}x{} | Samples: {}",
                                    self.fps_display_value,
                                    ft_ms,
                                    cur_w,
                                    cur_h,
                                    scene.camera.frame_counting
                                ));
                                ui.horizontal(|ui| {
                                    if ui.button("Salvar Print PNG [F12]").clicked() {
                                        take_screenshot_now = true;
                                    }
                                    if ui.button("Logar Performance no Terminal [F11]").clicked() {
                                        log_perf_now = true;
                                    }
                                });
                                ui.horizontal(|ui| {
                                    if ui.button("Salvar Pose Câmera [M]").clicked() {
                                        scene.process_move(core::input::action::Action::SaveBookmarkCamera, 0.0);
                                    }
                                    if ui.button("Restaurar Pose Câmera [V]").clicked() {
                                        scene.process_move(core::input::action::Action::RestoreBookmarkCamera, 0.0);
                                    }
                                });

                                ui.separator();
                                ui.heading("TCC: Etapas de Construção & Comparativos");

                                ui.horizontal(|ui| {
                                    ui.label("Etapa Cronológica (PgUp/PgDn):");
                                    let mut selected_preset = scene.active_preset;
                                    egui::ComboBox::from_id_salt("preset_combo")
                                        .selected_text(PRESET_NAMES[selected_preset])
                                        .show_ui(ui, |ui| {
                                            for (idx, &name) in PRESET_NAMES.iter().enumerate().skip(1) {
                                                if ui.selectable_value(&mut selected_preset, idx, name).clicked() {
                                                    scene.apply_preset(idx);
                                                }
                                            }
                                        });
                                });

                                ui.horizontal(|ui| {
                                    ui.label("Modo de Visualização (F1..F9):");
                                    let mut mode = scene.debug_mode as usize;
                                    egui::ComboBox::from_id_salt("debug_mode_combo")
                                        .selected_text(DEBUG_MODE_NAMES[mode])
                                        .show_ui(ui, |ui| {
                                            for (idx, &name) in DEBUG_MODE_NAMES.iter().enumerate() {
                                                if ui.selectable_value(&mut mode, idx, name).clicked() {
                                                    scene.debug_mode = idx as u32;
                                                    scene.active_preset = 0;
                                                    scene.light_moved_this_frame = true;
                                                }
                                            }
                                        });
                                });

                                ui.horizontal(|ui| {
                                    ui.label("Profundidade Máxima Octree ([ / ]):");
                                    if ui.add(egui::Slider::new(&mut scene.max_octree_depth, 1..=10)).changed() {
                                        scene.active_preset = 0;
                                        scene.light_moved_this_frame = true;
                                    }
                                });

                                ui.horizontal(|ui| {
                                    ui.label("Máximo de Bounces Path Tracing:");
                                    if ui.add(egui::Slider::new(&mut scene.max_bounces, 1..=5)).changed() {
                                        scene.active_preset = 0;
                                        scene.light_moved_this_frame = true;
                                    }
                                });

                                ui.collapsing("Features Individuais (Teclas 1..0, -, B, F, L, K)", |ui| {
                                    let mut toggle_ui = |ui: &mut egui::Ui, flag: u32, label: &str| {
                                        let mut enabled = (scene.render_flags & flag) != 0;
                                        if ui.checkbox(&mut enabled, label).changed() {
                                            if enabled {
                                                scene.render_flags |= flag;
                                            } else {
                                                scene.render_flags &= !flag;
                                            }
                                            scene.active_preset = 0;
                                            scene.light_moved_this_frame = true;
                                        }
                                    };
                                    toggle_ui(ui, flags::VOXEL_INFLATION, "[1] Inflação de Voxel 2.0x (Selar Rachaduras)");
                                    toggle_ui(ui, flags::SMOOTH_NORMALS, "[2] Normais Suaves do PLY (vs Normais de Cubo)");
                                    toggle_ui(ui, flags::SHADOW_TERMINATOR_FIX, "[3] Correção do Shadow Terminator");
                                    toggle_ui(ui, flags::DIFFUSE, "[4] Iluminação Difusa (Lambert)");
                                    toggle_ui(ui, flags::SPECULAR, "[5] Iluminação Especular (Blinn-Phong)");
                                    toggle_ui(ui, flags::SHADOWS, "[6] Sombras Projetadas na Octree (inShadow)");
                                    toggle_ui(ui, flags::SOFT_SHADOWS, "[7] Soft Shadows Monte Carlo (vs Hard Shadows)");
                                    toggle_ui(ui, flags::REFLECTIONS, "[8] Reflexos & Refração Multi-Bounce");
                                    toggle_ui(ui, flags::TAA, "[9] Acumulação Temporal (TAA) + Sub-pixel Jitter");
                                    toggle_ui(ui, flags::TONE_MAPPING, "[0] Tone Mapping ACES Filmic");
                                    toggle_ui(ui, flags::GAMMA_CORRECTION, "[-] Correção Gamma");
                                    toggle_ui(ui, flags::SHOW_BBOX, "[B] Contorno da Bounding Box (AABB)");
                                    toggle_ui(ui, flags::SHOW_FLOOR, "[F] Mostrar Chão Reflexivo (Floor)");
                                    toggle_ui(ui, flags::SHOW_LIGHTS, "[L] Mostrar Esferas das Luzes");
                                    toggle_ui(ui, flags::SHOW_FIBONACCI, "[K] Mostrar Esfera de Fibonacci (10 Câmeras)");
                                });

                                ui.separator();
                                ui.collapsing("Configurações das Luzes", |ui| {
                                    let mut lights_changed = false;
                                    
                                    for (i, light) in scene.lights_data.iter_mut().enumerate() {
                                        ui.label(format!("Luz {}", i));
                                        
                                        // Posição
                                        ui.horizontal(|ui| {
                                            ui.label("Posição X:");
                                            if ui.add(egui::DragValue::new(&mut light.position.x).speed(0.1)).changed() { lights_changed = true; }
                                            ui.label("Y:");
                                            if ui.add(egui::DragValue::new(&mut light.position.y).speed(0.1)).changed() { lights_changed = true; }
                                            ui.label("Z:");
                                            if ui.add(egui::DragValue::new(&mut light.position.z).speed(0.1)).changed() { lights_changed = true; }
                                        });
                                        
                                        // Cor
                                        ui.horizontal(|ui| {
                                            ui.label("Cor:");
                                            let mut color = [light.color.x, light.color.y, light.color.z];
                                            if ui.color_edit_button_rgb(&mut color).changed() {
                                                light.color.x = color[0];
                                                light.color.y = color[1];
                                                light.color.z = color[2];
                                                lights_changed = true;
                                            }
                                        });
                                        
                                        // Tamanho e Poder
                                        ui.horizontal(|ui| {
                                            ui.label("Tamanho (Soft Shadow):");
                                            if ui.add(egui::Slider::new(&mut light.position.w, 0.0..=5.0)).changed() { lights_changed = true; }
                                        });
                                        ui.horizontal(|ui| {
                                            ui.label("Intensidade:");
                                            if ui.add(egui::Slider::new(&mut light.color.w, 0.0..=20.0)).changed() { lights_changed = true; }
                                        });
                                        ui.separator();
                                    }
                                    
                                    if lights_changed {
                                        scene.lights_buffer.write_mapped(&scene.lights_data);
                                        scene.light_moved_this_frame = true;
                                    }
                                });

                                ui.collapsing("Materiais (Por Nuvem)", |ui| {
                                    let mut material_changed = false;
                                    
                                    for (i, meta) in scene.point_cloud.data_metas.iter_mut().enumerate() {
                                        ui.collapsing(format!("Nuvem {}", i), |ui| {
                                            ui.horizontal(|ui| {
                                                ui.label("Especular (Força):");
                                                if ui.add(egui::Slider::new(&mut meta.specular, 0.0..=2.0)).changed() { material_changed = true; }
                                            });
                                            ui.horizontal(|ui| {
                                                ui.label("Shininess (Foco):");
                                                if ui.add(egui::Slider::new(&mut meta.shininess, 0.1..=64.0)).changed() { material_changed = true; }
                                            });
                                            ui.horizontal(|ui| {
                                                ui.label("Luz Ambiente:");
                                                if ui.add(egui::Slider::new(&mut meta.ambient, 0.0..=0.5)).changed() { material_changed = true; }
                                            });
                                            ui.horizontal(|ui| {
                                                let mut is_glass_bool = meta.is_glass == 1;
                                                if ui.checkbox(&mut is_glass_bool, "Material de Vidro/Água [G]").changed() {
                                                    meta.is_glass = if is_glass_bool { 1 } else { 0 };
                                                    material_changed = true;
                                                }
                                            });
                                            if meta.is_glass == 1 {
                                                ui.horizontal(|ui| {
                                                    ui.label("Índice de Refração (IOR):");
                                                    if ui.add(egui::Slider::new(&mut meta.ior, 1.0..=2.5)).changed() { material_changed = true; }
                                                });
                                                ui.horizontal(|ui| {
                                                    ui.label("Opacidade/Cor Interna:");
                                                    if ui.add(egui::Slider::new(&mut meta.opacity, 0.0..=1.0)).changed() { material_changed = true; }
                                                });
                                            }
                                        });
                                    }

                                    if material_changed {
                                        scene.point_cloud.buffer_metas.write_mapped(&scene.point_cloud.data_metas);
                                        scene.light_moved_this_frame = true; // Força TAA a resetar para mostrar material novo sem ghosting
                                    }
                                });

                                ui.collapsing("Pós-Processamento (Tone Mapping)", |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label("Exposição (Brilho):");
                                        ui.add(egui::Slider::new(&mut scene.post_exposure, 0.1..=5.0));
                                    });
                                    ui.horizontal(|ui| {
                                        ui.label("Contraste:");
                                        ui.add(egui::Slider::new(&mut scene.post_contrast, 0.5..=2.0));
                                    });
                                    ui.horizontal(|ui| {
                                        ui.label("Gamma:");
                                        ui.add(egui::Slider::new(&mut scene.post_gamma, 1.0..=3.0));
                                    });
                                });

                            });
                        }
                    });
                    v_e.draw();
                    if take_screenshot_now {
                        if let Err(e) = v_e.save_screenshot_png() {
                            tracing::error!("Erro ao salvar screenshot PNG: {}", e);
                        }
                    }
                }
                if log_perf_now {
                    self.record_and_print_perf();
                }
                win.request_redraw();
            }
            event::WindowEvent::KeyboardInput { event, .. } => {
                let PhysicalKey::Code(keycode) = event.physical_key else {
                    return;
                };

                if keycode == KeyCode::ControlLeft {
                    if event.state == event::ElementState::Pressed {
                        let novo_modo = !self.ui_mode;
                        drop(win);
                        self.set_input_mode(novo_modo);
                        if novo_modo {
                            self.keys_pressed.clear();
                        }
                    }
                    return;
                }

                if event.state == event::ElementState::Pressed {
                    use core::input::action::Action;
                    use core::scene::flags;

                    if keycode == KeyCode::KeyH {
                        self.show_hud = !self.show_hud;
                        return;
                    }

                    if keycode == KeyCode::F10 {
                        self.res_index = (self.res_index + 1) % RESOLUTIONS.len();
                        let (nw, nh) = RESOLUTIONS[self.res_index];
                        let actual_win_size = win.inner_size();
                        if let Some(vk_e) = self.vulkan_engine.as_mut() {
                            if actual_win_size.width > 0 && actual_win_size.height > 0 {
                                vk_e.resize_window(actual_win_size.width, actual_win_size.height);
                            }
                            vk_e.set_render_resolution(nw, nh, true);
                        }
                        if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() {
                            let arg = format!("exact {} {}", nw, nh);
                            let _ = std::process::Command::new("hyprctl")
                                .args(["dispatch", "resizeactive", &arg])
                                .stdout(std::process::Stdio::null())
                                .stderr(std::process::Stdio::null())
                                .spawn();
                        }
                        info!(
                            "[Resolução de Renderização Alterada] {}x{} (proporção preservada)",
                            nw, nh
                        );
                        return;
                    }

                    if keycode == KeyCode::F11 {
                        self.record_and_print_perf();
                        return;
                    }

                    if keycode == KeyCode::F12 {
                        if let Some(vk_e) = self.vulkan_engine.as_ref() {
                            if let Err(e) = vk_e.save_screenshot_png() {
                                tracing::error!("Erro ao salvar screenshot PNG: {}", e);
                            }
                        }
                        return;
                    }

                    let single_press_action = match keycode {
                        KeyCode::KeyC => Some(Action::SwitchLight),
                        KeyCode::KeyP => Some(Action::PrintPLY),
                        KeyCode::Comma => Some(Action::PrevCamera),
                        KeyCode::Period => Some(Action::NextCamera),
                        // Modos de visualização (F1..F9)
                        KeyCode::F1 => Some(Action::SetDebugMode(0)),
                        KeyCode::F2 => Some(Action::SetDebugMode(1)),
                        KeyCode::F3 => Some(Action::SetDebugMode(2)),
                        KeyCode::F4 => Some(Action::SetDebugMode(3)),
                        KeyCode::F5 => Some(Action::SetDebugMode(4)),
                        KeyCode::F6 => Some(Action::SetDebugMode(5)),
                        KeyCode::F7 => Some(Action::SetDebugMode(6)),
                        KeyCode::F8 => Some(Action::SetDebugMode(7)),
                        KeyCode::F9 => Some(Action::SetDebugMode(8)),
                        // Toggles de features individuais
                        KeyCode::Digit1 => Some(Action::ToggleFlag(
                            flags::VOXEL_INFLATION,
                            "1. Inflação de Voxel 2.0x (Selar Rachaduras)",
                        )),
                        KeyCode::Digit2 => Some(Action::ToggleFlag(
                            flags::SMOOTH_NORMALS,
                            "2. Normais Suaves do PLY (vs Normais de Cubo)",
                        )),
                        KeyCode::Digit3 => Some(Action::ToggleFlag(
                            flags::SHADOW_TERMINATOR_FIX,
                            "3. Correção do Shadow Terminator",
                        )),
                        KeyCode::Digit4 => Some(Action::ToggleFlag(
                            flags::DIFFUSE,
                            "4. Iluminação Difusa (Lambert)",
                        )),
                        KeyCode::Digit5 => Some(Action::ToggleFlag(
                            flags::SPECULAR,
                            "5. Iluminação Especular (Blinn-Phong)",
                        )),
                        KeyCode::Digit6 => Some(Action::ToggleFlag(
                            flags::SHADOWS,
                            "6. Sombras Projetadas na Octree (inShadow)",
                        )),
                        KeyCode::Digit7 => Some(Action::ToggleFlag(
                            flags::SOFT_SHADOWS,
                            "7. Soft Shadows Estocásticas (Monte Carlo)",
                        )),
                        KeyCode::Digit8 => Some(Action::ToggleFlag(
                            flags::REFLECTIONS,
                            "8. Reflexos & Refração Multi-Bounce",
                        )),
                        KeyCode::Digit9 => Some(Action::ToggleFlag(
                            flags::TAA,
                            "9. Acumulação Temporal (TAA) + Sub-pixel Jitter",
                        )),
                        KeyCode::Digit0 => Some(Action::ToggleFlag(
                            flags::TONE_MAPPING,
                            "0. Tone Mapping ACES Filmic",
                        )),
                        KeyCode::Minus => Some(Action::ToggleFlag(
                            flags::GAMMA_CORRECTION,
                            "-. Correção Gamma",
                        )),
                        KeyCode::KeyB => Some(Action::ToggleFlag(
                            flags::SHOW_BBOX,
                            "B. Contorno da Bounding Box (AABB)",
                        )),
                        KeyCode::KeyF => Some(Action::ToggleFlag(
                            flags::SHOW_FLOOR,
                            "F. Chão Reflexivo (Floor)",
                        )),
                        KeyCode::KeyL => Some(Action::ToggleFlag(
                            flags::SHOW_LIGHTS,
                            "L. Esferas das Fontes de Luz",
                        )),
                        KeyCode::KeyK => Some(Action::ToggleFlag(
                            flags::SHOW_FIBONACCI,
                            "K. Esfera de Fibonacci (10 Câmeras)",
                        )),
                        KeyCode::KeyG => Some(Action::ToggleGlass),
                        KeyCode::KeyM => Some(Action::SaveBookmarkCamera),
                        KeyCode::KeyV => Some(Action::RestoreBookmarkCamera),
                        KeyCode::BracketLeft => Some(Action::OctreeDepthDown),
                        KeyCode::BracketRight => Some(Action::OctreeDepthUp),
                        KeyCode::PageDown | KeyCode::Equal => Some(Action::NextPreset),
                        KeyCode::PageUp => Some(Action::PrevPreset),
                        KeyCode::KeyR => Some(Action::ResetAllFeatures),
                        _ => None,
                    };

                    if let Some(act) = single_press_action {
                        if let Some(vk_e) = self.vulkan_engine.as_mut() {
                            vk_e.process_keyboard(act, 0.0);
                        }
                        return;
                    }
                }

                if event.state == event::ElementState::Pressed {
                    self.keys_pressed.insert(keycode); // Anota que apertou
                } else {
                    self.keys_pressed.remove(&keycode); // Anota que soltou
                }
            }
            _ => (),
        }
    }

    fn device_event(
        &mut self,
        _event_loop: &event_loop::ActiveEventLoop,
        _device_id: event::DeviceId,
        event: event::DeviceEvent,
    ) {
        match event {
            event::DeviceEvent::MouseMotion { delta } => {
                if !self.ui_mode {
                    if let Some(vk_e) = &mut self.vulkan_engine {
                        vk_e.process_mouse(delta.0 as f32, delta.1 as f32);
                    }
                }
            }
            event::DeviceEvent::MouseWheel { delta } => {
                let _ = delta;
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &event_loop::ActiveEventLoop) {
        if self.closing {
            debug!(target: "drop", "Iniciando processo de Drop");
            let _ = self.vulkan_engine.take();
            event_loop.exit();
        }
    }

    fn exiting(&mut self, _event_loop: &event_loop::ActiveEventLoop) {
        // Nao sei se vai exisir
    }
}
