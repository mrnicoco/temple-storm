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

/// One piece of a pre-fractured boulder (scene/fracture.py): mesh, hull points, offset in the boulder's frame.
#[derive(Clone)]
pub struct FracPart { pub mesh: usize, pub hull: Vec<Vec3>, pub off: Vec3, pub subs: Vec<FracPart> }
pub struct FracVariant { pub whole: FracPart, pub frags: Vec<FracPart> }

/// A boulder or fragment that can break (v11 Phase 8): level 0 = whole, 1 = fragment, 2 = sub-fragment.
pub struct Frac {
    pub body: RigidBodyHandle, pub col: ColliderHandle, pub mesh: usize, pub r: f32, pub level: u32, pub k_rupture: f32,
    pub variant: usize, pub off_u: Vec3, pub subs: Vec<FracPart>, pub born: f32, pub prev_v: Vec3, pub last_chip: f32, pub frozen: bool,
}

/// Contact-force events, collected during the step and processed after it (no world calls inside the callback).
#[derive(Default)]
struct Collector(std::sync::Mutex<Vec<(ColliderHandle, ColliderHandle, f32, Option<Vec3>)>>);
impl EventHandler for Collector {
    fn handle_collision_event(&self, _: &RigidBodySet, _: &ColliderSet, _: CollisionEvent, _: Option<&ContactPair>) {}
    fn handle_contact_force_event(&self, _dt: Real, _: &RigidBodySet, colliders: &ColliderSet, cp: &ContactPair, force: Real) {
        let pt = cp.find_deepest_contact().and_then(|(_, c)| colliders.get(cp.collider1).map(|c1| c1.position().transform_point(c.local_p1)));
        self.0.lock().unwrap().push((cp.collider1, cp.collider2, force, pt));
    }
    fn handle_soft_body_tear_event(&self, _: &SoftBodySet, _: &SoftBodyTearEvent) {}
}

