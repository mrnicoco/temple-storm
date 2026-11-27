//! Lightning (v11 Phase 6): a stepped leader grows down in ~0.25 s (branching, faint), then the return stroke and 2-4
//! restrikes flare the main channel. The flash lights the scene from the channel's direction (the hidden moon becomes the
//! flash, with its shadows), the sky, the rain and the fog. About every 20 s the temple itself is struck: chips, sparks,
//! steam, a glow at the impact and a scorch on the stone.
use glam::Vec3;

use crate::scene::Scene;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f32 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 40) as f32 / (1u64 << 24) as f32 }
    fn range(&mut self, a: f32, b: f32) -> f32 { a + (b - a) * self.next() }
}

/// One ribbon segment: a.xyz, appearance time; b.xyz, width (1 = main channel).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Seg { pub a: [f32; 4], pub b: [f32; 4] }

pub struct Strike { pub t: f32, pub pulses: Vec<f32>, pub power: f32, pub t_end: f32, pub mean: Vec3, pub target: Option<Vec3>, pub returned: bool }

pub struct Lightning {
    rng: Rng,
    next_strike: f32,
    temple_timer: f32,
    pub strike: Option<Strike>,
    pub segs: Vec<Seg>,
    pub segs_dirty: bool,
    pub flash: f32,
    pub bolt: [f32; 4],             // t, stroke, lead
    pub glow: f32,                  // light at the impact (v11 strikeLight)
    pub glow_pos: Vec3,
    pub impacts: Vec<Vec3>,         // temple impacts this frame (particles, scorch)
    caps: Vec<(Vec3, f32)>,         // capital tops (centre, top height), highest first
    height_at: Vec<f32>,
    pub frequent: bool,             // menu: 'Frequent lightning'
}

impl Lightning {
    pub fn new(scene: &Scene) -> Lightning {
        let mut caps: Vec<(Vec3, f32)> = scene.meshes.iter().filter(|m| m.name.starts_with("Block_Cap")).map(|m| {
            let top = m.center.y + m.ext[1] * m.model.y_axis.truncate().length();
            (m.center, top)
        }).collect();
        caps.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
        Lightning { rng: Rng(0xB01D_5EED), next_strike: 2.5, temple_timer: 16.0, strike: None, segs: Vec::new(), segs_dirty: false,
            flash: 0.0, bolt: [0.0; 4], glow: 0.0, glow_pos: Vec3::ZERO, impacts: Vec::new(), caps, height_at: Vec::new(), frequent: false }
    }

    fn leader(&mut self, top: Vec3, bottom: Vec3) -> (Vec<(Vec3, Vec3, f32, f32)>, f32) {
        let mut segs: Vec<(Vec3, Vec3, f32, f32)> = Vec::new();
        let total = top.distance(bottom); let step_t = 0.2 * 3.2 / total;   // ~0.2 s to reach the ground
        fn push(r: &mut Rng, segs: &mut Vec<(Vec3, Vec3, f32, f32)>, a: Vec3, b: Vec3, tt: f32, w: f32) {   // tortuous: three jittered sub-segments
            let len = a.distance(b); let mut p0 = a;
            for k in 1..=3 {
                let q = if k == 3 { b } else { a.lerp(b, k as f32 / 3.0) + Vec3::new(r.range(-1.0, 1.0), r.range(-1.0, 1.0), r.range(-1.0, 1.0)) * len * 0.12 };
                segs.push((p0, q, tt, w)); p0 = q;
            }
        }
        fn branch(r: &mut Rng, segs: &mut Vec<(Vec3, Vec3, f32, f32)>, p0: Vec3, d0: Vec3, t0: f32, level: f32, step_t: f32) {
            let (mut q0, mut d, mut tt) = (p0, d0, t0);
            let n = (r.range(3.0, 9.0) / level).round() as usize;
            for _ in 0..n {
                d = (d * 0.6 + Vec3::new(r.range(-1.0, 1.0), r.range(-0.6, 0.2), r.range(-1.0, 1.0)).normalize() * 0.7).normalize();
                if d.y > -0.15 { d.y = -0.3; d = d.normalize(); }
                let q = q0 + d * (r.range(1.5, 3.5) / level); tt += step_t * r.range(0.8, 1.6);
                push(r, segs, q0, q, tt, 0.55 / level);
                if level < 3.0 && r.next() < 0.18 { branch(r, segs, q, d, tt, level + 1.0, step_t); }
                q0 = q;
            }
        }
        let (mut p, mut t) = (top, 0.0f32);
        while p.distance(bottom) > 3.5 {
            let to_t = (bottom - p).normalize();
            let d = (to_t * 0.78 + Vec3::new(self.rng.range(-1.0, 1.0), self.rng.range(-0.3, 0.3), self.rng.range(-1.0, 1.0)).normalize() * 0.55).normalize();
            let q = p + d * self.rng.range(2.0, 4.5).min(p.distance(bottom)); t += step_t * self.rng.range(0.6, 1.4);
            push(&mut self.rng, &mut segs, p, q, t, 1.0);
            if self.rng.next() < 0.22 { branch(&mut self.rng, &mut segs, q, d, t, 1.0, step_t); }
            p = q;
        }
        t += step_t; push(&mut self.rng, &mut segs, p, bottom, t, 1.0);
        let t_lin = t; for s in segs.iter_mut() { s.2 = 0.25 * (s.2 / t_lin).powf(2.6); }   // fast high up, slow near the ground
        (segs, 0.25)
    }

