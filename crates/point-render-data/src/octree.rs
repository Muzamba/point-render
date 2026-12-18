use glam::Vec3;
use morton_encoding::morton_encode;
use std::time::Instant;

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Zeroable, bytemuck::Pod)]
pub struct GpuNode {
    // Indie onde começam os 8 filhos deste nó no array 'nodes'
    // Se for -1 (ou u32::MAX), significa que é uma folha
    pub first_child_index: u32,

    // Quantidade de pontos dentro deste nó (para renderizacao e debug)
    pub point_count: u32,

    // Índice incial no array de pontos reordenados (se for folha)
    pub point_start_index: u32,

    // Padding para alinhar com 16 bytes (padrão std430 do Vulkan/GLSL)
    // 4 + 4 + 4 = 12 bytes. Faltam 4 para 16
    pub _padding: u32,
}

#[derive(Debug, Clone, Default)]
pub struct OctreeMetrics {
    pub source_name: String,
    pub load_ms: f64,
    pub morton_ms: f64,
    pub sort_ms: f64,
    pub tree_build_ms: f64,
    pub total_ms: f64,
    pub total_points: usize,
    pub total_nodes: usize,
    pub internal_nodes: usize,
    pub leaf_nodes: usize,
    pub empty_nodes: usize,
    pub max_depth_reached: u32,
    pub points_vram_bytes: usize,
    pub nodes_vram_bytes: usize,
}

pub struct LinearOctree {
    pub nodes: Vec<GpuNode>,
    pub ordered_points: Vec<crate::data::Point>,
    pub metrics: OctreeMetrics,
}

struct BuildTask {
    node_index: usize,  // Qual nó estamos preenchendo no vetor 'nodes'
    range_start: usize, // Onde começa esse nó no vetor 'sorted_keys'
    range_end: usize,   // Onde termina
    depth: u32,
    morton_code: u64, // O código base deste nó(ex: prefixo 101)
}

