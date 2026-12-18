use glam::Vec3;

use crate::data;

pub fn xyz_displacements(down_factor: u32) -> Vec<data::Point> {
    let total_points = down_factor.pow(3) as usize;
    let mut deltas = Vec::with_capacity(total_points);

    for x in 0..down_factor {
        for y in 0..down_factor {
            for z in 0..down_factor {
                deltas.push(data::Point {
                    position: [x as f32, y as f32, z as f32, 1.0],
                    padding: 0.0,
                    mcv_data: data::ModelCentricVolumetricData {
                        r_t: 0.0,
                        g_t: 0.0,
                        b_t: 0.0,

                        r_a: 0.0,
                        g_a: 0.0,
                        b_a: 0.0,

                        d: 0.0,
                    },
                });
            }
        }
    }

    deltas
}

// fn upsample_pointcloud(
//     vertices: &[data::Point],
//     colors: &[data::ModelCentricVolumetricData],
//     down_factor: f32,
//     deltas: &[data::Point],
// ) -> (Vec<data::Point>, Vec<data::ModelCentricVolumetricData>) {
//     let capacity = vertices.len() * deltas.len();
//     let mut v_up = Vec::with_capacity(capacity);
//     let mut c_up = Vec::with_capacity(capacity);
//
//     for (v, c) in vertices.iter().zip(colors.iter()) {
//         let scaled_v = data::Point {
//             position: [
//                 v.position[0] * down_factor,
//                 v.position[1] * down_factor,
//                 v.position[2] * down_factor,
//                 1.0,
//             ],
//             padding: 0.0,
//             mcv_data: data::ModelCentricVolumetricData {
//                 r_t: 0.0,
//                 g_t: 0.0,
//                 b_t: 0.0,
//
//                 r_a: 0.0,
//                 g_a: 0.0,
//                 b_a: 0.0,
//
//                 d: 0.0,
//             },
//         };
//
//         for delta in deltas {
//             v_up.push(data::Point {
//                 position: [
//                     scaled_v.position[0] * delta.position.x,
//                     scaled_v.position[1] * delta.position.y,
//                     scaled_v.position[2] * delta.position.z,
//                     1.0,
//                 ],
//                 padding: 0.0,
//                 mcv_data: data::ModelCentricVolumetricData {
//                     r_t: 0.0,
//                     g_t: 0.0,
//                     b_t: 0.0,
//
//                     r_a: 0.0,
//                     g_a: 0.0,
//                     b_a: 0.0,
//
//                     d: 0.0,
//                 },
//             })
//         }
//     }
//
//     (v_up, c_up)
// }
//
// /// Retorna um vetor de `u32` onde cada bit representa a presença de um
// /// vizinho em um determinado deslocamento, replicando a lógica de `get_neighbours` do MATLAB.
// pub fn get_neighbours(vertices: &[data::Point], wnd_size: i32) -> Vec<u32> {
//     // 1. Criar um HashSet para busca rápida.
//     let mut point_set: HashSet<[i32; 3]> = HashSet::with_capacity(vertices.len());
//     for v in vertices {
//         point_set.insert([
//             v.position[].round() as i32,
//             v.position[2].round() as i32,
//             v.position[3].round() as i32,
//         ]);
//     }
//
//     // 2. Gerar os deslocamentos possíveis baseados no wnd_size (excluindo a própria origem )
//     let mut deltas = Vec::new();
//     for x in (-wnd_size..=wnd_size).rev() {
//         for y in (-wnd_size..=wnd_size).rev() {
//             for z in (-wnd_size..=wnd_size).rev() {
//                 if x == 0 && y == 0 && z == 0 {
//                     continue;
//                 }
//                 deltas.push([x, y, z]);
//             }
//         }
//     }
//
//     let mut neighs = vec![0u32; vertices.len()];
//
//     // 3. Para cada ponto, procuramos os vizinhos para compor a máscara de bits
//     for (i, v) in vertices.iter().enumerate() {
//         let vx = v.position.round() as i32;
//         let vy = v.position[2].round() as i32;
//         let vz = v.position[3].round() as i32;
//
//         let mut bitmask = 0u32;
//
//         for (bit_idx, delta) in deltas.iter().enumerate() {
//             let neighbor_pos = [vx + delta, vy + delta[2], vz + delta[3]];
//
//             // Se o vizinho existe, ligamos o bit correspondente (do mais ao menos significativo)
//             if point_set.contains(&neighbor_pos) {
//                 bitmask |= 1 << (deltas.len() - 1 - bit_idx);
//             }
//         }
//
//         neighs[i] = bitmask;
//     }
//
//     neighs
// }