const FRAC_K1: f32 = 30.0;      // rupture of a whole boulder: contact force / weight
const FRAC_K2: f32 = 45.0;      // second rupture of a large fragment
const FRAC_LIVE: usize = 260;   // beyond, the oldest resting debris become fixed
pub const DMG_MAX: usize = 96;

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
    pub variants: Vec<FracVariant>,
    pub frac: Vec<Frac>,            // live and frozen fracturable pieces (whole boulders and debris)
    events: Collector,
    pub time: f32,
    temple_cols: std::collections::HashSet<ColliderHandle>,
    pub damage: Vec<[f32; 4]>,      // scars on the temple: centre, radius (v11 DMG, at most 96)
    dmg_next: usize,
    pub ruptures: usize,
    /// Effects for the particles: (position, size, kind) — 0 rupture of a whole boulder, 1 of a fragment, 2 chip on the temple.
    pub effects: Vec<(Vec3, f32, u8, f32)>,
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
            acc: 0.0, next_wave: 9.0, auto_waves: std::env::var("TEMPLE_NOWAVES").is_err(), lowered: 0, trample: vec![0; 256 * 256], trample_timer: 0.0, trample_dirty: false,
            variants: load_variants(scene), frac: Vec::new(), events: Collector::default(), time: 0.0, temple_cols: Default::default(), damage: Vec::new(), dmg_next: 0, ruptures: 0, effects: Vec::new() };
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
        self.frac.clear(); self.temple_cols.clear(); self.damage.clear(); self.dmg_next = 0; self.ruptures = 0;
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
            let ch = self.world.colliders.insert_with_parent(cb.translation(c).friction(0.85).restitution(0.04).density(2.4), h, &mut self.world.bodies);
            self.temple_cols.insert(ch);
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
    pub fn release(&mut self, n: usize) { self.release_in(n, -56.0, -46.0); }
    pub fn release_in(&mut self, n: usize, z_min: f32, z_max: f32) {
        for i in 0..n {
            let (x, z, r) = (self.rng.range(-6.0, 6.0), self.rng.range(z_min, z_max), self.rng.range(1.1, 2.1));
            let (tx, tz) = (self.rng.range(-5.0, 5.0), -4.0);
            let d = ((tx - x) * (tx - x) + (tz - z) * (tz - z)).sqrt(); let sp = self.rng.range(9.0, 12.5);
            let y = self.height_at(x, z) + r + 0.6 + i as f32 * 0.3;
            self.spawn(Vec3::new(x, y, z), r, Vec3::new((tx - x) / d * sp, 0.0, (tz - z) / d * sp));
        }
    }

    pub fn spawn(&mut self, p: Vec3, r: f32, vel: Vec3) {
        if !self.variants.is_empty() { return self.spawn_frac(p, r, vel); }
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

    /// v11 spawnFracBoulder: a pre-fractured boulder, whole, ready to break.
    fn spawn_frac(&mut self, p: Vec3, r: f32, vel: Vec3) {
        let vi = (self.rng.next() * self.variants.len() as f32) as usize % self.variants.len();
        let q = Quat::from_euler(glam::EulerRot::XYZ, self.rng.range(-0.3, 0.3), self.rng.range(0.0, 6.283), self.rng.range(-0.3, 0.3));
        let av = Vector::new(self.rng.range(-2.0, 2.0), self.rng.range(-1.0, 1.0), self.rng.range(-2.0, 2.0));
        let body = self.world.bodies.insert(RigidBodyBuilder::dynamic().pose(pose(p, q)).linvel(vel).angvel(av).ccd_enabled(true).angular_damping(0.02));
        let whole = self.variants[vi].whole.clone();
        let col = self.frac_collider(body, &whole.hull, r);
        self.frac.push(Frac { body, col, mesh: whole.mesh, r, level: 0, k_rupture: FRAC_K1, variant: vi, off_u: Vec3::ZERO, subs: Vec::new(),
            born: self.time, prev_v: vel, last_chip: -1.0, frozen: false });
        // at most 14 whole boulders, as v11
        let wholes: Vec<usize> = self.frac.iter().enumerate().filter(|(_, f)| f.level == 0).map(|(i, _)| i).collect();
        if wholes.len() > MAX_BOULDERS { let f = self.frac.remove(wholes[0]); self.world.remove_body_with_colliders(f.body, true); }
    }

    fn frac_collider(&mut self, body: RigidBodyHandle, hull: &[Vec3], r: f32) -> ColliderHandle {
        let pts: Vec<Vector> = hull.iter().map(|p| *p * r).collect();
        let cb = ColliderBuilder::convex_hull(&pts).unwrap_or_else(|| ColliderBuilder::ball(r * 0.4))
            .density(2.7).friction(0.9).restitution(0.15).active_events(ActiveEvents::CONTACT_FORCE_EVENTS);
        let ch = self.world.colliders.insert_with_parent(cb, body, &mut self.world.bodies);
        let m = self.world.bodies[body].mass();
        self.world.colliders[ch].set_contact_force_event_threshold(m * 9.81 * 6.0);   // moderate contacts too: scars (v11 Phase 9)
        ch
    }

    /// v11 rupture: the pieces take the boulder's place, orientation and velocity at their position, thrown from the contact.
    fn rupture(&mut self, idx: usize, force: f32, contact: Option<Vec3>) {
        let o = self.frac.remove(idx);
        let b = &self.world.bodies[o.body];
        let (t, q, lv, av, mass) = (b.translation(), *b.rotation(), b.linvel(), b.angvel(), b.mass());
        let dir = if o.prev_v.length_squared() > 0.04 { o.prev_v.normalize() } else { Vec3::NEG_Y };
        let hit = contact.unwrap_or(t + dir * o.r * 0.8);
        let parts: Vec<FracPart> = if o.level == 0 { self.variants[o.variant].frags.clone() } else { o.subs.clone() };
        let base = if o.level == 0 { Vec3::ZERO } else { o.off_u };
        let kick = (force / (mass * 9.81) / 25.0).clamp(0.6, 3.5);
        self.world.remove_body_with_colliders(o.body, true);
        for f in parts {
            let off = q * ((f.off - base) * o.r);
            let pos = t + off;
            let vel = lv + av.cross(off) + (pos - hit).normalize_or_zero() * kick * self.rng.range(0.6, 1.2);
            let body = self.world.bodies.insert(RigidBodyBuilder::dynamic().pose(pose(pos, q)).linvel(vel).angvel(av)
                .ccd_enabled(vel.length() > 8.0).linear_damping(0.05).angular_damping(0.15));
            let col = self.frac_collider(body, &f.hull, o.r);
            let k = if o.level == 0 && !f.subs.is_empty() { FRAC_K2 } else { 0.0 };
            self.frac.push(Frac { body, col, mesh: f.mesh, r: o.r, level: o.level + 1, k_rupture: k, variant: o.variant, off_u: f.off, subs: f.subs,
                born: self.time, prev_v: vel, last_chip: self.time, frozen: false });
        }
        self.ruptures += 1;
        self.effects.push((hit, o.r * if o.level == 0 { 2.2 } else { 1.1 }, if o.level == 0 { 0 } else { 1 }, 0.0));
        // debris stays until Reset: beyond the cap, the oldest resting pieces become fixed
        let mut live = self.frac.iter().filter(|f| !f.frozen).count();
        for f in self.frac.iter_mut() {
            if live <= FRAC_LIVE { break; }
            if !f.frozen && f.level > 0 && self.world.bodies[f.body].is_sleeping() { self.world.bodies[f.body].set_body_type(RigidBodyType::Fixed, false); f.frozen = true; live -= 1; }
        }
    }

    /// v11 addDamage: a scar on the temple at the contact, merged with a close one (which grows).
    fn add_damage(&mut self, p: Vec3, r: f32) {
        for d in self.damage.iter_mut() {
            if Vec3::new(d[0], d[1], d[2]).distance(p) < d[3].max(r) * 0.8 { d[3] = (d[3].max(r) * 1.1).min(0.7); return; }
        }
        if self.damage.len() < DMG_MAX { self.damage.push([p.x, p.y, p.z, r]); } else { self.damage[self.dmg_next] = [p.x, p.y, p.z, r]; }
        self.dmg_next = (self.dmg_next + 1) % DMG_MAX;
    }

    fn drain_events(&mut self) {
        let evs = std::mem::take(&mut *self.events.0.lock().unwrap());
        let mut pending: Vec<(ColliderHandle, f32, Option<Vec3>)> = Vec::new();
        for (c1, c2, force, pt) in evs {
            let (mine, other) = if self.frac.iter().any(|f| f.col == c1) { (c1, c2) } else { (c2, c1) };
            let Some(fi) = self.frac.iter().position(|f| f.col == mine) else { continue };
            let mass = self.world.bodies[self.frac[fi].body].mass();
            let ratio = force / (mass * 9.81);
            let on_temple = self.temple_cols.contains(&other);
            if on_temple { if let Some(p) = pt {
                // chip (v11 Phase 9): rate-limited; fragments only on hard hits
                let f = &mut self.frac[fi];
                if self.time - f.last_chip >= 0.25 && !(f.level > 0 && ratio < 10.0) {
                    f.last_chip = self.time;
                    let r = 0.1f32.max((ratio / 40.0).clamp(0.25, 1.0) * (f.r * 0.35).clamp(0.12, 0.5));
                    self.add_damage(p, r);
                    self.effects.push((p, r, 2, ratio));
                }
            } }
            let f = &self.frac[fi];
            if f.k_rupture > 0.0 && ratio >= f.k_rupture && (f.level == 0 || self.time - f.born > 0.08) && !pending.iter().any(|x| x.0 == mine) {
                pending.push((mine, force, pt));
            }
        }
        for (col, force, pt) in pending {
            if let Some(i) = self.frac.iter().position(|f| f.col == col) { self.rupture(i, force, pt); }
        }
    }

    /// Fixed 60 Hz steps (at most 3 per frame), automatic waves, and the trample texture.
    pub fn update(&mut self, dt: f32) {
        self.acc = (self.acc + dt).min(0.1);
        let mut steps = 0;
        while self.acc >= 1.0 / 60.0 && steps < 3 {
            for f in self.frac.iter_mut() { if !f.frozen { let v = self.world.bodies[f.body].linvel(); f.prev_v = v; } }
            let ev = std::mem::take(&mut self.events);
            self.world.step_with_events(&(), &ev);
            self.events = ev;
            self.time += 1.0 / 60.0; self.acc -= 1.0 / 60.0; steps += 1;
            self.drain_events();
        }
        if self.auto_waves {
            self.next_wave -= dt;
            if self.next_wave <= 0.0 { let n = (self.rng.range(1.0, 4.0) as usize).max(1); self.release(n); self.next_wave = self.rng.range(11.0, 18.0); }
        }
        // drop boulders that left the valley
        let gone: Vec<usize> = self.boulders.iter().enumerate().filter(|(_, b)| { let t = self.world.bodies[b.body].translation(); t.y < -30.0 || t.x.abs() > 64.0 || t.z.abs() > 64.0 }).map(|(i, _)| i).collect();
        for i in gone.into_iter().rev() { let b = self.boulders.remove(i); self.world.remove_body_with_colliders(b.body, true); }
        let gone: Vec<usize> = self.frac.iter().enumerate().filter(|(_, f)| { let t = self.world.bodies[f.body].translation(); t.y < -30.0 || t.x.abs() > 64.0 || t.z.abs() > 64.0 }).map(|(i, _)| i).collect();
        for i in gone.into_iter().rev() { let f = self.frac.remove(i); self.world.remove_body_with_colliders(f.body, true); }
        self.trample_timer += dt;
        if self.trample_timer >= 0.1 {
            let dec = (self.trample_timer * 255.0 / 12.0).round() as u8; self.trample_timer = 0.0;
            for v in self.trample.iter_mut() { if *v > 0 { *v = v.saturating_sub(dec.max(1)); self.trample_dirty = true; } }
            let mut stamps: Vec<(Vec3, f32)> = self.boulders.iter().map(|b| (self.world.bodies[b.body].translation(), b.r * 1.1)).collect();
            for f in &self.frac { let b = &self.world.bodies[f.body]; if !f.frozen && !b.is_sleeping() { stamps.push((b.translation(), if f.level == 0 { f.r * 1.1 } else { f.r * 0.4 })); } }
            for (t, r) in stamps {
                if t.y - r - self.height_at(t.x, t.z) > 0.35 { continue; }
                let n = 256.0f32; let (cx, cz) = ((t.x + T_HALF) / T_SIZE * n, (t.z + T_HALF) / T_SIZE * n); let rr = (r / T_SIZE * n).max(1.0);
                for j in (cz - rr).floor() as i32..=(cz + rr).ceil() as i32 { for i2 in (cx - rr).floor() as i32..=(cx + rr).ceil() as i32 {
                    if i2 < 0 || j < 0 || i2 >= 256 || j >= 256 { continue; }
                    if ((i2 as f32 - cx).powi(2) + (j as f32 - cz).powi(2)).sqrt() / rr < 1.0 { self.trample[j as usize * 256 + i2 as usize] = 255; self.trample_dirty = true; }
                } }
            }
        }
    }

    pub fn frac_model(&self, f: &Frac) -> Mat4 {
        let body = &self.world.bodies[f.body];
        Mat4::from_rotation_translation(*body.rotation(), body.translation()) * Mat4::from_scale(Vec3::splat(f.r))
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

/// Pre-fractured variants from the appended `boulders_frac_raw.glb` meshes: Boulder_X_whole, _frag_NN, _frag_NN_sub_MM.
fn load_variants(scene: &Scene) -> Vec<FracVariant> {
    use std::collections::BTreeMap;
    let mut v: BTreeMap<String, (Option<FracPart>, BTreeMap<u32, (Option<FracPart>, BTreeMap<u32, FracPart>)>)> = BTreeMap::new();
    for (i, m) in scene.meshes.iter().enumerate() {
        if m.kind != Kind::Frag { continue; }
        let parts: Vec<&str> = m.name.split('_').collect();       // Boulder, X, whole | frag, NN [, sub, MM]
        if parts.len() < 3 || parts[0] != "Boulder" { continue; }
        let nv = scene.indices[m.first_index as usize..(m.first_index + m.index_count) as usize].iter().copied().max().unwrap_or(0) as usize + 1;
        let step = if nv > 900 { nv.div_ceil(600) } else { 1 };
        let hull = (0..nv).step_by(step).map(|k| Vec3::from(scene.vertices[m.base_vertex as usize + k].p)).collect();
        let fp = FracPart { mesh: i, hull, off: m.model.w_axis.truncate(), subs: Vec::new() };
        let e = v.entry(parts[1].to_string()).or_default();
        if parts[2] == "whole" { e.0 = Some(fp); continue; }
        let Ok(n) = parts.get(3).unwrap_or(&"x").parse::<u32>() else { continue };
        let f = e.1.entry(n).or_default();
        if parts.len() >= 6 && parts[4] == "sub" { if let Ok(k) = parts[5].parse::<u32>() { f.1.insert(k, fp); } } else { f.0 = Some(fp); }
    }
    v.into_values().filter_map(|(whole, frags)| {
        let whole = whole?;
        let frags = frags.into_values().filter_map(|(f, subs)| { let mut f = f?; f.subs = subs.into_values().collect(); Some(f) }).collect();
        Some(FracVariant { whole, frags })
    }).collect()
}
