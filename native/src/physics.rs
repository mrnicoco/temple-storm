//! Physics (Phase 12.4): Rapier in native Rust. Terrain heightfield, the frozen temple, the loose pieces settled then
//! frozen onto their visible support, and the limestone boulders released in waves (v11 rules and numbers).
use glam::{Mat4, Quat, Vec3};
use rapier3d::prelude::*;

use crate::scene::{Kind, Scene};

const T_SIZE: f32 = 130.0;
const T_N: usize = 161;
const T_FN: usize = 641;
const T_HALF: f32 = T_SIZE / 2.0;
const T_STEP: f32 = T_SIZE / (T_N - 1) as f32;
const T_FSTEP: f32 = T_SIZE / (T_FN - 1) as f32;
const MAX_BOULDERS: usize = 14;

pub struct Boulder { pub body: RigidBodyHandle, pub template: usize, pub shape: Mat4, pub r: f32 }

pub struct Loose { pub mesh: usize, pub body: RigidBodyHandle, local_center: Vec3 }

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f32 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 40) as f32 / (1u64 << 24) as f32 }
    fn range(&mut self, a: f32, b: f32) -> f32 { a + (b - a) * self.next() }
}

pub struct Physics {
    pub world: PhysicsWorld,
    grid: Vec<f32>,                 // physics heights, 161 x 161 (81 cm)
    fine: Vec<f32>,                 // rendered heights, 641 x 641 (20.3 cm)
    templates: Vec<(usize, Vec<Vec3>)>,   // mesh index, hull points (at most ~600)
    pub boulders: Vec<Boulder>,
    pub loose: Vec<Loose>,
    rng: Rng,
    acc: f32,
    pub next_wave: f32,
    pub auto_waves: bool,
    pub lowered: usize,
    pub trample: Vec<u8>,           // 256 x 256 world texture, recovers in ~12 s
    trample_timer: f32,
    pub trample_dirty: bool,
}

fn pose(t: Vec3, q: Quat) -> Pose { Pose::from_parts(t, q) }

impl Physics {
    pub fn new(scene: &Scene) -> Physics {
        // Heights from the terrain mesh: every vertex is a fine-grid point, every 4th one a physics grid point.
        let mut fine = vec![0.0f32; T_FN * T_FN];
        for m in scene.meshes.iter().filter(|m| m.kind == Kind::Terrain) {
            let nv = scene.indices[m.first_index as usize..(m.first_index + m.index_count) as usize].iter().copied().max().unwrap_or(0) as usize + 1;
            for v in &scene.vertices[m.base_vertex as usize..m.base_vertex as usize + nv] {
                let p = m.model.transform_point3(Vec3::from(v.p));
                let fx = (((p.x + T_HALF) / T_FSTEP).round() as i64).clamp(0, T_FN as i64 - 1) as usize;
                let fz = (((p.z + T_HALF) / T_FSTEP).round() as i64).clamp(0, T_FN as i64 - 1) as usize;
                fine[fz * T_FN + fx] = p.y;
            }
        }
        let mut grid = vec![0.0f32; T_N * T_N];
        for gz in 0..T_N { for gx in 0..T_N { grid[gz * T_N + gx] = fine[gz * 4 * T_FN + gx * 4]; } }
        let templates = scene.meshes.iter().enumerate().filter(|(_, m)| m.kind == Kind::Rock).map(|(i, m)| {
            let n = m.index_count as usize;
            let nv = scene.indices[m.first_index as usize..m.first_index as usize + n].iter().copied().max().unwrap_or(0) as usize + 1;
            let step = if nv > 900 { nv.div_ceil(600) } else { 1 };
            let pts = (0..nv).step_by(step).map(|k| Vec3::from(scene.vertices[m.base_vertex as usize + k].p)).collect();
            (i, pts)
        }).collect();
        let mut ph = Physics { world: PhysicsWorld::new(), grid, fine, templates, boulders: Vec::new(), loose: Vec::new(), rng: Rng(0x2545F4914F6CDD1D),
            acc: 0.0, next_wave: 9.0, auto_waves: std::env::var("TEMPLE_NOWAVES").is_err(), lowered: 0, trample: vec![0; 256 * 256], trample_timer: 0.0, trample_dirty: false };
        ph.build(scene);
        ph
    }

    pub fn height_at(&self, x: f32, z: f32) -> f32 {
        let gx = ((x + T_HALF) / T_STEP).clamp(0.0, T_N as f32 - 1.001); let gz = ((z + T_HALF) / T_STEP).clamp(0.0, T_N as f32 - 1.001);
        let (ix, iz) = (gx.floor() as usize, gz.floor() as usize); let (fx, fz) = (gx - ix as f32, gz - iz as f32);
        let h = |i: usize, j: usize| self.grid[j * T_N + i];
        let a = h(ix, iz) + (h(ix + 1, iz) - h(ix, iz)) * fx; let b = h(ix, iz + 1) + (h(ix + 1, iz + 1) - h(ix, iz + 1)) * fx;
        a + (b - a) * fz
    }
    fn fine_h(&self, x: f32, z: f32) -> f32 {
        let gx = ((x + T_HALF) / T_FSTEP).clamp(0.0, T_FN as f32 - 1.001); let gz = ((z + T_HALF) / T_FSTEP).clamp(0.0, T_FN as f32 - 1.001);
        let (ix, iz) = (gx.floor() as usize, gz.floor() as usize); let (fx, fz) = (gx - ix as f32, gz - iz as f32);
        let h = |i: usize, j: usize| self.fine[j * T_FN + i];
        let a = h(ix, iz) + (h(ix + 1, iz) - h(ix, iz)) * fx; let b = h(ix, iz + 1) + (h(ix + 1, iz + 1) - h(ix, iz + 1)) * fx;
        a + (b - a) * fz
    }