pub fn build_linear_octree(
    points: &[crate::data::PointCalc],
    max_depth: u32,
) -> LinearOctree {
    if points.is_empty() {
        return LinearOctree {
            nodes: vec![],
            ordered_points: vec![],
            metrics: OctreeMetrics::default(),
        };
    }

    let t_morton_start = Instant::now();

    // 1. Achar a Bounding Box (Mínimo e Máximo) para normalizar
    let mut min = Vec3::splat(f32::MAX);
    let mut max = Vec3::splat(f32::MIN);
    for &p in points {
        min = min.min(p.position);
        max = max.max(p.position);
    }

    let size = (max - min).max_element() * 1.001;
    let resolution = 1 << 21; // 2.097.152 células por eixo

    // 2. Criar pares (MortonCode, IndiceOriginal)
    let mut keys: Vec<(u64, usize)> = points
        .iter()
        .enumerate()
        .map(|(i, &p)| {
            let normalized = (p.position - min) / size;
            let u = (normalized * (resolution as f32)).as_uvec3();
            let code = morton_encode([u.z, u.y, u.x]) as u64;
            (code, i)
        })
        .collect();

    let morton_ms = t_morton_start.elapsed().as_secs_f64() * 1000.0;
    let t_sort_start = Instant::now();

    // 3. Ordena pelos códigos de Morton (Z-Order)
    keys.sort_unstable_by_key(|(c, _)| *c);

    // 4. Reordenar os pontos originais baseado na ordenação Morton
    let ordered_points: Vec<crate::data::PointCalc> =
        keys.iter().map(|&(_, i)| points[i]).collect();

    let sort_ms = t_sort_start.elapsed().as_secs_f64() * 1000.0;
    let t_tree_start = Instant::now();

    // 5. Construir os Nós (Top-Down via busca binária nos prefixos de Morton)
    let mut nodes = Vec::new();
    let mut queue = std::collections::VecDeque::new();
    let mut max_depth_reached = 0u32;

    // Raiz
    nodes.push(GpuNode {
        first_child_index: u32::MAX,
        point_count: keys.len() as u32,
        point_start_index: 0,
        _padding: 0,
    });

    queue.push_back(BuildTask {
        node_index: 0,
        range_start: 0,
        range_end: keys.len(),
        depth: 0,
        morton_code: 0,
    });

    while let Some(task) = queue.pop_front() {
        max_depth_reached = max_depth_reached.max(task.depth);
        if task.depth >= max_depth {
            continue;
        }

        // --- SUBDIVISÃO ---
        let first_child_idx = nodes.len() as u32;
        nodes[task.node_index].first_child_index = first_child_idx;

        for _ in 0..8 {
            nodes.push(GpuNode {
                first_child_index: u32::MAX,
                point_count: 0,
                point_start_index: 0,
                _padding: 0,
            });
        }

        let shift = 63 - 3 * (task.depth + 1);
        let mut current_start = task.range_start;

        for i in 0_u64..8 {
            if current_start >= task.range_end {
                break;
            }

            let count = keys[current_start..task.range_end].partition_point(|k| {
                let p_code = k.0;
                let octant_bits = (p_code >> shift) & 0b111;
                octant_bits == i
            });

            if count > 0 {
                let child_idx = (first_child_idx as u64 + i) as usize;
                let child_range_end = current_start + count;

                nodes[child_idx].point_count = count as u32;
                nodes[child_idx].point_start_index = current_start as u32;

                queue.push_back(BuildTask {
                    node_index: child_idx,
                    range_start: current_start,
                    range_end: child_range_end,
                    depth: task.depth + 1,
                    morton_code: (task.morton_code << 3) | i,
                });

                current_start += count;
            }
        }
    }

    let ordered_points_final: Vec<crate::data::Point> = ordered_points
        .iter()
        .map(|p| crate::data::Point {
            position: [p.position.x, p.position.y, p.position.z, 1.0],
            mcv_data: p.mcv_data,
            padding: 0.0,
        })
        .collect();

    let tree_build_ms = t_tree_start.elapsed().as_secs_f64() * 1000.0;

    let mut internal_nodes = 0usize;
    let mut leaf_nodes = 0usize;
    let mut empty_nodes = 0usize;
    for n in &nodes {
        if n.first_child_index != u32::MAX {
            internal_nodes += 1;
        } else if n.point_count > 0 {
            leaf_nodes += 1;
        } else {
            empty_nodes += 1;
        }
    }

    let total_points = ordered_points_final.len();
    let total_nodes = nodes.len();
    let points_vram_bytes = total_points * std::mem::size_of::<crate::data::Point>();
    let nodes_vram_bytes = total_nodes * std::mem::size_of::<GpuNode>();

    LinearOctree {
        nodes,
        ordered_points: ordered_points_final,
        metrics: OctreeMetrics {
            source_name: String::new(),
            load_ms: 0.0,
            morton_ms,
            sort_ms,
            tree_build_ms,
            total_ms: morton_ms + sort_ms + tree_build_ms,
            total_points,
            total_nodes,
            internal_nodes,
            leaf_nodes,
            empty_nodes,
            max_depth_reached,
            points_vram_bytes,
            nodes_vram_bytes,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{ModelCentricVolumetricData, PointCalc};

    #[test]
    fn morton_octant_indices_match_gpu_bit_order() {
        let mut points = Vec::new();
        for sx in 0..2 {
            for sy in 0..2 {
                for sz in 0..2 {
                    let x = if sx == 0 { -1.0 } else { 1.0 };
                    let y = if sy == 0 { -1.0 } else { 1.0 };
                    let z = if sz == 0 { -1.0 } else { 1.0 };
                    points.push(PointCalc {
                        position: Vec3::new(x, y, z),
                        mcv_data: ModelCentricVolumetricData {
                            r_t: sx as f32,
                            g_t: sy as f32,
                            b_t: sz as f32,
                            r_a: x,
                            g_a: y,
                            b_a: z,
                            d: 0.0,
                        },
                    });
                }
            }
        }

        let tree = build_linear_octree(&points, 1);
        let root = tree.nodes[0];
        assert_ne!(root.first_child_index, u32::MAX);

        for sx in 0..2usize {
            for sy in 0..2usize {
                for sz in 0..2usize {
                    let expected_idx = sx | (sy << 1) | (sz << 2);
                    let child = tree.nodes[root.first_child_index as usize + expected_idx];
                    assert_eq!(child.point_count, 1, "octant ({sx},{sy},{sz}) should have 1 point");
                    let pt = tree.ordered_points[child.point_start_index as usize];
                    assert_eq!(pt.mcv_data.r_t, sx as f32);
                    assert_eq!(pt.mcv_data.g_t, sy as f32);
                    assert_eq!(pt.mcv_data.b_t, sz as f32);
                }
            }
        }
    }
}
