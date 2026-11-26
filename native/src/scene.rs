//! Loads the Blender scene (uncompressed GLB, see scene/undraco.py) into one vertex and one index buffer.
use glam::Mat4;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Vtx { pub p: [f32; 3], pub n: [f32; 3], pub c: [f32; 4], pub uv: [f32; 2] }

/// What a mesh is, which decides its material (matches the web viewer's name rules).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(i32)]
pub enum Kind { Temple = 0, Loose = 1, Terrain = 2, Cliff = 3, Brazier = 4, Coals = 5, Rock = 6, Frag = 7, Land = 8 }

/// `ext`: half size of the piece's own box (xyz) and 1 for drums (cylinders), for the exact edge wear of the granite.
/// `tint`: the small random colour shift of each stone (v11 aTint), here from a hash of its name.
pub struct Mesh { pub name: String, pub kind: Kind, pub model: Mat4, pub first_index: u32, pub index_count: u32, pub base_vertex: u32, pub ext: [f32; 4], pub tint: [f32; 3], pub center: glam::Vec3, pub radius: f32, pub local_center: glam::Vec3 }

fn name_rand(name: &str, salt: u64) -> f32 {
    let mut h: u64 = 0xcbf29ce484222325 ^ salt;
    for b in name.bytes() { h ^= b as u64; h = h.wrapping_mul(0x100000001b3); }
    h ^= h >> 33; h = h.wrapping_mul(0xff51afd7ed558ccd); h ^= h >> 33;
    (h >> 40) as f32 / (1u64 << 24) as f32
}

pub struct Scene { pub vertices: Vec<Vtx>, pub indices: Vec<u32>, pub meshes: Vec<Mesh> }

pub fn kind_of(name: &str, has_uv: bool) -> Option<Kind> {
    if name.starts_with("Boulder_") { return Some(Kind::Rock); }  // boulder library: templates, drawn only as spawned boulders
    if name.starts_with("Cliff_") { return Some(Kind::Cliff); }
    if name.starts_with("Terrain") { return Some(Kind::Terrain); }
    if name.starts_with("Brazier_") { return Some(if name.ends_with("_Coals") { Kind::Coals } else { Kind::Brazier }); }
    if name.starts_with("Drum_Fallen") || name.starts_with("Block_Stone") || !has_uv { return Some(Kind::Loose); }
    Some(Kind::Temple)
}

pub fn load(path: &str) -> Result<Scene, String> {
    let mut sc = Scene { vertices: Vec::new(), indices: Vec::new(), meshes: Vec::new() };
    load_into(&mut sc, path, None)?;
    Ok(sc)
}

