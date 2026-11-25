//! Loads the Blender scene (uncompressed GLB, see scene/undraco.py) into one vertex and one index buffer.
use glam::Mat4;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Vtx { pub p: [f32; 3], pub n: [f32; 3], pub c: [f32; 4], pub uv: [f32; 2] }

/// What a mesh is, which decides its material (matches the web viewer's name rules).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(i32)]
pub enum Kind { Temple = 0, Loose = 1, Terrain = 2, Cliff = 3, Brazier = 4 }

pub struct Mesh { pub name: String, pub kind: Kind, pub model: Mat4, pub first_index: u32, pub index_count: u32, pub base_vertex: u32 }

pub struct Scene { pub vertices: Vec<Vtx>, pub indices: Vec<u32>, pub meshes: Vec<Mesh> }

pub fn kind_of(name: &str, has_uv: bool) -> Option<Kind> {
    if name.starts_with("Boulder_") { return None; }           // boulder library: templates for Phase 12.4
    if name.starts_with("Cliff_") { return Some(Kind::Cliff); }
    if name.starts_with("Terrain") { return Some(Kind::Terrain); }
    if name.starts_with("Brazier_") { return Some(Kind::Brazier); }
    if name.starts_with("Drum_Fallen") || name.starts_with("Block_Stone") || !has_uv { return Some(Kind::Loose); }
    Some(Kind::Temple)
}

pub fn load(path: &str) -> Result<Scene, String> {
    let data = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    let g = gltf::Gltf::from_slice(&data).map_err(|e| e.to_string())?;
    let blob = g.blob.as_deref().ok_or("GLB without binary chunk")?;
    let mut sc = Scene { vertices: Vec::new(), indices: Vec::new(), meshes: Vec::new() };
    for node in g.nodes() {
        let Some(mesh) = node.mesh() else { continue };
        let name = node.name().unwrap_or("").to_string();
        let model = Mat4::from_cols_array_2d(&node.transform().matrix());
        for prim in mesh.primitives() {
            let r = prim.reader(|_| Some(blob));
            let pos: Vec<[f32; 3]> = r.read_positions().ok_or("no positions")?.collect();
            let has_uv = r.read_tex_coords(0).is_some();
            let Some(kind) = kind_of(&name, has_uv) else { continue };
            let nrm: Vec<[f32; 3]> = r.read_normals().map(|n| n.collect()).unwrap_or_else(|| vec![[0.0, 1.0, 0.0]; pos.len()]);
            let col: Vec<[f32; 4]> = r.read_colors(0).map(|c| c.into_rgba_f32().collect()).unwrap_or_else(|| vec![[1.0; 4]; pos.len()]);
            let uv: Vec<[f32; 2]> = r.read_tex_coords(0).map(|t| t.into_f32().collect()).unwrap_or_else(|| vec![[0.0; 2]; pos.len()]);
            let idx: Vec<u32> = r.read_indices().map(|i| i.into_u32().collect()).unwrap_or_else(|| (0..pos.len() as u32).collect());
            let base_vertex = sc.vertices.len() as u32;
            let first_index = sc.indices.len() as u32;
            for i in 0..pos.len() { sc.vertices.push(Vtx { p: pos[i], n: nrm[i], c: col[i], uv: uv[i] }); }
            sc.indices.extend_from_slice(&idx);
            sc.meshes.push(Mesh { name: name.clone(), kind, model, first_index, index_count: idx.len() as u32, base_vertex });
        }
    }
    Ok(sc)
}
