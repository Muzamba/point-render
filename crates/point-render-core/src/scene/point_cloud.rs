use crate::resources::buffer;
use ash::vk;
use point_render_data as data;
use std::sync;
use tracing::info;

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Zeroable, bytemuck::Pod)]
pub struct CloudMeta {
    pub root_node_index: u32,
    pub full_size: f32,
    pub specular: f32,
    pub shininess: f32,
    pub center: [f32; 4],
    pub ambient: f32,
    pub point_offset: u32,
    pub point_count: u32,
    pub opacity: f32,
    pub ior: f32,
    pub is_glass: u32,
    pub max_depth: u32,
    pub double_sided: u32,
}

pub struct PointCloud {
    pub buffer_nodes: buffer::Buffer,
    pub data_nodes: Vec<data::octree::GpuNode>,
    pub buffer_points: buffer::Buffer,
    pub data_points: Vec<data::data::Point>,
    
    pub buffer_metas: buffer::Buffer,
    pub data_metas: Vec<CloudMeta>,
    pub metrics_list: Vec<data::octree::OctreeMetrics>,
}

impl PointCloud {
    pub fn new(vulkan_ctx: sync::Arc<crate::context::VulkanContext>, models: &[String]) -> anyhow::Result<Self> {
        let mut data_nodes = Vec::new();
        let mut data_points = Vec::new();
        let mut data_metas = Vec::new();
        let mut metrics_list = Vec::new();

        let mut clouds_to_load = Vec::new();
        if models.is_empty() {
            clouds_to_load.push(("assets/thai3.ply".to_string(), [0.0, 0.0, 0.0]));
        } else {
            for (i, path) in models.iter().enumerate() {
                clouds_to_load.push((path.clone(), [i as f32 * 1.5, 0.0, 0.0]));
            }
        }
        
        clouds_to_load.push(("assets/floor.ply".to_string(), [0.0, 0.0, 0.0]));

        for (cloud_idx, (file_path, center)) in clouds_to_load.into_iter().enumerate() {
            let linear_octree = match file_path.as_str() {
                "cube" => data::get_cube(),
                "sphere" => data::get_sphere(),
                "plane" | "diagonal" => data::get_plane(),
                _ => data::load_ply(&file_path),
            };
            metrics_list.push(linear_octree.metrics.clone());
            
            let node_offset = data_nodes.len() as u32;
            let point_offset = data_points.len() as u32;

            for mut node in linear_octree.nodes {
                if node.first_child_index != u32::MAX {
                    node.first_child_index += node_offset;
                }
                if node.point_count > 0 {
                    node.point_start_index += point_offset;
                }
                data_nodes.push(node);
            }

            let num_points = linear_octree.ordered_points.len() as u32;
            data_points.extend_from_slice(&linear_octree.ordered_points);

            let mut meta_full_size = 1.0;
            let mut meta_center = center;
            let mut specular = 0.5;
            let mut shininess = 32.0;
            let mut opacity = 1.0;
            let mut ior = 1.0;
            let mut is_glass = 0;
            let max_depth = linear_octree.metrics.max_depth_reached.max(1);
            let double_sided = if file_path == "plane"
                || file_path == "diagonal"
                || file_path.contains("flores")
            {
                1
            } else {
                0
            };

            if file_path.contains("floor") {
                meta_full_size = 20.0; // Tamanho físico do piso gerado
                meta_center[1] = 9.5;
                specular = 0.55;
            } else if cloud_idx > 0 && file_path == "sphere" {
                // Esfera dielétrica auxiliar suspensa acima do piso (y = -0.5)
                meta_full_size = 0.62;
                meta_center = [0.38, 0.06, 0.32];
                specular = 0.9;
                shininess = 64.0;
                opacity = 0.96;
                ior = 1.5;
                is_glass = 1;
            }

            data_metas.push(CloudMeta {
                root_node_index: node_offset,
                full_size: meta_full_size,
                specular,
                shininess,
                center: [meta_center[0], meta_center[1], meta_center[2], 0.0],
                ambient: 0.1,
                point_offset,
                point_count: num_points,
                opacity,
                ior,
                is_glass,
                max_depth,
                double_sided,
            });
        }

        let size_nodes = (std::mem::size_of::<data::octree::GpuNode>() * data_nodes.len()) as u64;
        let buffer_nodes = buffer::Buffer::new(
            vulkan_ctx.clone(),
            size_nodes,
            vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::TRANSFER_DST,
            gpu_allocator::MemoryLocation::GpuOnly,
            "buffer nodes",
        )?;

        let size_points = (std::mem::size_of::<data::data::Point>() * data_points.len()) as u64;
        let buffer_points = buffer::Buffer::new(
            vulkan_ctx.clone(),
            size_points,
            vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::TRANSFER_DST,
            gpu_allocator::MemoryLocation::GpuOnly,
            "buffer points",
        )?;

        let size_metas = (std::mem::size_of::<CloudMeta>() * data_metas.len()) as u64;
        let buffer_metas = buffer::Buffer::new(
            vulkan_ctx.clone(),
            size_metas,
            vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::TRANSFER_DST,
            gpu_allocator::MemoryLocation::CpuToGpu,
            "buffer metas",
        )?;

        Ok(Self {
            buffer_nodes,
            data_nodes,
            buffer_points,
            data_points,
            buffer_metas,
            data_metas,
            metrics_list,
        })
    }

