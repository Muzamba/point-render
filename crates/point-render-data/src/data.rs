use glam;

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Zeroable, bytemuck::Pod)]
pub struct ModelCentricVolumetricData {
    // Transmições
    pub r_t: f32,
    pub g_t: f32,
    pub b_t: f32,

    // Atenuações
    pub r_a: f32,
    pub g_a: f32,
    pub b_a: f32,

    // Difusão
    pub d: f32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Zeroable, bytemuck::Pod)]
pub struct Point {
    pub position: [f32; 4],
    pub mcv_data: ModelCentricVolumetricData,
    pub padding: f32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Zeroable, bytemuck::Pod)]
pub struct PointCalc {
    pub position: glam::Vec3,
    pub mcv_data: ModelCentricVolumetricData,
}

impl Point {
    pub fn generate_test_cube_shell(side_count: usize, side_length: f32) -> Vec<PointCalc> {
        let internal_side_count = side_count - 2;
        let mut points = Vec::with_capacity(side_count.pow(3) - internal_side_count.pow(3));

        let half_size = side_length / 2.0;

        for x in 0..side_count {
            for y in 0..side_count {
                for z in 0..side_count {
                    let is_edge = x == 0
                        || x == side_count - 1
                        || y == 0
                        || y == side_count - 1
                        || z == 0
                        || z == side_count - 1;
                    if !is_edge {
                        continue;
                    }

                    let x_norm = (x as f32 / side_count as f32) * 2.0 - 1.0;
                    let y_norm = (y as f32 / side_count as f32) * 2.0 - 1.0;
                    let z_norm = (z as f32 / side_count as f32) * 2.0 - 1.0;

                    let pos_vec = glam::vec4(
                        x_norm * half_size,
                        y_norm * half_size,
                        z_norm * half_size,
                        1.0,
                    );
                    let color_vec = glam::vec4(
                        x_norm * 0.5 + 0.5,
                        y_norm * 0.5 + 0.5,
                        z_norm * 0.5 + 0.5,
                        1.0,
                    );

                    let mut nx = 0.0;
                    let mut ny = 0.0;
                    let mut nz = 0.0;

                    if x == 0 {
                        nx = -1.0;
                    } else if x == side_count - 1 {
                        nx = 1.0
                    }
                    if y == 0 {
                        ny = -1.0;
                    } else if y == side_count - 1 {
                        ny = 1.0
                    }
                    if z == 0 {
                        nz = -1.0;
                    } else if z == side_count - 1 {
                        nz = 1.0
                    }

                    let norm = glam::vec3(nx, ny, nz).normalize_or(glam::Vec3::Y);

                    // let color_vec = glm::vec4(0.0, 1.0, 0.0, 1.0);
                    points.push(PointCalc {
                        position: glam::Vec3::new(pos_vec.x, pos_vec.y, pos_vec.z),
                        mcv_data: ModelCentricVolumetricData {
                            r_t: color_vec.x,
                            g_t: color_vec.y,
                            b_t: color_vec.z,
                            r_a: norm.x,
                            g_a: norm.y,
                            b_a: norm.z,
                            d: 0.0,
                        },
                        // padding: 0.0,
                        // color: [color_vec.x, color_vec.y, color_vec.z, color_vec.w],
                        // normal: [norm.x, norm.y, norm.z, 0.0],
                    });
                }
            }
        }
        points
    }

    pub fn generate_test_sphere_shell(resolution: usize, radius: f32) -> Vec<PointCalc> {
        let mut points = Vec::with_capacity(resolution * resolution);

        for i in 0..resolution {
            let lat = (i as f32 / (resolution - 1) as f32) * std::f32::consts::PI;
            for j in 0..resolution {
                let lon = (j as f32 / resolution as f32) * 2.0 * std::f32::consts::PI; // [0, 2PI) sem duplicar meridiano 0 == 2PI

                // Conversão Esférica -> Cartesiana
                let x = radius * lat.sin() * lon.cos();
                let y = radius * lat.cos();
                let z = radius * lat.sin() * lon.sin();

                // Normal da esfera é a própria posição normalizada
                let norm = glam::vec3(x, y, z).normalize_or(glam::Vec3::Y);

                let r = norm.x * 0.5 + 0.5;
                let g = norm.y * 0.5 + 0.5;
                let b = norm.z * 0.5 + 0.5;

                points.push(PointCalc {
                    position: glam::Vec3::new(x, y, z),
                    mcv_data: ModelCentricVolumetricData {
                        r_t: r,
                        g_t: g,
                        b_t: b,
                        r_a: norm.x,
                        g_a: norm.y,
                        b_a: norm.z,
                        d: 0.0,
                    },
                    // padding: 0.0,
                    // color: [r, g, b, 1.0],
                    // normal: [norm.x, norm.y, norm.z, 0.0],
                });
            }
        }
        points
    }