    /// v11 triggerStrike: away in the valley, or on a target (the temple).
    pub fn trigger(&mut self, target: Option<Vec3>, cam: Vec3, ground: &dyn Fn(f32, f32) -> f32) {
        let ang = self.rng.range(0.0, 6.283); let dist = self.rng.range(55.0, 140.0);
        let (x, z) = match target { Some(t) => (t.x, t.z), None => (ang.cos() * dist, ang.sin() * dist) };
        let top = Vec3::new(x + self.rng.range(-25.0, 25.0), 75.0, z + self.rng.range(-25.0, 25.0));
        let bottom = target.unwrap_or(Vec3::new(x, if x.abs() < 65.0 && z.abs() < 65.0 { ground(x, z) } else { 4.0 }, z));
        let (segs, t_end) = self.leader(top, bottom);
        let mean = segs.iter().filter(|s| s.3 == 1.0).fold(Vec3::ZERO, |m, s| m + (s.0 - s.1)).normalize();   // ground -> cloud
        self.segs = segs.iter().map(|s| Seg { a: [s.0.x, s.0.y, s.0.z, s.2], b: [s.1.x, s.1.y, s.1.z, s.3] }).collect();
        self.segs_dirty = true;
        let mut pulses = vec![t_end]; for _ in 0..(2 + (self.rng.next() * 3.0) as usize) { let l = *pulses.last().unwrap(); pulses.push(l + self.rng.range(0.08, 0.28)); }
        let _ = cam;
        self.strike = Some(Strike { t: 0.0, pulses, power: self.rng.range(0.7, 1.2), t_end, mean, target, returned: false });
    }

    /// The highest capitals attract the strike (v11 strikeTempleReal).
    pub fn strike_temple(&mut self, cam: Vec3, ground: &dyn Fn(f32, f32) -> f32) {
        if self.caps.is_empty() { return self.trigger(None, cam, ground); }
        let i = (self.rng.next() * self.caps.len().min(4) as f32) as usize;
        let (c, top) = self.caps[i];
        self.trigger(Some(Vec3::new(c.x, top, c.z)), cam, ground);
    }

    pub fn update(&mut self, dt: f32, cam: Vec3, ground: &dyn Fn(f32, f32) -> f32) {
        self.impacts.clear();
        self.next_strike -= dt;
        if self.next_strike <= 0.0 { self.trigger(None, cam, ground); self.next_strike = if self.frequent { self.rng.range(1.5, 4.0) } else { self.rng.range(5.0, 13.0) }; }
        self.temple_timer -= dt;
        if self.temple_timer <= 0.0 && self.strike.is_none() { self.strike_temple(cam, ground); self.temple_timer = self.rng.range(17.0, 23.0); }
        self.flash = 0.0;
        let mut done = false;
        if let Some(s) = &mut self.strike {
            s.t += dt;
            for &p in &s.pulses { if s.t >= p { self.flash = self.flash.max((-(s.t - p) * 13.0).exp() * s.power); } }
            let stroke = self.flash / s.power;
            let lead = if s.t < s.t_end { 1.0 } else { (-(s.t - s.t_end) * 30.0).exp() };
            if s.t < s.t_end { self.flash = self.flash.max(0.05 * s.power); }   // faint glow while the leader grows
            let last = *s.pulses.last().unwrap();
            let stroke = if s.t > last { stroke.max(0.12 * (-(s.t - last) * 3.0).exp()) } else { stroke };   // afterimage
            self.bolt = [s.t, stroke, lead, 1.0];
            if let (Some(t), false) = (s.target, s.returned) { if s.t >= s.t_end { s.returned = true; self.impacts.push(t); self.glow = 1.0; self.glow_pos = t; } }
            if s.t > last + 0.9 { done = true; }
        }
        if done { self.strike = None; self.segs.clear(); self.bolt = [0.0; 4]; }
        self.glow *= (-dt * 4.0).exp();
    }

    /// The flash comes from the channel's direction (sharp shadows away from it); otherwise the hidden moon's.
    pub fn light_dir(&self) -> Vec3 {
        match &self.strike { Some(s) => s.mean, None => Vec3::new(-42.0, 52.0, 22.0).normalize() }
    }
}
