pub mod data;
pub mod octree;
mod upscaling;

use core::f32;
use glam::Vec3;
use ply_rs::parser::Parser;
use ply_rs::ply::Property;
use std::fs::File;
use std::io::BufReader;
use std::time::Instant;

pub fn get_cube() -> octree::LinearOctree {
    let t0 = Instant::now();
    let points = data::Point::generate_test_cube_shell(512, 1.0);
    let load_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let mut tree = octree::build_linear_octree(&points, 9);
    tree.metrics.source_name = "cube (procedural 512³)".to_string();
    tree.metrics.load_ms = load_ms;
    tree.metrics.total_ms += load_ms;
    tree
}

pub fn get_sphere() -> octree::LinearOctree {
    let t0 = Instant::now();
    let points = data::Point::generate_test_sphere_shell(2000, 1.0);
    let load_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let mut tree = octree::build_linear_octree(&points, 9);
    tree.metrics.source_name = "sphere (procedural 2000²)".to_string();
    tree.metrics.load_ms = load_ms;
    tree.metrics.total_ms += load_ms;
    tree
}

pub fn get_plane() -> octree::LinearOctree {
    let t0 = Instant::now();
    // 45x45 pontos uniformes (~64/sqrt(2)) num plano rotacionado nos 3 eixos, quantizados na Octree nível 6 (64³):
    let points = data::Point::generate_test_diagonal_plane(45, 1.0);
    let load_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let mut tree = octree::build_linear_octree(&points, 6);
    tree.metrics.source_name = "plane (diagonal 45² @ lvl 6)".to_string();
    tree.metrics.load_ms = load_ms;
    tree.metrics.total_ms += load_ms;
    tree
}

pub fn load_ply(path: &str) -> octree::LinearOctree {
    let t0 = Instant::now();
    let f = File::open(path).expect("Falha ao abrir o arquivo PLY");
    let mut f = BufReader::new(f);

    let p = Parser::<ply_rs::ply::DefaultElement>::new();
    let ply = p.read_ply(&mut f).expect("Falha ao ler o PLY");

    let vertex_element = ply
        .payload
        .get("vertex")
        .expect("Arquivo não tem vertices!");

    let extract_f32 = |prop: Option<&Property>| -> Option<f32> {
        match prop {
            Some(Property::Float(v)) => Some(*v),
            Some(Property::Double(v)) => Some(*v as f32),
            _ => None,
        }
    };

    let has_normals = vertex_element
        .first()
        .map(|v| v.contains_key("nx") && v.contains_key("ny") && v.contains_key("nz"))
        .unwrap_or(false);

    let mut min_pos = Vec3::splat(f32::MAX);
    let mut max_pos = Vec3::splat(f32::MIN);
    for vertex in vertex_element.iter() {
        let x = extract_f32(vertex.get("x")).unwrap_or(0.0);
        let y = extract_f32(vertex.get("y")).unwrap_or(0.0);
        let z = extract_f32(vertex.get("z")).unwrap_or(0.0);
        let p = Vec3::new(x, y, z);
        min_pos = min_pos.min(p);
        max_pos = max_pos.max(p);
    }
    let (bbox_center, extent) = if vertex_element.is_empty() {
        (Vec3::ZERO, Vec3::ZERO)
    } else {
        ((min_pos + max_pos) * 0.5, max_pos - min_pos)
    };

    let mut points = Vec::with_capacity(vertex_element.len());

    for vertex in vertex_element.iter() {
        let x = extract_f32(vertex.get("x")).unwrap_or(0.0);
        let y = extract_f32(vertex.get("y")).unwrap_or(0.0);
        let z = extract_f32(vertex.get("z")).unwrap_or(0.0);
        let pos = Vec3::new(x, y, z);

        let extract_color = |prop: Option<&Property>| -> f32 {
            match prop {
                Some(Property::UChar(v)) => (*v) as f32,
                Some(Property::Int(v)) => (*v).clamp(0, 255) as f32,
                Some(Property::UInt(v)) => (*v).min(255) as f32,
                Some(Property::Short(v)) => (*v).clamp(0, 255) as f32,
                Some(Property::UShort(v)) => (*v).min(255) as f32,
                Some(Property::Float(v)) => {
                    if *v <= 1.0 {
                        (*v * 255.0).clamp(0.0, 255.0)
                    } else {
                        (*v).clamp(0.0, 255.0)
                    }
                }
                _ => 200.0,
            }
        };

        let mut r_final = extract_color(vertex.get("red"));
        let mut g_final = extract_color(vertex.get("green"));
        let mut b_final = extract_color(vertex.get("blue"));

        r_final /= 255.0;
        g_final /= 255.0;
        b_final /= 255.0;

        let fallback_norm = if extent.y < 1e-4 {
            Vec3::Y
        } else {
            (pos - bbox_center).normalize_or(Vec3::Y)
        };

        let m_teste = if has_normals {
            let x_norm = extract_f32(vertex.get("nx")).unwrap_or(0.0);
            let y_norm = extract_f32(vertex.get("ny")).unwrap_or(0.0);
            let z_norm = extract_f32(vertex.get("nz")).unwrap_or(0.0);
            let raw_norm = Vec3::new(x_norm, y_norm, z_norm);
            if raw_norm.length_squared() > 1e-6 {
                raw_norm.normalize()
            } else {
                fallback_norm
            }
        } else {
            fallback_norm
        };
        points.push(crate::data::PointCalc {
            position: pos,
            mcv_data: crate::data::ModelCentricVolumetricData {
                r_t: r_final,
                g_t: g_final,
                b_t: b_final,
                r_a: m_teste.x,
                g_a: m_teste.y,
                b_a: m_teste.z,
                d: 0.0,
            },
        });
    }

    let load_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let mut tree = octree::build_linear_octree(&points, 10);
    tree.metrics.source_name = path.to_string();
    tree.metrics.load_ms = load_ms;
    tree.metrics.total_ms += load_ms;
    tree
}