    pub fn generate_test_diagonal_plane(side_count: usize, side_length: f32) -> Vec<PointCalc> {
        let mut points = Vec::with_capacity(side_count * side_count);
        let denom = (side_count.saturating_sub(1).max(1)) as f32;
        let inv_sqrt2 = std::f32::consts::FRAC_1_SQRT_2;

        // Base ortonormal do plano rotacionado nos 3 eixos (X, Y, Z):
        // T1 = (-1/sqrt(2), 0, 1/sqrt(2)), T2 = (-0.5, 1/sqrt(2), -0.5), Normal = (0.5, 1/sqrt(2), 0.5)
        let t1 = glam::vec3(-inv_sqrt2, 0.0, inv_sqrt2);
        let t2 = glam::vec3(-0.5, inv_sqrt2, -0.5);
        let norm = glam::vec3(0.5, inv_sqrt2, 0.5).normalize();

        // Grade uniforme em plano inclinado; frestas decorrem da quantização na octree
        for i in 0..side_count {
            let u_norm = (i as f32) / denom;
            let u = (u_norm - 0.5) * side_length;

            for j in 0..side_count {
                let v_norm = (j as f32) / denom;
                let v = (v_norm - 0.5) * side_length;

                let pos = t1 * u + t2 * v;

                let r = 0.92 - 0.40 * u_norm;
                let g = 0.45 + 0.40 * v_norm;
                let b = 0.20 + 0.65 * u_norm;

                points.push(PointCalc {
                    position: pos,
                    mcv_data: ModelCentricVolumetricData {
                        r_t: r,
                        g_t: g,
                        b_t: b,
                        r_a: norm.x,
                        g_a: norm.y,
                        b_a: norm.z,
                        d: 0.0,
                    },
                });
            }
        }
        points
    }
}

struct AABB {
    pub min: glam::Vec3,
    pub max: glam::Vec3,
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
struct CompactNode {
    // indice do primeiro filho no array da camanda Inferior
    // Se for folha , isso pode/vai apontar para o indice do dado (ModelCentricVolumetricData)
    first_child_index: u32,

    // Macara de 8bits Quais filhos Existem
    // bit 0 = 1 -> Filho com final 000 existe.
    // bit 7 = 1 -> Filho com final 111 exites.
    pub valid_mask: u8,