    pub fn print_metrics_report(&self) {
        use std::fmt::Write;
        let total_pts_mb = (self.buffer_points.size as f64) / (1024.0 * 1024.0);
        let total_nodes_mb = (self.buffer_nodes.size as f64) / (1024.0 * 1024.0);
        let total_metas_kb = (self.buffer_metas.size as f64) / 1024.0;

        let mut report = String::new();
        let _ = writeln!(
            report,
            "\n================== RELATÓRIO DE CONSTRUÇÃO DA LINEAR OCTREE =================="
        );
        for m in &self.metrics_list {
            let pts_mb = (m.points_vram_bytes as f64) / (1024.0 * 1024.0);
            let nodes_mb = (m.nodes_vram_bytes as f64) / (1024.0 * 1024.0);
            let ratio_pct = if m.points_vram_bytes > 0 {
                (m.nodes_vram_bytes as f64 / m.points_vram_bytes as f64) * 100.0
            } else {
                0.0
            };
            let _ = writeln!(
                report,
                "Modelo: {} | Pontos: {} | Nós Totais: {} (Internos: {}, Folhas Ocupadas: {}, Folhas Vazias: {}) | Profundidade: {}",
                m.source_name, m.total_points, m.total_nodes, m.internal_nodes, m.leaf_nodes, m.empty_nodes, m.max_depth_reached
            );
            let _ = writeln!(
                report,
                "  -> Tempos (ms): Leitura PLY = {:.2} ms | Morton Code (63-bit) = {:.2} ms | Ordenação Z-Order = {:.2} ms | Subdivisão Octree = {:.2} ms | Total = {:.2} ms",
                m.load_ms, m.morton_ms, m.sort_ms, m.tree_build_ms, m.total_ms
            );
            let _ = writeln!(
                report,
                "  -> Memória VRAM: PointBuffer = {:.2} MB ({} B/pt) | NodeBuffer = {:.2} MB ({} B/nó, {:.1}% do PointBuffer)",
                pts_mb,
                std::mem::size_of::<data::data::Point>(),
                nodes_mb,
                std::mem::size_of::<data::octree::GpuNode>(),
                ratio_pct
            );
        }
        let _ = writeln!(
            report,
            "VRAM Total Alocada na Cena ({} nuvens): PointBuffer = {:.2} MB | NodeBuffer = {:.2} MB | MetaBuffer = {:.2} KB | Total = {:.2} MB",
            self.data_metas.len(),
            total_pts_mb,
            total_nodes_mb,
            total_metas_kb,
            total_pts_mb + total_nodes_mb + (total_metas_kb / 1024.0)
        );

        let _ = writeln!(report, "\n--- Tabela Markdown: ---");
        let _ = writeln!(
            report,
            "| Modelo | Pontos | Nós Totais | Internos / Folhas | Leitura (ms) | Morton (ms) | Sort (ms) | Build (ms) | VRAM Pontos (MB) | VRAM Nós (MB) |"
        );
        let _ = writeln!(
            report,
            "| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: |"
        );
        for m in &self.metrics_list {
            let pts_mb = (m.points_vram_bytes as f64) / (1024.0 * 1024.0);
            let nodes_mb = (m.nodes_vram_bytes as f64) / (1024.0 * 1024.0);
            let _ = writeln!(
                report,
                "| `{}` | {} | {} | {} / {} | {:.2} | {:.2} | {:.2} | {:.2} | {:.2} | {:.2} |",
                m.source_name,
                m.total_points,
                m.total_nodes,
                m.internal_nodes,
                m.leaf_nodes,
                m.load_ms,
                m.morton_ms,
                m.sort_ms,
                m.tree_build_ms,
                pts_mb,
                nodes_mb
            );
        }

        let _ = writeln!(report, "\n--- Linhas LaTeX: ---");
        let _ = writeln!(
            report,
            "% Modelo & Pontos & Nós Totais & Internos/Folhas & Leitura (ms) & Morton (ms) & Sort (ms) & Build (ms) & VRAM Pts (MB) & VRAM Nós (MB) \\\\"
        );
        for m in &self.metrics_list {
            let pts_mb = (m.points_vram_bytes as f64) / (1024.0 * 1024.0);
            let nodes_mb = (m.nodes_vram_bytes as f64) / (1024.0 * 1024.0);
            let escaped_name = m.source_name.replace('_', "\\_");
            let _ = writeln!(
                report,
                "\\texttt{{{}}} & {} & {} & {}/{} & {:.2} & {:.2} & {:.2} & {:.2} & {:.2} & {:.2} \\\\",
                escaped_name,
                m.total_points,
                m.total_nodes,
                m.internal_nodes,
                m.leaf_nodes,
                m.load_ms,
                m.morton_ms,
                m.sort_ms,
                m.tree_build_ms,
                pts_mb,
                nodes_mb
            );
        }
        let _ = write!(
            report,
            "================================================================================"
        );

        info!("{}", report);
    }

    pub fn at_begin(&mut self) {
        self.print_metrics_report();
        self.buffer_nodes.copy_mem_points(&self.data_nodes);
        self.buffer_points.copy_mem_points(&self.data_points);
        self.buffer_metas.copy_mem_points(&self.data_metas);
    }
}