/// Appends a GLB's meshes; `force` gives them all one kind (the pre-fractured boulders, Phase 12.4b).
pub fn load_into(sc: &mut Scene, path: &str, force: Option<Kind>) -> Result<(), String> {
    let data = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    let g = gltf::Gltf::from_slice(&data).map_err(|e| e.to_string())?;
    let blob = g.blob.as_deref().ok_or("GLB without binary chunk")?;
    for node in g.nodes() {
        let Some(mesh) = node.mesh() else { continue };
        let name = node.name().unwrap_or("").to_string();
        let model = Mat4::from_cols_array_2d(&node.transform().matrix());
        for prim in mesh.primitives() {
            let r = prim.reader(|_| Some(blob));
            let pos: Vec<[f32; 3]> = r.read_positions().ok_or("no positions")?.collect();
            let has_uv = r.read_tex_coords(0).is_some();
            let Some(kind) = force.or_else(|| kind_of(&name, has_uv)) else { continue };
            let nrm: Vec<[f32; 3]> = r.read_normals().map(|n| n.collect()).unwrap_or_else(|| vec![[0.0, 1.0, 0.0]; pos.len()]);
            let col: Vec<[f32; 4]> = r.read_colors(0).map(|c| c.into_rgba_f32().collect()).unwrap_or_else(|| vec![[1.0; 4]; pos.len()]);
            let uv: Vec<[f32; 2]> = r.read_tex_coords(0).map(|t| t.into_f32().collect()).unwrap_or_else(|| vec![[0.0; 2]; pos.len()]);
            let idx: Vec<u32> = r.read_indices().map(|i| i.into_u32().collect()).unwrap_or_else(|| (0..pos.len() as u32).collect());
            let base_vertex = sc.vertices.len() as u32;
            let first_index = sc.indices.len() as u32;
            for i in 0..pos.len() { sc.vertices.push(Vtx { p: pos[i], n: nrm[i], c: col[i], uv: uv[i] }); }
            sc.indices.extend_from_slice(&idx);
            let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
            for p in &pos { for a in 0..3 { lo[a] = lo[a].min(p[a]); hi[a] = hi[a].max(p[a]); } }
            let drum = if name.starts_with("Drum") { 1.0 } else { 0.0 };
            let ext = [(hi[0] - lo[0]) / 2.0, (hi[1] - lo[1]) / 2.0, (hi[2] - lo[2]) / 2.0, drum];
            let tk = 0.92 + name_rand(&name, 1) * 0.16;
            let tw = (name_rand(&name, 2) - 0.5) * 0.04;
            sc.meshes.push(Mesh { name: name.clone(), kind, model, first_index, index_count: idx.len() as u32, base_vertex, ext, tint: [tk + tw, tk, tk - tw],
                local_center: glam::Vec3::new((lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, (lo[2] + hi[2]) / 2.0),
                center: model.transform_point3(glam::Vec3::new((lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, (lo[2] + hi[2]) / 2.0)),
                radius: glam::Vec3::new(hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]).length() / 2.0 * model.x_axis.truncate().length().max(model.y_axis.truncate().length()) });
        }
    }
    Ok(())
}

/// v11 Phase 10 endless land: a mesh around the 130 m terrain out to ~1.5 km; its inner edge follows the terrain's heights,
/// then near hills, then ridged mountains from ~400 m. Same noise construction as v11 (value noise, fbm, ridged fbm).
pub fn add_land(sc: &mut Scene, height_at: impl Fn(f32, f32) -> f32) {
    const T_HALF: f32 = 65.0; const T_N: usize = 161; let t_step = 130.0 / 160.0;
    let hs = |x: f32, z: f32| { let s = (x * 127.1 + z * 311.7).sin() * 43758.5453; s - s.floor() };
    let vn = |x: f32, z: f32| { let (xi, zi) = (x.floor(), z.floor()); let (fx, fz) = (x - xi, z - zi);
        let (ux, uz) = (fx * fx * (3.0 - 2.0 * fx), fz * fz * (3.0 - 2.0 * fz));
        let l = |a: f32, b: f32, t: f32| a + (b - a) * t;
        l(l(hs(xi, zi), hs(xi + 1.0, zi), ux), l(hs(xi, zi + 1.0), hs(xi + 1.0, zi + 1.0), ux), uz) };
    let fbm = |x: f32, z: f32| { let (mut a, mut w, mut f) = (0.0, 0.5, 1.0); for _ in 0..4 { a += w * vn(x * f, z * f); w *= 0.5; f *= 2.03; } a };
    let ridge = |x: f32, z: f32| { let (mut a, mut w, mut f) = (0.0, 0.5, 1.0); for _ in 0..5 { a += w * (1.0 - (vn(x * f, z * f) * 2.0 - 1.0).abs()); w *= 0.5; f *= 2.1; } a };
    let ss = |a: f32, b: f32, x: f32| { let t = ((x - a) / (b - a)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) };
    let mut outer = Vec::new(); let (mut st, mut d) = (1.0f32, T_HALF); while d < 1500.0 { st *= 1.09; d += st; outer.push(d); }
    let mut xs: Vec<f32> = outer.iter().rev().map(|v| -v).collect();
    xs.extend((0..T_N).map(|i| -T_HALF + i as f32 * t_step)); xs.extend(outer.iter());
    let n = xs.len();
    let mut pos = vec![[0.0f32; 3]; n * n];
    for j in 0..n { for i in 0..n {
        let (x, z) = (xs[i], xs[j]); let m = x.abs().max(z.abs()); let d = (m - T_HALF).max(0.0);
        let he = height_at(x.clamp(-T_HALF, T_HALF), z.clamp(-T_HALF, T_HALF));
        let h = if d <= 0.001 { he - 0.02 } else { he + (3.0 - he) * ss(0.0, 120.0, d)
            + (fbm(x * 0.012, z * 0.012) - 0.35) * 28.0 * ss(10.0, 160.0, d)
            + (ridge(x * 0.0022 + 3.1, z * 0.0022 - 1.7) - 0.45).max(0.0).powf(1.5) * 620.0 * ss(350.0, 900.0, d) };
        pos[j * n + i] = [x, h, z];
    } }
    let mut idx: Vec<u32> = Vec::new();
    for j in 0..n - 1 { for i in 0..n - 1 {
        let (cx, cz) = ((xs[i] + xs[i + 1]) / 2.0, (xs[j] + xs[j + 1]) / 2.0);
        if cx.abs() < T_HALF && cz.abs() < T_HALF { continue; }             // the hole: the real terrain is there
        let a = (j * n + i) as u32; let (b, c) = (a + 1, a + n as u32); let e = c + 1;
        idx.extend_from_slice(&[a, c, b, b, c, e]);
    } }
    let mut nrm = vec![glam::Vec3::ZERO; n * n];
    for t in idx.chunks(3) {
        let (a, b, c) = (glam::Vec3::from(pos[t[0] as usize]), glam::Vec3::from(pos[t[1] as usize]), glam::Vec3::from(pos[t[2] as usize]));
        let f = (b - a).cross(c - a); for k in t { nrm[*k as usize] += f; }
    }
    let base_vertex = sc.vertices.len() as u32; let first_index = sc.indices.len() as u32;
    for k in 0..n * n { sc.vertices.push(Vtx { p: pos[k], n: nrm[k].normalize_or(glam::Vec3::Y).into(), c: [1.0; 4], uv: [0.0; 2] }); }
    sc.indices.extend_from_slice(&idx);
    sc.meshes.push(Mesh { name: "Land".into(), kind: Kind::Land, model: Mat4::IDENTITY, first_index, index_count: idx.len() as u32, base_vertex,
        ext: [1500.0, 700.0, 1500.0, 0.0], tint: [1.0; 3], center: glam::Vec3::ZERO, radius: 2200.0, local_center: glam::Vec3::ZERO });
}