    padding: [u8; 3], // Alinhamento de 4 bytes
}

pub struct LinearOctree {
    pub layers: Vec<Vec<CompactNode>>,
}

impl LinearOctree {
    pub fn new(sorted_morton_codes: &[u64]) -> Self {
        if sorted_morton_codes.is_empty() {
            return LinearOctree { layers: vec![] };
        }

        let mut layers = Vec::new();

        // A camada inicial contém os códigos das folhas (dados de cor/posição ficam indexados em vetor separado)
        let mut current_level_codes = sorted_morton_codes.to_vec();

        // Loop até sobrar apenas 1 nó (a Raiz) ou ficar vazio
        while !current_level_codes.is_empty() {
            let mut next_level_nodes = Vec::new(); // Nós pais que vamos criar
            let mut next_level_codes = Vec::new(); // Códigos desses pais

            let mut i = 0;
            while i < current_level_codes.len() {
                let child_code = current_level_codes[i];

                // 1. Quem é o pau desse nó? (Remove os ultimos 3 bits)
                let parent_code = child_code >> 3;

                // 2. Vamos encontrar todos os irmãos desse nó (que têm tem o mesmo pai)
                // Como o vetor esta ordenado, os imãos estão logo em seguida!
                let first_child_index = i as u32;
                let mut valid_mask = 0u8;

                // Loop para consumir todos os imãos consecutivos
                while i < current_level_codes.len() {
                    let current_code = current_level_codes[i];
                    let current_parent = current_code >> 3;

                    if current_parent != parent_code {
                        break;
                    }

                    // 3. Marca os bit correspondente a este filho na máscara do pai
                    // Os ultimos 3 bits do codigo do filho dizem qual octante ele é (0 a 7)
                    let octant = (current_code & 0b111) as u8;

                    valid_mask |= 1 << octant;

                    i += 1;
                }

                // 4. Criamos o Nó Pai
                let parent_node = CompactNode {
                    first_child_index,
                    valid_mask,
                    padding: [0; 3],
                };
                next_level_nodes.push(parent_node);
                next_level_codes.push(parent_code);
            }

            // Adiciona a camada de nós criada na árvore
            // OBS: Estamos contruindo de baixo para cima,
            // Depois vamos inverter a ordem das layers pra raiz ficar no indice 0
            layers.push(next_level_nodes);

            if (next_level_codes.len() == 1 && next_level_codes[0] == 0) {
                break;
            }
            current_level_codes = next_level_codes;
        }
        layers.reverse();

        Self { layers }
    }
}

// Tavelz aumentar para u64
fn expand_bits_32(mut x: u32) -> u32 {
    x &= 0x0000_03FF; // Corta para 10 bits (pois 10*3 = 30 bits, cabe em 32)
    x = (x | x << 16) & 0xFF00_00FF;
    x = (x | x << 8) & 0x0F00_F00F;
    x = (x | x << 4) & 0xC30C_30C3;
    x = (x | x << 2) & 0x4924_9249;
    x
}

fn expand_bits_64(mut x: u64) -> u64 {
    // Máscaras mágicas para u64
    x &= 0x0000_0000_001f_ffff; // Corta para 21 bits (pois 21*3 = 63 bits, cabe em 64)
    x = (x | x << 32) & 0x001f_0000_0000_ffff;
    x = (x | x << 16) & 0x001f_0000_ff00_00ff;
    x = (x | x << 8) & 0x100f_00f0_0f00_f00f;
    x = (x | x << 4) & 0x10c3_0c30_c30c_30c3;
    x = (x | x << 2) & 0x1249_2492_4924_9249;
    x
}

fn morton_encode_32(x: u32, y: u32, z: u32) -> u32 {
    // x | y << 1 | z << 2
    expand_bits_32(x) | (expand_bits_32(y) << 1) | (expand_bits_32(z) << 2)
}

fn morton_encode_64(x: u32, y: u32, z: u32) -> u64 {
    // Note que a entrada ainda é u32 (coordenada normalizada de 0 a 2 milhões),
    // mas a saída é u64.
    expand_bits_64(x as u64) | (expand_bits_64(y as u64) << 1) | (expand_bits_64(z as u64) << 2)
}

pub fn sort_points_by_morton(points: &mut [glam::Vec3]) {
    if points.is_empty() {
        return;
    }

    // 1. Achar o Bounding Box (Mínimo e Máximo) da nuvem inteira
    // Precisamos disso para mapear os floats do mundo real para inteiros de 0 a 1023
    let mut min = glam::Vec3::splat(f32::MAX);
    let mut max = glam::Vec3::splat(f32::MIN);

    for p in points.iter() {
        min = min.min(*p);
        max = max.max(*p);
    }

    // Evita divisap por zero se a nuvem for um ponto só ou um plana
    let extent = max - min;
    let max_axis = extent.x.max(extent.y).max(extent.z).max(1e-6);

    // 2. Usar rayon para ordenar em paralelo e in-place pelos códigos de Morton
    use rayon::prelude::*;

    points.par_sort_unstable_by(|a, b| {
        let norm_a = (*a - min) / max_axis;
        let xa = (norm_a.x * 1023.0).clamp(0.0, 1023.0) as u32;
        let ya = (norm_a.y * 1023.0).clamp(0.0, 1023.0) as u32;
        let za = (norm_a.z * 1023.0).clamp(0.0, 1023.0) as u32;
        let code_a = morton_encode_32(xa, ya, za);

        let norm_b = (*b - min) / max_axis;
        let xb = (norm_b.x * 1023.0).clamp(0.0, 1023.0) as u32;
        let yb = (norm_b.y * 1023.0).clamp(0.0, 1023.0) as u32;
        let zb = (norm_b.z * 1023.0).clamp(0.0, 1023.0) as u32;
        let code_b = morton_encode_32(xb, yb, zb);

        code_a.cmp(&code_b)
    });
}
