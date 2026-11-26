//! Particle systems (v11 GPUParticles): the CPU stages new particles, the GPU spawns, moves and draws them.
use glam::Vec3;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct PParams {
    pub gravity: f32, pub drag: f32, pub wind: f32, pub ground: f32, pub additive: f32, pub cool: f32, pub stretch: f32, pub falloff: f32,
    pub inner: f32, pub max_screen: f32, pub ground_fade: f32, pub dt: f32, pub count: u32, pub cursor: u32, pub max_n: u32, pub pad: u32,
}

pub struct System { pub name: &'static str, pub p: PParams, pub stage_max: usize, pub staged: Vec<[f32; 16]> }

impl System {
    pub fn new(name: &'static str, max: u32, stage: usize, p: PParams) -> System {
        System { name, p: PParams { max_n: max, ..p }, stage_max: stage, staged: Vec::new() }
    }
    /// v11 emit(x, y, z, vx, vy, vz, life, size0, size1, r, g, b, a, age, k)
    #[allow(clippy::too_many_arguments)]
    pub fn emit(&mut self, p: Vec3, v: Vec3, life: f32, s0: f32, s1: f32, c: [f32; 4], age: f32, k: f32) {
        if self.staged.len() >= self.stage_max { return; }
        self.staged.push([p.x, p.y, p.z, age, v.x, v.y, v.z, life, c[0], c[1], c[2], c[3], s0, s1, k, 0.0]);
    }
}

fn base() -> PParams { PParams { falloff: 1.6, inner: 1.0, max_screen: 0.3, ..Default::default() } }

/// The v11 systems used by the living fire, the impacts and the rain (fire and splash particles were v04/v06 only).
pub fn systems() -> Vec<System> {
    vec![
        System::new("mist", 256, 128, PParams { falloff: 2.0, inner: 0.55, max_screen: 0.6, ..base() }),
        System::new("smoke", 3000, 4096, PParams { gravity: -0.4, drag: 0.9, wind: 1.0, falloff: 2.2, inner: 0.6, max_screen: 0.5, ..base() }),
        System::new("dust", 40000, 8192, PParams { gravity: -0.15, drag: 1.4, wind: 0.5, falloff: 2.0, inner: 0.55, ground_fade: 0.35, ..base() }),
        System::new("gravel", 24000, 8192, PParams { gravity: 9.8, drag: 0.3, ground: 1.0, falloff: 1.2, ..base() }),
        System::new("embers", 4000, 4096, PParams { additive: 1.0, cool: 1.0, stretch: 0.035, drag: 0.4, wind: 0.6, ..base() }),
        System::new("drips", 1500, 4096, PParams { additive: 1.0, stretch: 0.03, gravity: 9.8, ..base() }),
    ]
}
pub const MIST: usize = 0; pub const SMOKE: usize = 1; pub const DUST: usize = 2; pub const GRAVEL: usize = 3; pub const EMBERS: usize = 4; pub const DRIPS: usize = 5;