    /// Builds the world as v11 buildWorld: terrain, the static temple, the loose pieces settled for 150 steps, then frozen and
    /// lowered onto the visible ground (the physics boxes and coarse heightfield leave them hovering).
    pub fn build(&mut self, scene: &Scene) {
        self.world = PhysicsWorld::new();
        self.world.integration_parameters.dt = 1.0 / 60.0;
        self.boulders.clear(); self.loose.clear(); self.trample.fill(0); self.trample_dirty = true;
        let mut hs = Array2::new(T_N, T_N, vec![0.0; T_N * T_N]);
        for gz in 0..T_N { for gx in 0..T_N { hs[(gz, gx)] = self.grid[gz * T_N + gx]; } }
        self.world.colliders.insert(ColliderBuilder::heightfield(hs, Vector::new(T_SIZE, 1.0, T_SIZE)).friction(0.9).restitution(0.05));
        for (i, m) in scene.meshes.iter().enumerate() {
            if !matches!(m.kind, Kind::Temple | Kind::Loose) { continue; }
            let (_, q, t) = m.model.to_scale_rotation_translation();
            let rb = if m.kind == Kind::Temple { RigidBodyBuilder::fixed() } else { RigidBodyBuilder::dynamic().linear_damping(0.04).angular_damping(0.3) };
            let h = self.world.bodies.insert(rb.pose(pose(t, q)));
            let e = Vec3::new(m.ext[0], m.ext[1], m.ext[2]);
            let c = m.local_center;
            let cb = if m.name.starts_with("Drum") { ColliderBuilder::cylinder(e.y, (e.x + e.z) / 2.0) } else { ColliderBuilder::cuboid(e.x, e.y, e.z) };
            self.world.colliders.insert_with_parent(cb.translation(c).friction(0.85).restitution(0.04).density(2.4), h, &mut self.world.bodies);
            if m.kind == Kind::Loose { self.loose.push(Loose { mesh: i, body: h, local_center: c }); }
        }
        for _ in 0..150 { self.world.step(); }
        // Freeze the loose pieces and lower them onto what they rest on (v11 Phase 10 review, simplified): on soil, drop until
        // about a third of the underside touches the rendered relief (at most 25 cm); on a stone, keep the exact contact.
        let mut lowered = 0;
        for l in &self.loose {
            let m = &scene.meshes[l.mesh];
            let body = &self.world.bodies[l.body];
            let pm = Mat4::from_rotation_translation(*body.rotation(), body.translation());
            let nv = scene.indices[m.first_index as usize..(m.first_index + m.index_count) as usize].iter().copied().max().unwrap_or(0) as usize + 1;
            let pts: Vec<Vec3> = (0..nv).step_by((nv / 400).max(1)).map(|k| pm.transform_point3(Vec3::from(scene.vertices[m.base_vertex as usize + k].p))).collect();
            let (lo, hi) = pts.iter().fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p.y), a.1.max(p.y)));
            let band = lo + ((hi - lo) * 0.12).max(0.05);
            let centre = pm.transform_point3(l.local_center);
            let ray = Ray::new(Vector::new(centre.x, lo + 0.05, centre.z), Vector::new(0.0, -1.0, 0.0));
            let qp = self.world.query_pipeline_with_filter(QueryFilter::default().exclude_rigid_body(l.body));
            let on_stone = qp.cast_ray(&ray, 0.4, true).map(|(h, _)| self.world.colliders[h].parent().is_some()).unwrap_or(false);
            let mut gaps: Vec<f32> = pts.iter().filter(|p| p.y <= band).map(|p| p.y - self.fine_h(p.x, p.z)).collect();
            gaps.sort_by(|a, b| a.partial_cmp(b).unwrap());
            if gaps.is_empty() || on_stone { continue; }
            let gap = (gaps[0] + 0.25).min(gaps[0].max(gaps[gaps.len() / 3]));
            if gap > 0.008 && gap < 0.8 {
                let b = &mut self.world.bodies[l.body]; let t = b.translation();
                b.set_translation(Vector::new(t.x, t.y - gap + 0.004, t.z), false);
                lowered += 1;
            }
        }
        for l in &self.loose { self.world.bodies[l.body].set_body_type(RigidBodyType::Fixed, false); }
        self.lowered = lowered;
        self.next_wave = 9.0;
    }

    /// v11 releaseBoulders: n boulders from the north slope, rolling towards the temple at 9-12.5 m/s.
    pub fn release(&mut self, n: usize) {
        for i in 0..n {
            let (x, z, r) = (self.rng.range(-6.0, 6.0), self.rng.range(-56.0, -46.0), self.rng.range(1.1, 2.1));
            let (tx, tz) = (self.rng.range(-5.0, 5.0), -4.0);
            let d = ((tx - x) * (tx - x) + (tz - z) * (tz - z)).sqrt(); let sp = self.rng.range(9.0, 12.5);
            let y = self.height_at(x, z) + r + 0.6 + i as f32 * 0.3;
            self.spawn(Vec3::new(x, y, z), r, Vec3::new((tx - x) / d * sp, 0.0, (tz - z) / d * sp));
        }
    }

    pub fn spawn(&mut self, p: Vec3, r: f32, vel: Vec3) {
        let ti = (self.rng.next() * self.templates.len() as f32) as usize % self.templates.len();
        let shape = Mat4::from_rotation_x(self.rng.range(-0.3, 0.3)) * Mat4::from_rotation_y(self.rng.range(0.0, 6.283)) * Mat4::from_scale(Vec3::splat(r));
        let pts: Vec<Vector> = self.templates[ti].1.iter().map(|q| shape.transform_point3(*q)).collect();
        let av = Vector::new(self.rng.range(-2.0, 2.0), self.rng.range(-1.0, 1.0), self.rng.range(-2.0, 2.0));
        let h = self.world.bodies.insert(RigidBodyBuilder::dynamic().translation(p).linvel(vel).angvel(av).ccd_enabled(true).angular_damping(0.02));
        let cb = ColliderBuilder::convex_hull(&pts).unwrap_or_else(|| ColliderBuilder::ball(r));
        self.world.colliders.insert_with_parent(cb.density(2.7).friction(0.9).restitution(0.18), h, &mut self.world.bodies);
        self.boulders.push(Boulder { body: h, template: self.templates[ti].0, shape, r });
        while self.boulders.len() > MAX_BOULDERS {
            let b = self.boulders.remove(0);
            self.world.remove_body_with_colliders(b.body, true);
        }
    }

    /// Fixed 60 Hz steps (at most 3 per frame), automatic waves, and the trample texture.
    pub fn update(&mut self, dt: f32) {
        self.acc = (self.acc + dt).min(0.1);
        let mut steps = 0;
        while self.acc >= 1.0 / 60.0 && steps < 3 { self.world.step(); self.acc -= 1.0 / 60.0; steps += 1; }
        if self.auto_waves {
            self.next_wave -= dt;
            if self.next_wave <= 0.0 { let n = (self.rng.range(1.0, 4.0) as usize).max(1); self.release(n); self.next_wave = self.rng.range(11.0, 18.0); }
        }
        // drop boulders that left the valley
        let gone: Vec<usize> = self.boulders.iter().enumerate().filter(|(_, b)| { let t = self.world.bodies[b.body].translation(); t.y < -30.0 || t.x.abs() > 64.0 || t.z.abs() > 64.0 }).map(|(i, _)| i).collect();
        for i in gone.into_iter().rev() { let b = self.boulders.remove(i); self.world.remove_body_with_colliders(b.body, true); }
        self.trample_timer += dt;
        if self.trample_timer >= 0.1 {
            let dec = (self.trample_timer * 255.0 / 12.0).round() as u8; self.trample_timer = 0.0;
            for v in self.trample.iter_mut() { if *v > 0 { *v = v.saturating_sub(dec.max(1)); self.trample_dirty = true; } }
            for i in 0..self.boulders.len() {
                let b = &self.boulders[i]; let t = self.world.bodies[b.body].translation(); let r = b.r * 1.1;
                if t.y - r - self.height_at(t.x, t.z) > 0.35 { continue; }
                let n = 256.0; let (cx, cz) = ((t.x + T_HALF) / T_SIZE * n, (t.z + T_HALF) / T_SIZE * n); let rr = (r / T_SIZE * n).max(1.0);
                for j in (cz - rr).floor() as i32..=(cz + rr).ceil() as i32 { for i2 in (cx - rr).floor() as i32..=(cx + rr).ceil() as i32 {
                    if i2 < 0 || j < 0 || i2 >= 256 || j >= 256 { continue; }
                    if ((i2 as f32 - cx).powi(2) + (j as f32 - cz).powi(2)).sqrt() / rr < 1.0 { self.trample[j as usize * 256 + i2 as usize] = 255; self.trample_dirty = true; }
                } }
            }
        }
    }

    pub fn boulder_model(&self, b: &Boulder) -> Mat4 {
        let body = &self.world.bodies[b.body];
        Mat4::from_rotation_translation(*body.rotation(), body.translation()) * b.shape
    }
    pub fn loose_model(&self, l: &Loose) -> Mat4 {
        let body = &self.world.bodies[l.body];
        Mat4::from_rotation_translation(*body.rotation(), body.translation())
    }
}
