//! Metal renderer: scene pass into a half-float target, then tone mapping into the window (or a capture texture).
use std::ffi::c_void;
use std::ptr::NonNull;

use glam::{Mat4, Vec3, Vec4};
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_foundation::{NSString, NSURL};
use objc2_metal::*;

use crate::particles::{self, PParams, System, DRIPS, DUST, EMBERS, GRAVEL, MIST, SMOKE};
use crate::scene::{Kind, Scene};

type Dev = ProtocolObject<dyn MTLDevice>;
type Tex = Retained<ProtocolObject<dyn MTLTexture>>;
type Buf = Retained<ProtocolObject<dyn MTLBuffer>>;

#[repr(C)]
#[derive(Clone, Copy)]
struct Frame {
    view_proj: Mat4, cam_pos: Vec4, lm_k: [Vec4; 6], lmu: Vec4, lm_gain: Vec4, braz_tint: Vec4, hemi_sky: Vec4, hemi_ground: Vec4, fog: Vec4, occ: Vec4,
    brz_pos: [Vec4; 2], brz_shadow: [Vec4; 2], brz_col: [Vec4; 2], bowl_src: [Vec4; 2], bowl_lip: [Vec4; 2], moon_dir: Vec4, moon_col: Vec4, moon_vp: Mat4, face_vp: [Mat4; 12],
    inv_view_proj: Mat4, flame: Vec4, rain: Vec4, view: Mat4, proj: Mat4, screen: Vec4, flash_dir: Vec4, strike: Vec4, day: Vec4, sun_dir: Vec4, sun_col: Vec4,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct BoltU { t: f32, stroke: f32, lead: f32, on: f32 }

#[repr(C)]
#[derive(Clone, Copy)]
struct UiQuad { rect: [f32; 4], screen: [f32; 4] }

#[repr(C)]
#[derive(Clone, Copy)]
struct VFParams { inv_proj: Mat4, cam_world: Mat4, prev_view_proj: Mat4, prev_view: Mat4, hfog: Vec4, misc: Vec4, amb: Vec4, flash: Vec4, occ0: Vec4, occ_n: Vec4 }

/// GPU side of a particle system: staging (shared) and the ring (private).
struct PartGpu { stage: Buf, a: Buf, b: Buf, c: Buf, d: Buf }

#[repr(C)]
#[derive(Clone, Copy)]
struct RainLayer { b: f32, h: f32, y_off: f32, layer: f32 }

#[repr(C)]
#[derive(Clone, Copy)]
struct FlameInst { pos: Vec4, size: Vec4, anim: Vec4 }

#[repr(C)]
#[derive(Clone, Copy)]
struct Post { exposure: f32, bloom: f32, aspect: f32, time: f32, debug: f32, pad: [f32; 3] }

#[repr(C)]
#[derive(Clone, Copy)]
struct ShadowPass { vp: Mat4, light_pos: Vec4 }

/// One brazier's living fire (v11 fireSignal): slow, medium and crackling noise, random flares.
struct Fire { base: Vec3, seed: f32, flare: f32, flare_t: Option<f32>, flare_target: f32, fl: f32 }

fn hash3(x: i32, y: i32, z: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(374761393) ^ (y as u32).wrapping_mul(668265263) ^ (z as u32).wrapping_mul(2147483647);
    h = (h ^ (h >> 13)).wrapping_mul(1274126177); h ^= h >> 16;
    (h & 0xffffff) as f32 / 16777216.0
}
fn vnoise3(x: f32, y: f32, z: f32) -> f32 {
    let (xi, yi, zi) = (x.floor(), y.floor(), z.floor());
    let (xf, yf, zf) = (x - xi, y - yi, z - zi);
    let (u, v, w) = (xf * xf * (3.0 - 2.0 * xf), yf * yf * (3.0 - 2.0 * yf), zf * zf * (3.0 - 2.0 * zf));
    let c = |i: i32, j: i32, k: i32| hash3(xi as i32 + i, yi as i32 + j, zi as i32 + k);
    let l = |a: f32, b: f32, t: f32| a + (b - a) * t;
    l(l(l(c(0, 0, 0), c(1, 0, 0), u), l(c(0, 1, 0), c(1, 1, 0), u), v), l(l(c(0, 0, 1), c(1, 0, 1), u), l(c(0, 1, 1), c(1, 1, 1), u), v), w)
}
struct Rng(u64);
impl Rng { fn next(&mut self) -> f32 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 40) as f32 / (1u64 << 24) as f32 } }

#[repr(C)]
#[derive(Clone, Copy)]
struct Draw { model: Mat4, ext: Vec4, tint: Vec4, kind: i32, pad: [i32; 3] }

struct Caster { draw: usize, center: Vec3, radius: f32 }

#[repr(C)]
#[derive(Clone, Copy)]
struct Damage { n: i32, ns: i32, pad: [i32; 2], pts: [Vec4; 96], scorch: [Vec4; 20] }

#[repr(C)]
#[derive(Clone, Copy)]
struct GrassLayer { spacing: f32, n: i32, w_mul: f32, f0: f32, f1: f32, f2: f32, f3: f32, wind: f32 }

/// One grass layer: tufts placed by a compute pass, drawn with an indirect instance count.
struct Grass { layer: GrassLayer, tufts: Buf, args: Buf }

fn f32_to_f16(v: f32) -> u16 {
    let b = v.to_bits(); let sign = ((b >> 16) & 0x8000) as u16;
    let e = ((b >> 23) & 0xff) as i32 - 127 + 15; let m = b & 0x7fffff;
    if e <= 0 { sign } else if e >= 31 { sign | 0x7c00 } else { sign | ((e as u16) << 10) | ((m >> 13) as u16) }
}

pub struct Camera { pub pos: Vec3, pub target: Vec3, pub fov_y_deg: f32 }

pub struct Renderer {
    device: Retained<Dev>,
    scene_pso: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    tone_pso: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    tone_pso_capture: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    depth_state: Retained<ProtocolObject<dyn MTLDepthStencilState>>,
    s_rep: Retained<ProtocolObject<dyn MTLSamplerState>>,
    s_clamp: Retained<ProtocolObject<dyn MTLSamplerState>>,
    vb: Buf,
    ib: Buf,
    draws: Vec<(Draw, u32, u32, u32)>,
    textures: Vec<Tex>,             // bound in order to the T_* slots of fs_scene
    shadow_pso: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    moon_pso: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    shadow_depth_state: Retained<ProtocolObject<dyn MTLDepthStencilState>>,
    brz_shadow: Tex,
    moon_shadow: Tex,
    brz_static: Tex,
    moon_static: Tex,
    live_dynamic: bool,
    local_centers: Vec<Vec3>,
    radii: Vec<f32>,
    dyn_rocks: Vec<(Draw, u32, u32, u32, Vec3, f32, bool)>,   // last: awake
    rest_sig: u64,
    rest_frame: u64,
    trample: Tex,
    damage: Damage,
    moon_dirty: bool,
    brz_dirty: bool,
    casters: Vec<Caster>,
    fires: Vec<Fire>,
    rng: Rng,
    grass_pso: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    grass_fill: Retained<ProtocolObject<dyn MTLComputePipelineState>>,
    grass: Vec<Grass>,
    blade_vb: Buf,
    blade_ib: Buf,
    fine_h: Tex,
    pub grass_on: bool,
    sky_pso: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    flame_pso: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    sky_depth_state: Retained<ProtocolObject<dyn MTLDepthStencilState>>,
    flame_depth_state: Retained<ProtocolObject<dyn MTLDepthStencilState>>,
    flipbook: Tex,
    flames: Vec<FlameInst>,
    bloom_k: [Retained<ProtocolObject<dyn MTLComputePipelineState>>; 3],
    bloom: Vec<Tex>,
    rain_pso: [Retained<ProtocolObject<dyn MTLRenderPipelineState>>; 3],   // drops, crowns, rings
    rain_near: Buf,
    rain_far: Buf,
    pub rain_on: bool,
    pub parts: Vec<System>,
    part_gpu: Vec<PartGpu>,
    part_k: [Retained<ProtocolObject<dyn MTLComputePipelineState>>; 2],
    part_pso: [Retained<ProtocolObject<dyn MTLRenderPipelineState>>; 2],   // lit (alpha blended), additive
    drips: Vec<Vec3>,
    mist_timer: f32,
    bursts: [bool; 2],
    // volumetric fog (12.5c)
    occ3d: Tex,
    fog_scat: [Tex; 2],
    fog_integ: Tex,
    fog_k: [Retained<ProtocolObject<dyn MTLComputePipelineState>>; 2],
    fog_ping: usize,
    fog_frame: u32,
    fog_prev: Option<(Mat4, Mat4)>,
    pub flash: Vec4,
    bolt_pso: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    bolt_segs: Buf,
    bolt_n: usize,
    bolt_u: BoltU,
    hemi_base: (Vec4, Vec4),
    moon_dir_last: Vec3,
    scorches: Vec<(Vec3, f32)>,       // position, age
    // daybreak (Phase 11): one state t from 0 (storm night) to 1 (morning after), 20 s either way
    pub day_t: f32,
    cool_w: (f32, f32),
    // the menu's settings (v11 #ui)
    pub land_on: bool,
    pub dense: bool,
    pub hq: bool,
    pub rain_base: f32,
    pub bars: f32,                    // cinematic bars (fraction of the height)
    ui_pso: [Retained<ProtocolObject<dyn MTLRenderPipelineState>>; 2],
    ui_tex: Vec<Option<(Tex, [f32; 5])>>,   // texture; x, y, w, h, opacity
    pub day_target: f32,
    rain_level: f32,
    fire_k: f32,
    smoke_k: f32,
    fog_p: [f32; 4],                  // height fog density, falloff, rain mist, world-edge ring
    last_time: f32,
    frame_no: u64,
    hdr: Option<Tex>,
    depth: Option<Tex>,
    nrm: Option<Tex>,
    ssr: Option<Tex>,
    ssr_k: [Retained<ProtocolObject<dyn MTLComputePipelineState>>; 2],
    pub ssr_on: bool,
    size: (usize, usize),
    frame: Frame,
    pub exposure: f32,
    pub stats: String,
}

const SHADOW_RES: usize = 256;          // v11: 256 px per face, soft filter
const SHADOW_FAR: f32 = 14.0;
const FIRE_INTENSITY: f32 = 50.0;      // v11 LIGHT.fire
const RAIN_LEVEL: f32 = 0.8;

pub const HDR_FMT: MTLPixelFormat = MTLPixelFormat::RGBA16Float;
pub const NRM_FMT: MTLPixelFormat = MTLPixelFormat::RGBA16Float;   // view normal + water mask (SSR)
pub const OUT_FMT: MTLPixelFormat = MTLPixelFormat::BGRA8Unorm;   // the grade writes sRGB values itself (as v11)

fn srgb_to_linear(hex: u32) -> Vec3 {
    let f = |c: u32| { let c = c as f32 / 255.0; if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) } };
    Vec3::new(f(hex >> 16 & 255), f(hex >> 8 & 255), f(hex & 255))
}

fn buffer<T>(dev: &Dev, data: &[T]) -> Buf {
    let len = std::mem::size_of_val(data);
    unsafe { dev.newBufferWithBytes_length_options(NonNull::new(data.as_ptr() as *mut c_void).unwrap(), len, MTLResourceOptions::StorageModeShared) }.expect("buffer")
}

fn load_texture(dev: &Dev, queue: &ProtocolObject<dyn MTLCommandQueue>, path: &str, srgb: bool) -> Tex {
    let img = image::open(path).unwrap_or_else(|e| panic!("{path}: {e}")).to_rgba8();
    let (w, h) = img.dimensions();
    let fmt = if srgb { MTLPixelFormat::RGBA8Unorm_sRGB } else { MTLPixelFormat::RGBA8Unorm };
    unsafe {
        let d = MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(fmt, w as usize, h as usize, true);
        d.setUsage(MTLTextureUsage::ShaderRead);
        let t = dev.newTextureWithDescriptor(&d).expect("texture");
        let region = MTLRegion { origin: MTLOrigin { x: 0, y: 0, z: 0 }, size: MTLSize { width: w as usize, height: h as usize, depth: 1 } };
        t.replaceRegion_mipmapLevel_withBytes_bytesPerRow(region, 0, NonNull::new(img.as_raw().as_ptr() as *mut c_void).unwrap(), 4 * w as usize);
        let cb = queue.commandBuffer().unwrap();
        let blit = cb.blitCommandEncoder().unwrap();
        blit.generateMipmapsForTexture(&t);
        blit.endEncoding();
        cb.commit();
        cb.waitUntilCompleted();
        t
    }
}

fn target(dev: &Dev, fmt: MTLPixelFormat, w: usize, h: usize, usage: MTLTextureUsage, storage: MTLStorageMode) -> Tex {
    unsafe {
        let d = MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(fmt, w, h, false);
        d.setUsage(usage);
        d.setStorageMode(storage);
        dev.newTextureWithDescriptor(&d).expect("target")
    }
}

impl Renderer {
    pub fn new(device: Retained<Dev>, queue: &ProtocolObject<dyn MTLCommandQueue>, scene: &Scene, assets: &str) -> Renderer {
        let dev: &Dev = &device;
        // Packaged app: next to the assets (Contents/Resources); development build: the build directory.
        let packaged = format!("{assets}/scene.metallib");
        let lib_path: &str = if std::path::Path::new(&packaged).exists() { &packaged } else { concat!(env!("OUT_DIR"), "/scene.metallib") };
        let lib = unsafe { dev.newLibraryWithURL_error(&NSURL::fileURLWithPath(&NSString::from_str(lib_path))) }.expect("metallib");
        let func = |n: &str| unsafe { lib.newFunctionWithName(&NSString::from_str(n)) }.unwrap_or_else(|| panic!("no shader {n}"));
        let pso = |vs: &str, fs: &str, fmt: MTLPixelFormat, depth: bool| unsafe {
            let d = MTLRenderPipelineDescriptor::new();
            d.setVertexFunction(Some(&func(vs)));
            d.setFragmentFunction(Some(&func(fs)));
            d.colorAttachments().objectAtIndexedSubscript(0).setPixelFormat(fmt);
            if depth { d.setDepthAttachmentPixelFormat(MTLPixelFormat::Depth32Float); d.colorAttachments().objectAtIndexedSubscript(1).setPixelFormat(NRM_FMT); }
            dev.newRenderPipelineStateWithDescriptor_error(&d).expect("pipeline")
        };
        let scene_pso = pso("vs_scene", "fs_scene", HDR_FMT, true);
        let tone_pso = pso("vs_full", "fs_tonemap", OUT_FMT, false);
        let tone_pso_capture = pso("vs_full", "fs_tonemap", MTLPixelFormat::RGBA8Unorm, false);
        let shadow_pso = unsafe {
            let d = MTLRenderPipelineDescriptor::new();
            d.setVertexFunction(Some(&func("vs_shadow")));
            d.setDepthAttachmentPixelFormat(MTLPixelFormat::Depth32Float);
            dev.newRenderPipelineStateWithDescriptor_error(&d).expect("shadow pipeline")
        };
        let moon_pso = unsafe {
            let d = MTLRenderPipelineDescriptor::new();
            d.setVertexFunction(Some(&func("vs_shadow")));
            d.setDepthAttachmentPixelFormat(MTLPixelFormat::Depth32Float);
            dev.newRenderPipelineStateWithDescriptor_error(&d).expect("moon pipeline")
        };
        let shadow_depth_state = unsafe {
            let d = MTLDepthStencilDescriptor::new();
            d.setDepthCompareFunction(MTLCompareFunction::Less);
            d.setDepthWriteEnabled(true);
            dev.newDepthStencilStateWithDescriptor(&d).expect("shadow depth state")
        };
        let brz_shadow = unsafe {
            let d = MTLTextureDescriptor::textureCubeDescriptorWithPixelFormat_size_mipmapped(MTLPixelFormat::Depth32Float, SHADOW_RES, false);
            d.setTextureType(MTLTextureType::TypeCubeArray);
            d.setArrayLength(2);
            d.setUsage(MTLTextureUsage::RenderTarget | MTLTextureUsage::ShaderRead);
            d.setStorageMode(MTLStorageMode::Private);
            dev.newTextureWithDescriptor(&d).expect("brazier shadows")
        };
        let moon_shadow = target(dev, MTLPixelFormat::Depth32Float, 2048, 2048, MTLTextureUsage::RenderTarget | MTLTextureUsage::ShaderRead, MTLStorageMode::Private);
        // Static casters are rendered once into *_static; each frame with boulders nearby, *_static is copied into the live
        // maps and only the boulders are drawn on top.
        let moon_static = target(dev, MTLPixelFormat::Depth32Float, 2048, 2048, MTLTextureUsage::RenderTarget | MTLTextureUsage::ShaderRead, MTLStorageMode::Private);
        let brz_static = unsafe {
            let d = MTLTextureDescriptor::textureCubeDescriptorWithPixelFormat_size_mipmapped(MTLPixelFormat::Depth32Float, SHADOW_RES, false);
            d.setTextureType(MTLTextureType::TypeCubeArray);
            d.setArrayLength(2);
            d.setUsage(MTLTextureUsage::RenderTarget | MTLTextureUsage::ShaderRead);
            d.setStorageMode(MTLStorageMode::Private);
            dev.newTextureWithDescriptor(&d).expect("brazier static shadows")
        };
        let trample = target(dev, MTLPixelFormat::R8Unorm, 256, 256, MTLTextureUsage::ShaderRead, MTLStorageMode::Shared);
        // ---- grass (v11 Phase 9) ----
        let grass_pso = unsafe {
            let d = MTLRenderPipelineDescriptor::new();
            d.setVertexFunction(Some(&func("vs_grass")));
            d.setFragmentFunction(Some(&func("fs_grass")));
            d.colorAttachments().objectAtIndexedSubscript(0).setPixelFormat(HDR_FMT);
            d.colorAttachments().objectAtIndexedSubscript(1).setPixelFormat(NRM_FMT);
            d.setDepthAttachmentPixelFormat(MTLPixelFormat::Depth32Float);
            dev.newRenderPipelineStateWithDescriptor_error(&d).expect("grass pipeline")
        };
        let grass_fill = unsafe { dev.newComputePipelineStateWithFunction_error(&func("grass_fill")) }.expect("grass compute");
        // tuft: 3 blades x (3 levels of 2 vertices + tip); (side -1..1, height 0..1, blade index)
        let lv = [(-1.0f32, 0.0f32), (1.0, 0.0), (-1.0, 0.35), (1.0, 0.35), (-0.75, 0.65), (0.75, 0.65), (0.0, 1.0)];
        let mut bv: Vec<f32> = Vec::new(); let mut bi: Vec<u16> = Vec::new();
        for k in 0..3u16 {
            for (sx, hy) in lv { bv.extend_from_slice(&[sx, hy, k as f32]); }
            let o = k * 7;
            bi.extend_from_slice(&[o, o + 1, o + 3, o, o + 3, o + 2, o + 2, o + 3, o + 5, o + 2, o + 5, o + 4, o + 4, o + 5, o + 6]);
        }
        let blade_vb = buffer(dev, &bv);
        let blade_ib = buffer(dev, &bi);
        let grass = [(0.085f32, 16.0f32, 1.0f32, [0.0f32, 0.01, 13.0, 16.0]), (0.22, 36.0, 2.0, [13.0, 16.0, 28.0, 35.0])].iter().map(|&(sp, ext, wm, f)| {
            let n = (2.0 * ext / sp).round() as i32;
            let layer = GrassLayer { spacing: sp, n, w_mul: wm, f0: f[0], f1: f[1], f2: f[2], f3: f[3], wind: 1.0 };
            let tufts = unsafe { dev.newBufferWithLength_options((n * n) as usize * 48, MTLResourceOptions::StorageModePrivate) }.expect("tufts");
            let args = buffer(dev, &[bi.len() as u32, 0, 0, 0, 0]);
            Grass { layer, tufts, args }
        }).collect::<Vec<_>>();
        // Fine terrain heights (641 x 641, 20.3 cm), as v11's fineHTex: the tufts stand on the rendered relief.
        let fine_h = {
            const FN: usize = 641; let step = 130.0 / 640.0;
            let mut hdata = vec![0u16; FN * FN];
            for m in scene.meshes.iter().filter(|m| m.kind == Kind::Terrain) {
                let vs = &scene.vertices[m.base_vertex as usize..];
                let nv = scene.indices[m.first_index as usize..(m.first_index + m.index_count) as usize].iter().copied().max().unwrap_or(0) as usize + 1;
                for v in &vs[..nv] {
                    let p = m.model.transform_point3(Vec3::from(v.p));
                    let fx = (((p.x + 65.0) / step).round() as i64).clamp(0, FN as i64 - 1) as usize;
                    let fz = (((p.z + 65.0) / step).round() as i64).clamp(0, FN as i64 - 1) as usize;
                    hdata[fz * FN + fx] = f32_to_f16(p.y);
                }
            }
            unsafe {
                let d = MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(MTLPixelFormat::R16Float, FN, FN, false);
                d.setUsage(MTLTextureUsage::ShaderRead);
                let t = dev.newTextureWithDescriptor(&d).expect("fine heights");
                let region = MTLRegion { origin: MTLOrigin { x: 0, y: 0, z: 0 }, size: MTLSize { width: FN, height: FN, depth: 1 } };
                t.replaceRegion_mipmapLevel_withBytes_bytesPerRow(region, 0, NonNull::new(hdata.as_ptr() as *mut c_void).unwrap(), FN * 2);
                t
            }
        };
        // ---- sky, flames, bloom (12.5a) ----
        let sky_pso = pso("vs_sky", "fs_sky", HDR_FMT, true);
        let flame_pso = unsafe {
            let d = MTLRenderPipelineDescriptor::new();
            d.setVertexFunction(Some(&func("vs_flame")));
            d.setFragmentFunction(Some(&func("fs_flame")));
            let ca = d.colorAttachments().objectAtIndexedSubscript(0);
            ca.setPixelFormat(HDR_FMT);
            ca.setBlendingEnabled(true);                                  // additive (v11): no fog colour is added
            ca.setRgbBlendOperation(MTLBlendOperation::Add); ca.setSourceRGBBlendFactor(MTLBlendFactor::One); ca.setDestinationRGBBlendFactor(MTLBlendFactor::One);
            ca.setAlphaBlendOperation(MTLBlendOperation::Add); ca.setSourceAlphaBlendFactor(MTLBlendFactor::Zero); ca.setDestinationAlphaBlendFactor(MTLBlendFactor::One);
            let c1 = d.colorAttachments().objectAtIndexedSubscript(1); c1.setPixelFormat(NRM_FMT); c1.setWriteMask(MTLColorWriteMask::None);
            d.setDepthAttachmentPixelFormat(MTLPixelFormat::Depth32Float);
            dev.newRenderPipelineStateWithDescriptor_error(&d).expect("flame pipeline")
        };
        let additive = |vs: &str, fs: &str| unsafe {
            let d = MTLRenderPipelineDescriptor::new();
            d.setVertexFunction(Some(&func(vs)));
            d.setFragmentFunction(Some(&func(fs)));
            let ca = d.colorAttachments().objectAtIndexedSubscript(0);
            ca.setPixelFormat(HDR_FMT);
            ca.setBlendingEnabled(true);
            ca.setRgbBlendOperation(MTLBlendOperation::Add); ca.setSourceRGBBlendFactor(MTLBlendFactor::One); ca.setDestinationRGBBlendFactor(MTLBlendFactor::One);
            ca.setAlphaBlendOperation(MTLBlendOperation::Add); ca.setSourceAlphaBlendFactor(MTLBlendFactor::Zero); ca.setDestinationAlphaBlendFactor(MTLBlendFactor::One);
            let c1 = d.colorAttachments().objectAtIndexedSubscript(1); c1.setPixelFormat(NRM_FMT); c1.setWriteMask(MTLColorWriteMask::None);
            d.setDepthAttachmentPixelFormat(MTLPixelFormat::Depth32Float);
            dev.newRenderPipelineStateWithDescriptor_error(&d).expect("additive pipeline")
        };
        let rain_pso = [additive("vs_rain", "fs_rain"), additive("vs_splash", "fs_crown"), additive("vs_splash", "fs_ring")];
        // v11 Phase 7: 9,000 near drops in a 34 x 22 m box, 14,000 far drops in 140 x 30 m (positions in the box, speed factor)
        let mut srng = Rng(0x51A5F00D);
        let mut seeds = |n: usize, b: f32, h: f32| -> Buf { let v: Vec<[f32; 4]> = (0..n).map(|_| [srng.next() * b, srng.next() * h, srng.next() * b, 0.7 + srng.next() * 0.6]).collect(); buffer(dev, &v) };
        let rain_near = seeds(9000, 34.0, 22.0);
        let rain_far = seeds(14000, 140.0, 30.0);
        let parts = particles::systems();
        let part_gpu = parts.iter().map(|sy| unsafe {
            let n = sy.p.max_n as usize * 16;
            let mk = |len: usize, mode| dev.newBufferWithLength_options(len, mode).expect("particles");
            PartGpu { stage: mk(sy.stage_max * 64, MTLResourceOptions::StorageModeShared), a: mk(n, MTLResourceOptions::StorageModePrivate),
                b: mk(n, MTLResourceOptions::StorageModePrivate), c: mk(n, MTLResourceOptions::StorageModePrivate), d: mk(n, MTLResourceOptions::StorageModePrivate) }
        }).collect::<Vec<_>>();
        let pk = |n: &str| unsafe { dev.newComputePipelineStateWithFunction_error(&func(n)) }.expect("particle kernel");
        let part_k = [pk("part_spawn"), pk("part_update")];
        let lit_pso = unsafe {
            let d = MTLRenderPipelineDescriptor::new();
            d.setVertexFunction(Some(&func("vs_part")));
            d.setFragmentFunction(Some(&func("fs_part_lit")));
            let ca = d.colorAttachments().objectAtIndexedSubscript(0);
            ca.setPixelFormat(HDR_FMT);
            ca.setBlendingEnabled(true);
            ca.setRgbBlendOperation(MTLBlendOperation::Add); ca.setSourceRGBBlendFactor(MTLBlendFactor::SourceAlpha); ca.setDestinationRGBBlendFactor(MTLBlendFactor::OneMinusSourceAlpha);
            ca.setAlphaBlendOperation(MTLBlendOperation::Add); ca.setSourceAlphaBlendFactor(MTLBlendFactor::Zero); ca.setDestinationAlphaBlendFactor(MTLBlendFactor::One);
            let c1 = d.colorAttachments().objectAtIndexedSubscript(1); c1.setPixelFormat(NRM_FMT); c1.setWriteMask(MTLColorWriteMask::None);
            d.setDepthAttachmentPixelFormat(MTLPixelFormat::Depth32Float);
            dev.newRenderPipelineStateWithDescriptor_error(&d).expect("particle pipeline")
        };
        let part_pso = [lit_pso, additive("vs_part", "fs_part_add")];
        let dj: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(format!("{assets}/drips.json")).expect("drips.json")).expect("json");
        let drips: Vec<Vec3> = dj["points"].as_array().unwrap().iter().map(|q| Vec3::new(q[0].as_f64().unwrap() as f32, q[1].as_f64().unwrap() as f32, q[2].as_f64().unwrap() as f32)).collect();
        // ---- volumetric fog (v11 Phase 7.2): baked occupancy of the temple, ping-pong scattering, integrated grid ----
        let occ3d = {
            let img = image::open(format!("{assets}/occ3d.png")).expect("occ3d.png").to_luma8();
            let (nx, ny, nz) = (100usize, 30usize, 100usize);
            assert_eq!(img.dimensions(), (nx as u32, (ny * nz) as u32));
            unsafe {
                let d = MTLTextureDescriptor::new();
                d.setTextureType(MTLTextureType::Type3D); d.setPixelFormat(MTLPixelFormat::R8Unorm);
                d.setWidth(nx); d.setHeight(nz); d.setDepth(ny); d.setUsage(MTLTextureUsage::ShaderRead);
                let t = dev.newTextureWithDescriptor(&d).expect("occ3d");
                let region = MTLRegion { origin: MTLOrigin { x: 0, y: 0, z: 0 }, size: MTLSize { width: nx, height: nz, depth: ny } };
                t.replaceRegion_mipmapLevel_slice_withBytes_bytesPerRow_bytesPerImage(region, 0, 0, NonNull::new(img.as_raw().as_ptr() as *mut c_void).unwrap(), nx, nx * nz);
                t
            }
        };
        let vol = || unsafe {
            let d = MTLTextureDescriptor::new();
            d.setTextureType(MTLTextureType::Type3D); d.setPixelFormat(MTLPixelFormat::RGBA16Float);
            d.setWidth(128); d.setHeight(72); d.setDepth(64);
            d.setUsage(MTLTextureUsage::ShaderRead | MTLTextureUsage::ShaderWrite); d.setStorageMode(MTLStorageMode::Private);
            dev.newTextureWithDescriptor(&d).expect("froxels")
        };
        let fog_scat = [vol(), vol()];
        let fog_integ = vol();
        let fog_k = [pk("fog_light"), pk("fog_integrate")];
        let bolt_pso = additive("vs_bolt", "fs_bolt");
        let ui_mk = |fmt: MTLPixelFormat| unsafe {
            let d = MTLRenderPipelineDescriptor::new();
            d.setVertexFunction(Some(&func("vs_ui"))); d.setFragmentFunction(Some(&func("fs_ui")));
            let ca = d.colorAttachments().objectAtIndexedSubscript(0);
            ca.setPixelFormat(fmt); ca.setBlendingEnabled(true);
            ca.setSourceRGBBlendFactor(MTLBlendFactor::One); ca.setDestinationRGBBlendFactor(MTLBlendFactor::OneMinusSourceAlpha);
            ca.setSourceAlphaBlendFactor(MTLBlendFactor::One); ca.setDestinationAlphaBlendFactor(MTLBlendFactor::OneMinusSourceAlpha);
            dev.newRenderPipelineStateWithDescriptor_error(&d).expect("ui pipeline")
        };
        let ui_pso = [ui_mk(OUT_FMT), ui_mk(MTLPixelFormat::RGBA8Unorm)];
        let ssr_k = [pk("ssr_trace"), pk("ssr_composite")];
        let bolt_segs = unsafe { dev.newBufferWithLength_options(8192 * 32, MTLResourceOptions::StorageModeShared) }.expect("bolt");
        let ds = |cmp: MTLCompareFunction| unsafe { let d = MTLDepthStencilDescriptor::new(); d.setDepthCompareFunction(cmp); d.setDepthWriteEnabled(false); dev.newDepthStencilStateWithDescriptor(&d).expect("depth state") };
        let sky_depth_state = ds(MTLCompareFunction::Always);
        let flame_depth_state = ds(MTLCompareFunction::Greater);
        let kernel = |n: &str| unsafe { dev.newComputePipelineStateWithFunction_error(&func(n)) }.expect("bloom kernel");
        let bloom_k = [kernel("bloom_prefilter"), kernel("bloom_down"), kernel("bloom_up")];
        let flipbook = load_texture(dev, queue, &format!("{assets}/fire_flipbook.png"), false);
        let depth_state = unsafe {
            let d = MTLDepthStencilDescriptor::new();
            d.setDepthCompareFunction(MTLCompareFunction::Greater);     // reverse Z
            d.setDepthWriteEnabled(true);
            dev.newDepthStencilStateWithDescriptor(&d).expect("depth state")
        };
        let sampler = |mode: MTLSamplerAddressMode| unsafe {
            let d = MTLSamplerDescriptor::new();
            d.setMinFilter(MTLSamplerMinMagFilter::Linear);
            d.setMagFilter(MTLSamplerMinMagFilter::Linear);
            d.setMipFilter(MTLSamplerMipFilter::Linear);
            d.setSAddressMode(mode);
            d.setTAddressMode(mode);
            d.setMaxAnisotropy(8);
            dev.newSamplerStateWithDescriptor(&d).expect("sampler")
        };
        let s_rep = sampler(MTLSamplerAddressMode::Repeat);
        let s_clamp = sampler(MTLSamplerAddressMode::ClampToEdge);
        let vb = buffer(dev, &scene.vertices);
        let ib = buffer(dev, &scene.indices);
        let draws: Vec<_> = scene.meshes.iter().map(|m| {
            let flag = if m.name.ends_with("_Stand") { 2.0 } else { 1.0 };      // stands sit in the bowl's shade
            (Draw { model: m.model, ext: Vec4::from(m.ext), tint: Vec3::from(m.tint).extend(flag), kind: m.kind as i32, pad: [0; 3] }, m.first_index, m.index_count, m.base_vertex)
        }).collect();
        // Shadow casters: the stones (the terrain and the bronze parts cast none, as in v11).
        let casters = scene.meshes.iter().enumerate().filter(|(_, m)| matches!(m.kind, Kind::Temple | Kind::Loose))
            .map(|(i, m)| Caster { draw: i, center: m.center, radius: m.radius }).collect();
        let fires: Vec<Fire> = scene.meshes.iter().filter(|m| m.name.ends_with("_Bowl")).map(|m| {
            let p = m.model.w_axis.truncate();
            Fire { base: p, seed: if p.x < 0.0 { 13.7 } else { 61.2 }, flare: 0.0, flare_t: None, flare_target: 0.0, fl: 1.0 }
        }).collect();
        assert_eq!(fires.len(), 2, "two braziers expected");

        let t = |f: &str, srgb: bool| load_texture(dev, queue, &format!("{assets}/{f}"), srgb);
        // Order = the T_* slots of scene.metal. 22 textures in one shader: the WebGPU version had to split them (16 samplers).
        let textures = vec![
            t("granite_color.jpg", true), t("granite_rh.jpg", false), t("weather.jpg", false), t("limestone_color.jpg", true), t("limestone_rh.jpg", false),
            t("grass_color.jpg", true), t("grass_rh.jpg", false), t("dirt_color.jpg", true), t("dirt_rh.jpg", false),
            t("scree_color.jpg", true), t("scree_rh.jpg", false), t("rock_color.jpg", true), t("rock_rh.jpg", false),
            t("ground_splat.png", false), t("ground_hollow.png", false), t("rain_occ.png", false),
            t("lm_temple_moon.jpg", false), t("lm_temple_sky.jpg", false), t("lm_temple_brazierL.jpg", false), t("lm_temple_brazierR.jpg", false),
            t("lm_terrain_cool.jpg", false), t("lm_terrain_braziers.jpg", false),
        ];
        let occ: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(format!("{assets}/rain_occ.json")).expect("rain_occ.json")).expect("json");

        // Baked light metadata (scene/bake_light.py): decode = (2^(e * log2(1 + k lmax)) - 1) / k
        let meta: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(format!("{assets}/lightmaps.json")).expect("lightmaps.json")).expect("json");
        let k = |n: &str| { let m = &meta[n]; let k = m["k"].as_f64().unwrap() as f32; let l = m["lmax"].as_f64().unwrap() as f32; Vec4::new(k, (1.0 + k * l).log2(), 0.0, 0.0) };
        let tint = &meta["lm_terrain_braziers"]["tint"];
        let w = &meta["lm_terrain_cool"]["weights"];
        // Night values of the web viewer (v11): moon 0.08 / 1.1, sky 0.3 / 0.8, braziers ~1 (flicker comes later).
        let (moon, sky) = (0.08 / 1.1, 0.3 / 0.8);
        let cool_w = (w["moon"].as_f64().unwrap() as f32, w["sky"].as_f64().unwrap() as f32);
        let cool_t = cool_w.0 * moon + cool_w.1 * sky;
        let frame = Frame {
            view_proj: Mat4::IDENTITY, cam_pos: Vec4::ZERO,
            lm_k: [k("lm_temple_moon"), k("lm_temple_sky"), k("lm_temple_brazierL"), k("lm_temple_brazierR"), k("lm_terrain_cool"), k("lm_terrain_braziers")],
            lmu: Vec4::new(moon, sky, 1.0, 1.0),
            lm_gain: Vec4::new(1.0, 4.0, cool_t, 1.0),     // w: WET, held at 1 by night
            braz_tint: Vec4::new(tint[0].as_f64().unwrap() as f32, tint[1].as_f64().unwrap() as f32, tint[2].as_f64().unwrap() as f32, 0.0),
            hemi_sky: (srgb_to_linear(0x4a5a7a) * 0.3).extend(0.0),
            hemi_ground: (srgb_to_linear(0x15110d) * 0.3).extend(0.0),
            fog: srgb_to_linear(0x1c2430).extend(0.017),
            occ: Vec4::new(occ["half"].as_f64().unwrap() as f32, occ["hmax"].as_f64().unwrap() as f32, 0.0, 0.0),
            brz_pos: [Vec4::ZERO; 2], brz_shadow: [Vec4::ZERO; 2], brz_col: [Vec4::ZERO; 2], bowl_src: [Vec4::ZERO; 2], bowl_lip: [Vec4::ZERO; 2],
            moon_dir: Vec3::new(-42.0, 52.0, 22.0).normalize().extend(0.0),
            moon_col: (srgb_to_linear(0x9db3e0) * 0.08).extend(0.0),
            moon_vp: ortho(-42.0, 42.0, -42.0, 42.0, 1.0, 180.0) * look_at(Vec3::new(-42.0, 52.0, 22.0), Vec3::ZERO, Vec3::Y),
            face_vp: [Mat4::IDENTITY; 12],
            inv_view_proj: Mat4::IDENTITY, flame: Vec4::new(1.125, 0.0, 0.0, 0.0),   // v11 WIND_U = wind.x * 0.25
            rain: Vec4::new(RAIN_LEVEL, 0.0, 0.0, 0.0), view: Mat4::IDENTITY, proj: Mat4::IDENTITY, screen: Vec4::ONE, flash_dir: Vec4::Y, strike: Vec4::ZERO, day: Vec4::new(0.0, 0.0, 1.0, 1.0), sun_dir: Vec4::Y, sun_col: Vec4::ONE,
        };
        let mut frame = frame;
        frame.occ.z = match std::env::var("TEMPLE_DEBUG").as_deref() { Ok("shadow") => 1.0, Ok("bowl") => 2.0, Ok("moon") => 3.0, Ok("nan") => 4.0, _ => 0.0 };
        frame.occ.w = if std::env::var("TEMPLE_NOSHADOW").is_ok() { 1.0 } else { 0.0 };     // measurement: brazier shadows off
        let counts = [Kind::Temple, Kind::Loose, Kind::Terrain, Kind::Cliff, Kind::Brazier, Kind::Coals].map(|k| scene.meshes.iter().filter(|m| m.kind == k).count());
        let stats = format!("{{\"meshes\":{},\"vertices\":{},\"triangles\":{},\"temple\":{},\"loose\":{},\"terrain\":{},\"cliffs\":{},\"braziers\":{},\"coals\":{}}}",
            scene.meshes.len(), scene.vertices.len(), scene.indices.len() / 3, counts[0], counts[1], counts[2], counts[3], counts[4], counts[5]);
        Renderer { device, scene_pso, tone_pso, tone_pso_capture, depth_state, s_rep, s_clamp, vb, ib, draws, textures, shadow_pso, moon_pso, shadow_depth_state, brz_shadow, moon_shadow, brz_static, moon_static, live_dynamic: false, damage: Damage { n: 0, ns: 0, pad: [0; 2], pts: [Vec4::ZERO; 96], scorch: [Vec4::ZERO; 20] }, local_centers: scene.meshes.iter().map(|m| m.local_center).collect(), radii: scene.meshes.iter().map(|m| m.radius).collect(), dyn_rocks: Vec::new(), rest_sig: 0, rest_frame: 0, trample, moon_dirty: true, brz_dirty: true, casters, fires, rng: Rng(0x9E3779B97F4A7C15),
            sky_pso, flame_pso, sky_depth_state, flame_depth_state, flipbook, flames: Vec::new(), bloom_k, bloom: Vec::new(), rain_pso, rain_near, rain_far, rain_on: std::env::var("TEMPLE_NORAIN").is_err(), parts, part_gpu, part_k, part_pso, drips, mist_timer: -1.0, bursts: [false; 2], occ3d, fog_scat, fog_integ, fog_k, fog_ping: 0, fog_frame: 0, fog_prev: None, flash: Vec4::new(0.0, 1.0, 0.0, 0.0),
            bolt_pso, bolt_segs, bolt_n: 0, bolt_u: BoltU { t: 0.0, stroke: 0.0, lead: 0.0, on: 0.0 }, hemi_base: (Vec4::ZERO, Vec4::ZERO), moon_dir_last: Vec3::ZERO, scorches: Vec::new(), day_t: 0.0, cool_w, land_on: true, dense: true, hq: true, rain_base: RAIN_LEVEL, bars: 0.0, ui_pso, ui_tex: (0..4).map(|_| None).collect(), day_target: 0.0, rain_level: RAIN_LEVEL, fire_k: 1.0, smoke_k: 0.0, fog_p: [0.025, 0.3, 0.08, 0.035],
            grass_pso, grass_fill, grass, blade_vb, blade_ib, fine_h, grass_on: std::env::var("TEMPLE_NOGRASS").is_err(), last_time: 0.0, frame_no: 0, hdr: None, depth: None, nrm: None, ssr: None, ssr_k, ssr_on: std::env::var("TEMPLE_NOSSR").is_err(), size: (0, 0), frame, exposure: 1.3, stats }
    }

    fn ensure_targets(&mut self, w: usize, h: usize) {
        if self.size == (w, h) && self.hdr.is_some() { return; }
        self.hdr = Some(target(&self.device, HDR_FMT, w, h, MTLTextureUsage::RenderTarget | MTLTextureUsage::ShaderRead | MTLTextureUsage::ShaderWrite, MTLStorageMode::Private));
        self.depth = Some(target(&self.device, MTLPixelFormat::Depth32Float, w, h, MTLTextureUsage::RenderTarget | MTLTextureUsage::ShaderRead, MTLStorageMode::Private));
        self.nrm = Some(target(&self.device, NRM_FMT, w, h, MTLTextureUsage::RenderTarget | MTLTextureUsage::ShaderRead, MTLStorageMode::Private));
        self.ssr = Some(target(&self.device, HDR_FMT, (w / 2).max(1), (h / 2).max(1), MTLTextureUsage::ShaderRead | MTLTextureUsage::ShaderWrite, MTLStorageMode::Private));
        self.bloom = (1..=5).map(|k| target(&self.device, HDR_FMT, (w >> k).max(1), (h >> k).max(1), MTLTextureUsage::ShaderRead | MTLTextureUsage::ShaderWrite, MTLStorageMode::Private)).collect();
        self.size = (w, h);
    }

    /// Living fire and its light, the flame body for the bowl shade, and the baked glow that follows it (v11 render loop).
    fn update_fires(&mut self, time: f32, dt: f32) {
        let lin = |h| srgb_to_linear(h);
        let (dim, bright) = (lin(0xff4a12), lin(0xffb54a));
        for i in 0..2 {
            let r1 = self.rng.next(); let r2 = self.rng.next();
            let b = &mut self.fires[i];
            if r1 < dt * 0.9 { b.flare_target = 0.25 + r2 * 0.25; b.flare_t = Some(0.0); self.bursts[i] = true; }
            if let Some(ft) = b.flare_t {
                let ft = ft + dt;
                b.flare = if ft < 0.07 { b.flare_target * ft / 0.07 } else { b.flare_target * (-(ft - 0.07) / 0.45).exp() };
                b.flare_t = if ft > 3.0 { None } else { Some(ft) };
            } else { b.flare = 0.0; }
            let n = |f: f32, k: f32| (vnoise3(time * f, b.seed, k) - 0.5) * 2.0;
            b.fl = (0.8 + n(0.55, 1.0) * 0.10 + n(3.2, 2.0) * 0.12 + n(17.0, 3.0) * 0.05 + b.flare).max(0.4);
            let intensity = FIRE_INTENSITY * b.fl * (1.0 - self.rain_level * 0.15) * self.fire_k;   // dies out at daybreak
            let col = dim.lerp(bright, ((b.fl - 0.55) / 0.8).clamp(0.0, 1.0));
            let lp = b.base + Vec3::new((vnoise3(time * 2.3, b.seed, 5.0) - 0.5) * 0.12, 2.1 + b.flare * 0.25, (vnoise3(time * 2.3, b.seed, 6.0) - 0.5) * 0.12);
            let li = if b.base.x < 0.0 { 0 } else { 1 };
            self.frame.brz_pos[li] = lp.extend(intensity);
            self.frame.brz_shadow[li] = (b.base + Vec3::new(0.0, 2.1, 0.0)).extend(SHADOW_FAR);
            self.frame.brz_col[li] = (col * intensity).extend(0.0);
            self.frame.bowl_src[li] = (b.base + Vec3::new(0.0, 1.38 + 0.42 + b.flare * 0.2, 0.0)).extend(0.26 + b.flare * 0.15);
            self.frame.bowl_lip[li] = (b.base + Vec3::new(0.0, 1.47, 0.0)).extend(0.0);
            if li == 0 { self.frame.lmu.z = intensity / 28.0; } else { self.frame.lmu.w = intensity / 28.0; }
            // two billboards per brazier, half a loop apart (v11 Phase 5.3), standing on the coal bed
            for (j, (k, ph, sp)) in [(1.0f32, 0.0f32, 1.0f32), (0.82, 32.0, 0.9)].into_iter().enumerate() {
                let f = FlameInst { pos: (b.base + Vec3::new(0.0, 1.16 + 1.2 * k, 0.0)).extend(1.0), size: Vec4::new(1.6 * k, 2.4 * k, 0.0, 0.0), anim: Vec4::new(ph, sp, b.fl * self.fire_k, 0.0) };
                let slot = li * 2 + j; if self.flames.len() <= slot { self.flames.resize(slot + 1, f); } self.flames[slot] = f;
            }
        }
    }

    fn encode_casters(&self, e: &ProtocolObject<dyn MTLRenderCommandEncoder>, near: Option<(Vec3, f32)>, dynamic: bool) {
        // Static maps: the temple, frozen pieces and debris at rest; live passes: only the moving pieces.
        let rocks = self.dyn_rocks.iter().filter(|r| r.6 == dynamic).map(|r| (&r.0, r.1, r.2, r.3, r.4, r.5));
        let list: Vec<(&Draw, u32, u32, u32, Vec3, f32)> = if dynamic { rocks.collect() } else {
            self.casters.iter().map(|c| { let x = &self.draws[c.draw]; (&x.0, x.1, x.2, x.3, c.center, c.radius) }).chain(rocks).collect()
        };
        unsafe {
            for (d, first, count, base, center, radius) in list {
                if let Some((p, r)) = near { if center.distance(p) - radius > r { continue; } }
                let (first, count, base) = (&first, &count, &base);
                e.setVertexBytes_length_atIndex(NonNull::from(d).cast(), std::mem::size_of::<Draw>(), 2);
                e.drawIndexedPrimitives_indexCount_indexType_indexBuffer_indexBufferOffset_instanceCount_baseVertex_baseInstance(
                    MTLPrimitiveType::Triangle, *count as usize, MTLIndexType::UInt32, &self.ib, *first as usize * 4, 1, *base as isize, 0);
            }
        }
    }

    /// Shadow maps. Static casters (temple, frozen pieces) are rendered once into the *_static maps (again after a reset);
    /// while boulders are around, the static maps are copied into the live ones each frame and only the boulders drawn on top.
    fn encode_shadows(&mut self, cb: &ProtocolObject<dyn MTLCommandBuffer>) {
        const DIRS: [(Vec3, Vec3); 6] = [(Vec3::X, Vec3::NEG_Y), (Vec3::NEG_X, Vec3::NEG_Y), (Vec3::Y, Vec3::Z), (Vec3::NEG_Y, Vec3::NEG_Z), (Vec3::Z, Vec3::NEG_Y), (Vec3::NEG_Z, Vec3::NEG_Y)];
        // GL cube face table + flipped Y = Metal's cube layout (same face selection and s,t rules, top-left origin).
        let proj = Mat4::from_scale(Vec3::new(1.0, -1.0, 1.0)) * perspective(std::f32::consts::FRAC_PI_2, 1.0, 0.2, SHADOW_FAR);
        let face_vp = |lp: Vec3, f: usize| proj * look_at(lp, lp + DIRS[f].0, DIRS[f].1);
        for li in 0..2 { let lp = self.frame.brz_shadow[li].truncate(); for f in 0..6 { self.frame.face_vp[li * 6 + f] = face_vp(lp, f); } }
        let statics = self.brz_dirty || self.moon_dirty;
        if self.brz_dirty {
            self.brz_dirty = false;
            for li in 0..2 { for f in 0..6 { self.cube_pass(cb, &self.brz_static, li, f, false, false); } }
        }
        if self.moon_dirty { self.moon_dirty = false; self.moon_pass(cb, &self.moon_static, false, false); }
        let dynamic = self.dyn_rocks.iter().any(|r| r.6) && std::env::var("TEMPLE_NODYNSHADOW").is_err();
        if dynamic || self.live_dynamic || statics {
            unsafe {
                let blit = cb.blitCommandEncoder().unwrap();
                blit.copyFromTexture_toTexture(&self.brz_static, &self.brz_shadow);
                blit.copyFromTexture_toTexture(&self.moon_static, &self.moon_shadow);
                blit.endEncoding();
            }
            if dynamic {
                for li in 0..2 {
                    let lp = self.frame.brz_shadow[li].truncate();
                    if !self.dyn_rocks.iter().any(|r| r.6 && r.4.distance(lp) - r.5 < SHADOW_FAR) { continue; }
                    for f in 0..6 { self.cube_pass(cb, &self.brz_shadow, li, f, true, true); }
                }
                self.moon_pass(cb, &self.moon_shadow, true, true);
            }
            self.live_dynamic = dynamic;
        }
    }

    fn cube_pass(&self, cb: &ProtocolObject<dyn MTLCommandBuffer>, tex: &Tex, li: usize, f: usize, load: bool, dynamic: bool) {
        let lp = self.frame.brz_shadow[li].truncate();
        let sp = ShadowPass { vp: self.frame.face_vp[li * 6 + f], light_pos: lp.extend(SHADOW_FAR) };
        unsafe {
            let rp = MTLRenderPassDescriptor::new();
            let da = rp.depthAttachment();
            da.setTexture(Some(tex));
            da.setSlice(li * 6 + f);
            da.setLoadAction(if load { MTLLoadAction::Load } else { MTLLoadAction::Clear });
            da.setClearDepth(1.0);
            da.setStoreAction(MTLStoreAction::Store);
            let e = cb.renderCommandEncoderWithDescriptor(&rp).expect("shadow encoder");
            e.setRenderPipelineState(&self.shadow_pso);
            e.setDepthStencilState(Some(&self.shadow_depth_state));
            e.setCullMode(MTLCullMode::None);
            e.setDepthBias_slopeScale_clamp(0.0, 2.0, 0.01);
            e.setVertexBuffer_offset_atIndex(Some(&self.vb), 0, 0);
            e.setVertexBytes_length_atIndex(NonNull::from(&sp).cast(), std::mem::size_of::<ShadowPass>(), 1);
            self.encode_casters(&e, Some((lp, SHADOW_FAR)), dynamic);
            e.endEncoding();
        }
    }

    fn moon_pass(&self, cb: &ProtocolObject<dyn MTLCommandBuffer>, tex: &Tex, load: bool, dynamic: bool) {
        let sp = ShadowPass { vp: self.frame.moon_vp, light_pos: Vec4::ZERO };
        unsafe {
            let rp = MTLRenderPassDescriptor::new();
            let da = rp.depthAttachment();
            da.setTexture(Some(tex));
            da.setLoadAction(if load { MTLLoadAction::Load } else { MTLLoadAction::Clear });
            da.setClearDepth(1.0);
            da.setStoreAction(MTLStoreAction::Store);
            let e = cb.renderCommandEncoderWithDescriptor(&rp).expect("moon encoder");
            e.setRenderPipelineState(&self.moon_pso);
            e.setDepthStencilState(Some(&self.shadow_depth_state));
            e.setCullMode(MTLCullMode::None);
            e.setVertexBuffer_offset_atIndex(Some(&self.vb), 0, 0);
            e.setVertexBytes_length_atIndex(NonNull::from(&sp).cast(), std::mem::size_of::<ShadowPass>(), 1);
            self.encode_casters(&e, None, dynamic);
            e.endEncoding();
        }
    }

    /// Physics results: frozen pieces' transforms (static casters, so the static maps are redrawn), boulders, trample.
    pub fn set_piece_model(&mut self, mesh: usize, model: Mat4) {
        self.draws[mesh].0.model = model;
        if let Some(c) = self.casters.iter_mut().find(|c| c.draw == mesh) { c.center = model.transform_point3(self.local_centers[mesh]); }
        self.brz_dirty = true; self.moon_dirty = true;
    }
    /// Boulders and debris this frame: (mesh, model with its scale, scale r, kind).
    pub fn set_rocks(&mut self, rocks: &[(usize, Mat4, f32, Kind, bool)]) {
        self.dyn_rocks = rocks.iter().map(|&(mesh, model, r, kind, awake)| {
            let (_, first, count, base) = self.draws[mesh];
            let d = Draw { model, ext: Vec4::new(r, 0.0, 0.0, 0.0), tint: Vec4::ONE, kind: kind as i32, pad: [0; 3] };
            (d, first, count, base, model.transform_point3(self.local_centers[mesh]), self.radii[mesh] * r, awake)
        }).collect();
        // Pieces coming to rest join the static maps (redrawn at most every 30 frames when the resting set changed).
        let mut sig: u64 = 1469598103934665603;
        for r in self.dyn_rocks.iter().filter(|r| !r.6) {
            for v in [r.4.x, r.4.y, r.4.z] { sig = (sig ^ ((v * 100.0) as i64 as u64)).wrapping_mul(1099511628211); }
        }
        if sig != self.rest_sig && self.frame_no >= self.rest_frame + 30 && std::env::var("TEMPLE_NODYNSHADOW").is_err() { self.rest_sig = sig; self.rest_frame = self.frame_no; self.brz_dirty = true; self.moon_dirty = true; }
    }
    pub fn set_damage(&mut self, pts: &[[f32; 4]]) {
        self.damage.n = pts.len().min(96) as i32;
        for (i, p) in pts.iter().take(96).enumerate() { self.damage.pts[i] = Vec4::from(*p); }
    }
    pub fn set_trample(&self, data: &[u8]) {
        unsafe {
            let region = MTLRegion { origin: MTLOrigin { x: 0, y: 0, z: 0 }, size: MTLSize { width: 256, height: 256, depth: 1 } };
            self.trample.replaceRegion_mipmapLevel_withBytes_bytesPerRow(region, 0, NonNull::new(data.as_ptr() as *mut c_void).unwrap(), 256);
        }
    }

    /// Grass placement: reset the indirect counts (the previous frame has completed), then one compute dispatch per layer.
    fn encode_grass_fill(&self, cb: &ProtocolObject<dyn MTLCommandBuffer>) {
        unsafe {
            for g in &self.grass { *(g.args.contents().as_ptr() as *mut u32).add(1) = 0; }
            let e = cb.computeCommandEncoder().expect("compute encoder");
            e.setComputePipelineState(&self.grass_fill);
            e.setBytes_length_atIndex(NonNull::from(&self.frame).cast(), std::mem::size_of::<Frame>(), 0);
            for (i, t) in [&self.textures[13], &self.fine_h, &self.textures[15], &self.textures[2], &self.textures[5], &self.trample].iter().enumerate() {
                e.setTexture_atIndex(Some(*t), i);
            }
            for g in &self.grass {
                e.setBytes_length_atIndex(NonNull::from(&g.layer).cast(), std::mem::size_of::<GrassLayer>(), 1);
                e.setBuffer_offset_atIndex(Some(&g.tufts), 0, 2);
                e.setBuffer_offset_atIndex(Some(&g.args), 0, 3);
                let n = (g.layer.n * g.layer.n) as usize;
                e.dispatchThreads_threadsPerThreadgroup(MTLSize { width: n, height: 1, depth: 1 }, MTLSize { width: 256, height: 1, depth: 1 });
            }
            e.endEncoding();
        }
    }

    /// Bloom: high-pass into half resolution, four 13-tap downsamples, then tent upsamples accumulated back up with the
    /// v11 level factors (three.js BloomNode, radius 0.6: 0.52, 0.56, 0.60, 0.64, 0.68).
    fn encode_bloom(&self, cb: &ProtocolObject<dyn MTLCommandBuffer>, hdr: &Tex) {
        const F: [f32; 5] = [0.52, 0.56, 0.60, 0.64, 0.68];
        unsafe {
            let e = cb.computeCommandEncoder().unwrap();
            let run = |k: usize, src: &Tex, dst: &Tex, w: Option<[f32; 2]>| {
                e.setComputePipelineState(&self.bloom_k[k]);
                e.setTexture_atIndex(Some(src), 0); e.setTexture_atIndex(Some(dst), 1);
                if let Some(w) = w { e.setBytes_length_atIndex(NonNull::from(&w).cast(), 8, 0); }
                e.dispatchThreads_threadsPerThreadgroup(MTLSize { width: dst.width(), height: dst.height(), depth: 1 }, MTLSize { width: 16, height: 16, depth: 1 });
            };
            run(0, hdr, &self.bloom[0], None);
            for i in 0..4 { run(1, &self.bloom[i], &self.bloom[i + 1], None); }
            for i in (0..4).rev() { run(2, &self.bloom[i + 1], &self.bloom[i], Some([F[i], if i == 3 { F[4] } else { 1.0 }])); }
            e.endEncoding();
        }
    }

    /// v11 emitters: sparks, smoke and steam from the braziers, drips from the beams, mist banks, and the impacts.
    pub fn update_particles(&mut self, dt: f32, effects: &[(Vec3, f32, u8, f32)], height_at: impl Fn(f32, f32) -> f32) {
        let mut r = Rng(self.rng.0 ^ 0x9E37); self.rng.next();
        let mut rand = |a: f32, b: f32| a + (b - a) * r.next();
        let wind = Vec3::new(4.5, 0.0, 2.2);
        for i in 0..2 {
            let f = &self.fires[i]; let bp = f.base + Vec3::new(0.0, 1.38, 0.0); let flare = f.flare;
            let li = if f.base.x < 0.0 { 0 } else { 1 };
            if self.smoke_k > 0.02 && rand(0.0, 1.0) < self.smoke_k * dt * 14.0 {   // rising grey smoke from the dying fire
                self.parts[SMOKE].emit(bp + Vec3::new(rand(-0.2, 0.2), 0.5, rand(-0.2, 0.2)), Vec3::new(rand(-0.15, 0.15), rand(0.5, 0.9), rand(-0.15, 0.15)), rand(5.0, 8.0), 0.3, 1.8, [0.35, 0.34, 0.33, 0.35], 0.0, 0.0);
            }
            if self.fire_k < 0.02 { continue; }
            let mut spark = |sys: &mut System, rand: &mut dyn FnMut(f32, f32) -> f32, boost: f32| {
                let rr = 0.42 * rand(0.0, 1.0).sqrt(); let a = rand(0.0, 6.283); let high = rand(0.0, 1.0) < 0.04 + boost * 0.08;
                sys.emit(bp + Vec3::new(a.cos() * rr, -0.02, a.sin() * rr), Vec3::new(rand(-0.35, 0.35), if high { rand(2.2, 3.2) } else { rand(0.5, 1.4) }, rand(-0.35, 0.35)),
                    if high { rand(1.2, 2.0) } else { rand(0.4, 1.0) }, 0.008, 0.004, [1.0; 4], 0.0, if high { rand(0.4, 0.8) } else { rand(1.2, 3.0) });
            };
            if rand(0.0, 1.0) < dt * 6.0 { spark(&mut self.parts[EMBERS], &mut rand, 0.0); }
            if std::mem::take(&mut self.bursts[li]) { for _ in 0..8 { spark(&mut self.parts[EMBERS], &mut rand, 1.0); } }
            if rand(0.0, 1.0) < dt * 7.0 {                                       // dark smoke, warm from the fire below
                let k = rand(0.8, 1.2);
                self.parts[SMOKE].emit(bp + Vec3::new(rand(-0.15, 0.15), 1.5 + flare * 0.3, rand(-0.15, 0.15)), Vec3::new(rand(-0.1, 0.1), rand(0.4, 0.8), rand(-0.1, 0.1)),
                    rand(4.0, 6.5), 0.35 * k, 2.0 * k, [0.11, 0.08, 0.06, 0.32], 0.0, 0.0);
            }
            if self.fire_k < 0.02 { continue; }
            if rand(0.0, 1.0) < dt * 10.0 * self.rain_level {                         // steam where the rain meets the coals
                self.parts[SMOKE].emit(bp + Vec3::new(rand(-0.4, 0.4), 0.05, rand(-0.4, 0.4)), Vec3::new(0.0, rand(1.2, 2.2), 0.0), rand(0.8, 1.5), 0.12, 0.55, [0.55, 0.55, 0.58, 0.22], 0.0, 0.0);
            }
        }
        if !self.drips.is_empty() && rand(0.0, 1.0) < dt * 40.0 * self.frame.lm_gain.w {               // ~40 drips per second
            for _ in 0..(1 + (rand(0.0, 2.0) as usize)) {
                let q = self.drips[(rand(0.0, 1.0) * self.drips.len() as f32) as usize % self.drips.len()];
                self.parts[DRIPS].emit(q + Vec3::new(rand(-0.03, 0.03), 0.0, rand(-0.03, 0.03)), Vec3::new(0.0, -0.2, 0.0), rand(0.6, 1.4), 0.012, 0.01, [0.55, 0.6, 0.7, 1.0], 0.0, 0.0);
            }
        }
        let mut mist = |sys: &mut System, rand: &mut dyn FnMut(f32, f32) -> f32, initial: bool| {
            let a = rand(0.0, 6.283); let d = rand(4.0, 42.0); let (x, z) = (a.cos() * d, a.sin() * d);
            let life = rand(28.0, 55.0); let k = rand(0.8, 1.1);
            sys.emit(Vec3::new(x, height_at(x, z) + rand(0.6, 2.6), z), wind * 0.12, life, rand(16.0, 22.0), rand(24.0, 32.0), [0.30 * k, 0.33 * k, 0.40 * k, rand(0.05, 0.1)],
                if initial { life * rand(0.1, 0.7) } else { 0.0 }, 0.0);
        };
        if self.mist_timer < 0.0 { for _ in 0..45 { mist(&mut self.parts[MIST], &mut rand, true); } self.mist_timer = 0.9; }
        self.mist_timer -= dt; if self.mist_timer <= 0.0 { mist(&mut self.parts[MIST], &mut rand, false); self.mist_timer = 0.9; }
        // impacts (v11 rupture, chip, dustBurst; particle density 10)
        const DUST_COL: [f32; 3] = [0.08, 0.078, 0.08];
        for &(p, sz, kind, ratio) in effects {
            if kind == 3 {                                             // lightning on the temple (v11 impactBurst)
                for _ in 0..40 { let v = Vec3::new(rand(-1.0, 1.0), rand(0.2, 1.3), rand(-1.0, 1.0)).normalize() * rand(3.0, 9.0);
                    self.parts[EMBERS].emit(p, v, rand(0.5, 1.5), 0.012, 0.005, [1.0; 4], 0.0, rand(0.8, 2.5)); }
                for i in 0..12 { let g = if i % 2 == 1 { [0.5, 0.5, 0.52, 0.3] } else { [0.16, 0.14, 0.12, 0.3] };
                    self.parts[SMOKE].emit(p + Vec3::new(rand(-0.3, 0.3), rand(-0.4, 0.2), rand(-0.3, 0.3)), Vec3::new(rand(-0.3, 0.3), rand(0.6, 1.4), rand(-0.3, 0.3)), rand(1.5, 3.5), 0.3, 1.4, g, 0.0, 0.0); }
                for _ in 0..138 { let v = Vec3::new(rand(-1.0, 1.0), rand(0.1, 1.2), rand(-1.0, 1.0)).normalize() * rand(2.0, 7.0); let k = rand(0.85, 1.1);
                    self.parts[GRAVEL].emit(p, v, rand(1.2, 2.6), rand(0.025, 0.06), rand(0.02, 0.05), [0.48 * k, 0.45 * k, 0.41 * k, 1.0], 0.0, 0.0); }
            }
            let (p, sz) = if kind == 3 { (p - Vec3::new(0.0, 0.3, 0.0), 1.2) } else { (p, sz) };
            let s = if kind == 2 { sz * 2.5 } else { sz };
            let big = kind < 2 || kind == 3;
            let nb = (25.0 + 45.0 * s).clamp(10.0, if big { 220.0 } else { 120.0 }); let n = (nb * if self.dense { 3.0 } else { 1.0 }) as usize;
            for _ in 0..n {
                let a = rand(0.0, 6.283); let sp = rand(0.8, 3.5) * s.sqrt(); let k = rand(0.7, 1.1);
                self.parts[DUST].emit(p + Vec3::new(rand(-0.6, 0.6) * s, rand(0.0, 0.5), rand(-0.6, 0.6) * s), Vec3::new(a.cos() * sp, rand(0.4, 2.2) * s.sqrt(), a.sin() * sp),
                    rand(2.2, 4.8), rand(0.8, 1.6) * s.sqrt() * 0.7, rand(3.5, 7.0) * s.sqrt() * 0.7, [DUST_COL[0] * k, DUST_COL[1] * k, DUST_COL[2] * k, rand(0.18, 0.32) * 0.5], 0.0, 0.0);
            }
            for _ in 0..(nb * 0.6 * if self.dense { 10.0 } else { 1.0 }) as usize {
                let a = rand(0.0, 6.283); let sp = rand(1.0, 5.0) * s.sqrt(); let k = rand(0.5, 1.0);
                self.parts[GRAVEL].emit(p + Vec3::new(0.0, 0.3, 0.0), Vec3::new(a.cos() * sp, rand(2.5, 7.0) * s.sqrt(), a.sin() * sp), rand(1.2, 2.4),
                    rand(0.07, 0.16) * 0.7, rand(0.05, 0.12) * 0.7, [0.08 * k, 0.075 * k, 0.07 * k, 1.0], 0.0, 0.0);
            }
            // fresh chips thrown from the impact (rupture: 60 / 20; chip: by force)
            let chips = match kind { 0 => 60, 1 => 20, 3 => 0, _ => ratio.clamp(6.0, 40.0).round() as usize };
            for _ in 0..chips {
                let v = Vec3::new(rand(-1.0, 1.0), rand(0.1, 1.2), rand(-1.0, 1.0)).normalize() * rand(2.0, 7.0); let k = rand(0.85, 1.1);
                self.parts[GRAVEL].emit(p, v, rand(1.2, 2.6), rand(0.025, 0.07), rand(0.02, 0.05), [0.48 * k, 0.45 * k, 0.41 * k, 1.0], 0.0, 0.0);
            }
        }
    }

    fn encode_particles_sim(&mut self, cb: &ProtocolObject<dyn MTLCommandBuffer>, dt: f32) {
        unsafe {
            let e = cb.computeCommandEncoder().unwrap();
            e.setTexture_atIndex(Some(&self.fine_h), 0);
            for (sy, g) in self.parts.iter_mut().zip(&self.part_gpu) {
                let n = sy.staged.len();
                sy.p.dt = dt; sy.p.count = n as u32;
                if n > 0 {
                    std::ptr::copy_nonoverlapping(sy.staged.as_ptr() as *const u8, g.stage.contents().as_ptr() as *mut u8, n * 64);
                    e.setComputePipelineState(&self.part_k[0]);
                    e.setBytes_length_atIndex(NonNull::from(&sy.p).cast(), std::mem::size_of::<PParams>(), 0);
                    e.setBuffer_offset_atIndex(Some(&g.stage), 0, 1);
                    for (k, b) in [&g.a, &g.b, &g.c, &g.d].iter().enumerate() { e.setBuffer_offset_atIndex(Some(*b), 0, 2 + k); }
                    e.dispatchThreads_threadsPerThreadgroup(MTLSize { width: n, height: 1, depth: 1 }, MTLSize { width: 64, height: 1, depth: 1 });
                    sy.p.cursor = (sy.p.cursor + n as u32) % sy.p.max_n;
                    sy.staged.clear();
                }
                e.setComputePipelineState(&self.part_k[1]);
                e.setBytes_length_atIndex(NonNull::from(&sy.p).cast(), std::mem::size_of::<PParams>(), 0);
                e.setBuffer_offset_atIndex(Some(&g.a), 0, 2); e.setBuffer_offset_atIndex(Some(&g.b), 0, 3);
                e.dispatchThreads_threadsPerThreadgroup(MTLSize { width: sy.p.max_n as usize, height: 1, depth: 1 }, MTLSize { width: 256, height: 1, depth: 1 });
            }
            e.endEncoding();
        }
    }

    fn encode_particles_draw(&self, e: &ProtocolObject<dyn MTLRenderCommandEncoder>) {
        unsafe {
            e.setDepthStencilState(Some(&self.flame_depth_state));
            e.setCullMode(MTLCullMode::None);
            e.setVertexBytes_length_atIndex(NonNull::from(&self.frame).cast(), std::mem::size_of::<Frame>(), 1);
            e.setFragmentBytes_length_atIndex(NonNull::from(&self.frame).cast(), std::mem::size_of::<Frame>(), 1);
            e.setVertexTexture_atIndex(Some(&self.fine_h), 0);
            for additive in [false, true] {
                e.setRenderPipelineState(&self.part_pso[additive as usize]);
                for (sy, g) in self.parts.iter().zip(&self.part_gpu) {
                    if (sy.p.additive > 0.5) != additive { continue; }
                    e.setVertexBytes_length_atIndex(NonNull::from(&sy.p).cast(), std::mem::size_of::<PParams>(), 0);
                    e.setFragmentBytes_length_atIndex(NonNull::from(&sy.p).cast(), std::mem::size_of::<PParams>(), 0);
                    for (k, b) in [&g.a, &g.b, &g.c, &g.d].iter().enumerate() { e.setVertexBuffer_offset_atIndex(Some(*b), 0, 2 + k); }
                    e.drawPrimitives_vertexStart_vertexCount_instanceCount(MTLPrimitiveType::TriangleStrip, 0, 4, sy.p.max_n as usize);
                }
            }
        }
    }

    /// Froxel fog: light every froxel (with history from the previous camera), then integrate each column front to back.
    fn encode_fog(&mut self, cb: &ProtocolObject<dyn MTLCommandBuffer>) {
        let (view, proj) = (self.frame.view, self.frame.proj);
        let (pv, pp) = self.fog_prev.unwrap_or((view, proj));
        let jitter = (self.fog_frame as f32 * 0.618_034) % 1.0; self.fog_frame += 1;
        let alpha = if self.fog_prev.is_none() { 1.0 } else if self.flash.w > 0.05 { 0.5 } else { 0.12 };   // lightning: little history
        let v = VFParams {
            inv_proj: proj.inverse(), cam_world: view.inverse(), prev_view_proj: pp * pv, prev_view: pv,
            hfog: Vec4::new(self.fog_p[0], self.fog_p[1], 0.0, 0.004), misc: Vec4::new(0.6, self.fog_p[2], self.fog_p[3], alpha),
            amb: (self.frame.fog.truncate() / 0.9).extend(jitter), flash: self.flash,
            occ0: Vec4::new(-20.0, -1.0, -20.0, 0.4), occ_n: Vec4::new(100.0, 30.0, 100.0, 0.0),
        };
        self.fog_prev = Some((view, proj));
        let (dst, src) = (&self.fog_scat[self.fog_ping], &self.fog_scat[1 - self.fog_ping]);
        unsafe {
            let e = cb.computeCommandEncoder().unwrap();
            e.setComputePipelineState(&self.fog_k[0]);
            e.setBytes_length_atIndex(NonNull::from(&self.frame).cast(), std::mem::size_of::<Frame>(), 0);
            e.setBytes_length_atIndex(NonNull::from(&v).cast(), std::mem::size_of::<VFParams>(), 1);
            e.setTexture_atIndex(Some(&self.occ3d), 0); e.setTexture_atIndex(Some(src), 1); e.setTexture_atIndex(Some(dst), 2);
            e.dispatchThreads_threadsPerThreadgroup(MTLSize { width: 128, height: 72, depth: 64 }, MTLSize { width: 8, height: 8, depth: 4 });
            e.setComputePipelineState(&self.fog_k[1]);
            e.setTexture_atIndex(Some(dst), 0); e.setTexture_atIndex(Some(&self.fog_integ), 1);
            e.dispatchThreads_threadsPerThreadgroup(MTLSize { width: 128, height: 72, depth: 1 }, MTLSize { width: 16, height: 8, depth: 1 });
            e.endEncoding();
        }
        self.fog_ping = 1 - self.fog_ping;
    }

    /// Lightning this frame: flash on the moon (which takes the channel's direction, with its shadows), sky, fog, rain, grade;
    /// the channel's ribbons; the glow and the scorch at a temple impact.
    pub fn apply_lightning(&mut self, l: &crate::lightning::Lightning, dt: f32) {
        if self.hemi_base.0 == Vec4::ZERO { self.hemi_base = (self.frame.hemi_sky, self.frame.hemi_ground); }
        let f = l.flash;
        self.frame.rain.y = f;
        let dir = l.light_dir();
        self.frame.flash_dir = dir.extend(0.0);
        let moon_col = srgb_to_linear(0x9db3e0).lerp(srgb_to_linear(0xe6ecff), f.clamp(0.0, 1.0));
        self.frame.moon_col = (moon_col * (0.08 + f * 9.0)).extend(0.0);
        if dir.distance(self.moon_dir_last) > 1e-4 {
            self.moon_dir_last = dir;
            self.frame.moon_dir = dir.extend(0.0);
            self.frame.moon_vp = ortho(-42.0, 42.0, -42.0, 42.0, 1.0, 180.0) * look_at(dir * 60.0, Vec3::ZERO, if dir.y.abs() > 0.99 { Vec3::Z } else { Vec3::Y });
            self.moon_dirty = true;                                   // the static moon map follows the new direction
        }
        let hk = (0.3 + f * 3.5) / 0.3;
        self.frame.hemi_sky = self.hemi_base.0 * hk; self.frame.hemi_ground = self.hemi_base.1 * hk;
        self.flash = dir.extend(f * 9.0);                             // fog: max(0, moon - 0.08)
        self.frame.strike = l.glow_pos.extend(l.glow * 250.0);
        self.bolt_u = BoltU { t: l.bolt[0], stroke: l.bolt[1], lead: l.bolt[2], on: l.bolt[3] };
        if l.segs_dirty || self.bolt_n != l.segs.len() {
            let n = l.segs.len().min(8192);
            unsafe { std::ptr::copy_nonoverlapping(l.segs.as_ptr() as *const u8, self.bolt_segs.contents().as_ptr() as *mut u8, n * 32); }
            self.bolt_n = n;
        }
        for &p in &l.impacts { self.scorches.push((p, 0.0)); if self.scorches.len() > 20 { self.scorches.remove(0); } }
        for s in self.scorches.iter_mut() { s.1 += dt; }
        self.damage.ns = self.scorches.len() as i32;
        for (i, s) in self.scorches.iter().enumerate() { self.damage.scorch[i] = s.0.extend((-s.1 * 1.4).exp()); }
    }

    /// Screen-space reflections at half resolution, then mixed into the water by its mask.
    fn encode_ssr(&self, cb: &ProtocolObject<dyn MTLCommandBuffer>) {
        let (hdr, nrm, depth, ssr) = (self.hdr.as_ref().unwrap(), self.nrm.as_ref().unwrap(), self.depth.as_ref().unwrap(), self.ssr.as_ref().unwrap());
        unsafe {
            let e = cb.computeCommandEncoder().unwrap();
            e.setComputePipelineState(&self.ssr_k[0]);
            e.setBytes_length_atIndex(NonNull::from(&self.frame).cast(), std::mem::size_of::<Frame>(), 0);
            e.setTexture_atIndex(Some(hdr), 0); e.setTexture_atIndex(Some(nrm), 1); e.setTexture_atIndex(Some(depth), 2); e.setTexture_atIndex(Some(ssr), 3);
            e.dispatchThreads_threadsPerThreadgroup(MTLSize { width: ssr.width(), height: ssr.height(), depth: 1 }, MTLSize { width: 16, height: 16, depth: 1 });
            e.setComputePipelineState(&self.ssr_k[1]);
            e.setTexture_atIndex(Some(hdr), 0); e.setTexture_atIndex(Some(nrm), 1); e.setTexture_atIndex(Some(ssr), 2);
            let dbg: f32 = if std::env::var("TEMPLE_DEBUG").as_deref() == Ok("ssr") { 1.0 } else { 0.0 };
            e.setBytes_length_atIndex(NonNull::from(&dbg).cast(), 4, 0);
            e.dispatchThreads_threadsPerThreadgroup(MTLSize { width: hdr.width(), height: hdr.height(), depth: 1 }, MTLSize { width: 16, height: 16, depth: 1 });
            e.endEncoding();
        }
    }

    /// v11 Phase 11 applyDay: sun, sky, exposure, fog, mist, wind, rain, fire, smoke, wetness — all curves of one state t.
    pub fn apply_day(&mut self, dt: f32) {
        let ss = |a: f32, b: f32, x: f32| { let t = ((x - a) / (b - a)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) };
        let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
        if self.day_t != self.day_target {
            self.day_t = if self.day_target > self.day_t { (self.day_t + dt / 20.0).min(self.day_target) } else { (self.day_t - dt / 20.0).max(self.day_target) };
        }
        let t = self.day_t;
        let d = ss(0.15, 0.75, t);
        let el = lerp(-10.0, 28.0, ss(0.2, 1.0, t)).to_radians();
        let dawn = ss(0.2, 0.45, t) * (1.0 - ss(0.6, 0.9, t));
        let sun_dir = Vec3::new(0.82 * el.cos(), el.sin(), 0.48 * el.cos()).normalize();
        let sun_col = Vec3::new(1.0, 0.55, 0.3).lerp(Vec3::new(1.0, 0.88, 0.72), ss(0.03, 0.35, el));
        self.frame.day = Vec4::new(d, dawn, 1.0 - ss(0.1, 0.7, t), self.frame.day.w);
        self.frame.sun_dir = sun_dir.extend(0.0); self.frame.sun_col = sun_col.extend(0.0);
        let mut moon_i = self.frame.moon_col.truncate().length() / srgb_to_linear(0x9db3e0).length();   // current moon / flash intensity
        let mut hemi_i = 0.3 * self.frame.hemi_sky.length() / self.hemi_base.0.length().max(1e-6);
        if d > 0.001 {                                                // the moon light becomes the sun
            let dir = sun_dir;
            if dir.distance(self.moon_dir_last) > 0.002 {
                self.moon_dir_last = dir; self.frame.moon_dir = dir.extend(0.0);
                self.frame.moon_vp = ortho(-42.0, 42.0, -42.0, 42.0, 1.0, 180.0) * look_at(dir * 80.0, Vec3::ZERO, Vec3::Y);
                self.moon_dirty = true;
            }
            moon_i = lerp(moon_i, 6.0 * ss(-0.03, 0.26, el), d);
            let col = srgb_to_linear(0x9db3e0).lerp(sun_col, d);
            self.frame.moon_col = (col * moon_i).extend(0.0);
            hemi_i = lerp(hemi_i, 0.9 * (0.25 + 0.75 * ss(-0.05, 0.3, el)), d);
            let k = hemi_i / 0.3; self.frame.hemi_sky = self.hemi_base.0 * k; self.frame.hemi_ground = self.hemi_base.1 * k;
            self.flash = dir.extend((moon_i - 0.08).max(0.0) * (1.0 - d * 0.85));   // by day: sun shafts in the mist
        }
        // baked light: the moon's comes from the wrong side by day
        let lmu_moon = lerp(moon_i / 1.1, 0.0, d); let lmu_sky = hemi_i / 0.8;
        self.frame.lmu.x = lmu_moon; self.frame.lmu.y = lmu_sky;
        self.frame.lm_gain.z = self.cool_w.0 * lmu_moon + self.cool_w.1 * lmu_sky;
        self.exposure = lerp(1.3, 0.75, d);
        let fog = srgb_to_linear(0x1c2430).lerp(Vec3::new(0.55, 0.42, 0.42), dawn * 0.6).lerp(Vec3::new(0.5, 0.56, 0.64), d * (1.0 - dawn * 0.5));
        self.frame.fog = fog.extend(self.frame.fog.w);
        let mist_up = (std::f32::consts::PI * ((t - 0.25) / 0.7).clamp(0.0, 1.0)).sin();   // morning mist: thick and low, then lifting
        self.fog_p = [lerp(0.025, 0.006, d) + 0.03 * mist_up, lerp(0.3, 0.6, d), lerp(0.08, 0.015, d), lerp(0.035, 0.02, d)];
        for g in self.grass.iter_mut() { g.layer.wind = lerp(1.0, 0.35, d); }
        self.rain_level = self.rain_base * (1.0 - ss(0.0, 0.25, t));
        self.fire_k = 1.0 - ss(0.25, 0.45, t);
        self.smoke_k = ss(0.3, 0.45, t) * (1.0 - ss(0.6, 0.85, t));
        self.frame.rain.x = self.rain_level;
        self.frame.occ.w = if !self.hq || std::env::var("TEMPLE_NOSHADOW").is_ok() { 1.0 } else { 0.0 };   // 'High quality' off: no brazier shadows (v11)
        self.frame.lm_gain.w = (self.rain_level / 0.6).min(1.0).max(0.85 * d);   // still wet the morning after
        self.frame.day.w = if self.fire_k > 0.02 { (self.fires[0].fl + self.fires[1].fl) * 0.5 * self.fire_k.max(0.06) } else { 0.06 };
    }

    /// Tufts drawn in the last completed frame, per layer.
    pub fn grass_counts(&self) -> Vec<u32> {
        self.grass.iter().map(|g| unsafe { *(g.args.contents().as_ptr() as *const u32).add(1) }).collect()
    }

    /// Encodes the scene and the tone mapping into `out` (the drawable, or a capture texture).
    pub fn encode(&mut self, cb: &ProtocolObject<dyn MTLCommandBuffer>, out: &ProtocolObject<dyn MTLTexture>, cam: &Camera, time: f32, capture: bool) {
        let (w, h) = unsafe { (out.width(), out.height()) };
        let rs = if self.hq { 1.0 } else { 0.5 };                     // v11 'High quality' off: pixel ratio 1 instead of ~2
        let (sw, sh) = (((w as f32 * rs) as usize).max(1), ((h as f32 * rs) as usize).max(1));
        self.ensure_targets(sw, sh);
        let aspect = w as f32 / h as f32;
        let proj = perspective_infinite_reverse(cam.fov_y_deg.to_radians(), aspect, 0.1);
        let view = look_at(cam.pos, cam.target, Vec3::Y);
        self.frame.view_proj = proj * view;
        self.frame.inv_view_proj = (proj * view).inverse();
        self.frame.view = view; self.frame.proj = proj;
        self.frame.screen = Vec4::new(sw as f32, sh as f32, 0.0, 0.0);
        self.frame.cam_pos = cam.pos.extend(time);
        let dt = (time - self.last_time).clamp(0.0, 0.1);
        self.last_time = time;
        self.update_fires(time, dt);
        self.encode_shadows(cb);
        self.frame_no += 1;
        if self.grass_on { self.encode_grass_fill(cb); }
        self.encode_particles_sim(cb, dt);
        self.encode_fog(cb);
        let hdr = self.hdr.as_ref().unwrap();
        let depth = self.depth.as_ref().unwrap();
        unsafe {
            let rp = MTLRenderPassDescriptor::new();
            let ca = rp.colorAttachments().objectAtIndexedSubscript(0);
            ca.setTexture(Some(hdr));
            ca.setLoadAction(MTLLoadAction::Clear);
            ca.setStoreAction(MTLStoreAction::Store);
            let f = self.frame.fog;
            ca.setClearColor(MTLClearColor { red: f.x as f64, green: f.y as f64, blue: f.z as f64, alpha: 1.0 });
            let c1 = rp.colorAttachments().objectAtIndexedSubscript(1);
            c1.setTexture(Some(self.nrm.as_ref().unwrap()));
            c1.setLoadAction(MTLLoadAction::Clear);
            c1.setClearColor(MTLClearColor { red: 0.0, green: 0.0, blue: 0.0, alpha: 0.0 });
            c1.setStoreAction(MTLStoreAction::Store);
            let da = rp.depthAttachment();
            da.setTexture(Some(depth));
            da.setLoadAction(MTLLoadAction::Clear);
            da.setClearDepth(0.0);
            da.setStoreAction(MTLStoreAction::Store);                        // read by the reflections
            let e = cb.renderCommandEncoderWithDescriptor(&rp).expect("scene encoder");
            e.setRenderPipelineState(&self.scene_pso);
            e.setDepthStencilState(Some(&self.depth_state));
            e.setCullMode(MTLCullMode::Back);
            e.setFrontFacingWinding(MTLWinding::CounterClockwise);
            e.setVertexBuffer_offset_atIndex(Some(&self.vb), 0, 0);
            let fr = NonNull::from(&self.frame).cast::<c_void>();
            let fsz = std::mem::size_of::<Frame>();
            e.setVertexBytes_length_atIndex(fr, fsz, 1);
            e.setFragmentBytes_length_atIndex(fr, fsz, 1);
            e.setFragmentBytes_length_atIndex(NonNull::from(&self.damage).cast(), std::mem::size_of::<Damage>(), 3);
            for (i, t) in self.textures.iter().enumerate() { e.setFragmentTexture_atIndex(Some(t), i); }
            e.setFragmentTexture_atIndex(Some(&self.brz_shadow), self.textures.len());
            e.setFragmentTexture_atIndex(Some(&self.moon_shadow), self.textures.len() + 1);
            e.setFragmentSamplerState_atIndex(Some(&self.s_rep), 0);
            e.setFragmentSamplerState_atIndex(Some(&self.s_clamp), 1);
            e.setFragmentTexture_atIndex(Some(&self.fog_integ), 24);
            // sky first, at infinite depth, without writing depth: the scene covers it
            e.setRenderPipelineState(&self.sky_pso);
            e.setDepthStencilState(Some(&self.sky_depth_state));
            e.drawPrimitives_vertexStart_vertexCount(MTLPrimitiveType::Triangle, 0, 3);
            e.setRenderPipelineState(&self.scene_pso);
            e.setDepthStencilState(Some(&self.depth_state));
            let rocks = self.dyn_rocks.iter().map(|r| (&r.0, &r.1, &r.2, &r.3));   // all, awake or at rest
            for (d, first, count, base) in self.draws.iter().map(|x| (&x.0, &x.1, &x.2, &x.3)).filter(|x| x.0.kind != Kind::Rock as i32 && x.0.kind != Kind::Frag as i32 && (self.land_on || x.0.kind != Kind::Land as i32)).chain(rocks) {
                let dp = NonNull::from(d).cast::<c_void>();
                e.setVertexBytes_length_atIndex(dp, std::mem::size_of::<Draw>(), 2);
                e.setFragmentBytes_length_atIndex(dp, std::mem::size_of::<Draw>(), 2);
                e.drawIndexedPrimitives_indexCount_indexType_indexBuffer_indexBufferOffset_instanceCount_baseVertex_baseInstance(
                    MTLPrimitiveType::Triangle, *count as usize, MTLIndexType::UInt32, &self.ib, *first as usize * 4, 1, *base as isize, 0);
            }
            if self.grass_on {
                e.setRenderPipelineState(&self.grass_pso);
                e.setCullMode(MTLCullMode::None);
                e.setVertexBuffer_offset_atIndex(Some(&self.blade_vb), 0, 0);
                e.setVertexBytes_length_atIndex(fr, fsz, 2);
                for g in &self.grass {
                    e.setVertexBuffer_offset_atIndex(Some(&g.tufts), 0, 1);
                    e.setVertexBytes_length_atIndex(NonNull::from(&g.layer).cast(), std::mem::size_of::<GrassLayer>(), 3);
                    e.drawIndexedPrimitives_indexType_indexBuffer_indexBufferOffset_indirectBuffer_indirectBufferOffset(
                        MTLPrimitiveType::Triangle, MTLIndexType::UInt16, &self.blade_ib, 0, &g.args, 0);
                }
            }
            // flames: additive, depth-tested, not written
            e.setRenderPipelineState(&self.flame_pso);
            e.setDepthStencilState(Some(&self.flame_depth_state));
            e.setCullMode(MTLCullMode::None);
            e.setVertexBytes_length_atIndex(NonNull::new(self.flames.as_ptr() as *mut c_void).unwrap(), std::mem::size_of::<FlameInst>() * self.flames.len(), 0);
            e.setVertexBytes_length_atIndex(fr, fsz, 1);
            e.setFragmentTexture_atIndex(Some(&self.flipbook), 0);
            if std::env::var("TEMPLE_NOFLAMES").is_err() && self.fire_k > 0.02 { e.drawPrimitives_vertexStart_vertexCount_instanceCount(MTLPrimitiveType::TriangleStrip, 0, 4, self.flames.len()); }
            if self.rain_on && self.rain_level > 0.01 {
                let near = RainLayer { b: 34.0, h: 22.0, y_off: 0.4, layer: 0.0 };
                let far = RainLayer { b: 140.0, h: 30.0, y_off: 0.3, layer: 1.0 };
                let occ = &self.textures[15];
                e.setVertexBytes_length_atIndex(fr, fsz, 1);
                for (buf, layer, n) in [(&self.rain_far, &far, 14000usize), (&self.rain_near, &near, 9000)] {
                    e.setRenderPipelineState(&self.rain_pso[0]);
                    e.setVertexBuffer_offset_atIndex(Some(buf), 0, 0);
                    e.setVertexBytes_length_atIndex(NonNull::from(layer).cast(), std::mem::size_of::<RainLayer>(), 2);
                    e.setVertexTexture_atIndex(Some(occ), 0);
                    e.drawPrimitives_vertexStart_vertexCount_instanceCount(MTLPrimitiveType::TriangleStrip, 0, 4, n);
                }
                // splashes of the near drops: crowns (layer 0 = camera-facing) and rings (layer 1 = flat)
                e.setVertexBuffer_offset_atIndex(Some(&self.rain_near), 0, 0);
                e.setVertexTexture_atIndex(Some(&self.fine_h), 0);
                e.setVertexTexture_atIndex(Some(occ), 1);
                for (k, lay) in [(1usize, 0.0f32), (2, 1.0)] {
                    let l = RainLayer { layer: lay, ..near };
                    e.setRenderPipelineState(&self.rain_pso[k]);
                    e.setVertexBytes_length_atIndex(NonNull::from(&l).cast(), std::mem::size_of::<RainLayer>(), 2);
                    e.drawPrimitives_vertexStart_vertexCount_instanceCount(MTLPrimitiveType::TriangleStrip, 0, 4, 9000);
                }
            }
            self.encode_particles_draw(&e);
            if self.bolt_n > 0 && self.bolt_u.on > 0.0 {
                e.setRenderPipelineState(&self.bolt_pso);
                e.setDepthStencilState(Some(&self.flame_depth_state));
                e.setVertexBuffer_offset_atIndex(Some(&self.bolt_segs), 0, 0);
                e.setVertexBytes_length_atIndex(fr, fsz, 1);
                e.setFragmentBytes_length_atIndex(NonNull::from(&self.bolt_u).cast(), std::mem::size_of::<BoltU>(), 0);
                e.drawPrimitives_vertexStart_vertexCount_instanceCount(MTLPrimitiveType::TriangleStrip, 0, 4, self.bolt_n);
            }
            e.endEncoding();
            if self.ssr_on { self.encode_ssr(cb); }
            self.encode_bloom(cb, hdr);

            let rp = MTLRenderPassDescriptor::new();
            let ca = rp.colorAttachments().objectAtIndexedSubscript(0);
            ca.setTexture(Some(out));
            ca.setLoadAction(MTLLoadAction::DontCare);
            ca.setStoreAction(MTLStoreAction::Store);
            let e = cb.renderCommandEncoderWithDescriptor(&rp).expect("tone encoder");
            e.setRenderPipelineState(if capture { &self.tone_pso_capture } else { &self.tone_pso });
            e.setFragmentTexture_atIndex(Some(hdr), 0);
            e.setFragmentTexture_atIndex(Some(&self.bloom[0]), 1);
            let post = Post { exposure: self.exposure, bloom: if std::env::var("TEMPLE_NOBLOOM").is_ok() || !self.hq { 0.0 } else { 0.55 }, aspect: w as f32 / h as f32, time, debug: match std::env::var("TEMPLE_DEBUG").as_deref() { Ok("nan") => 1.0, Ok("hot") => 2.0, _ => 0.0 }, pad: [self.frame.rain.y, self.bars, 0.0] };
            e.setFragmentBytes_length_atIndex(NonNull::from(&post).cast(), std::mem::size_of::<Post>(), 0);
            e.drawPrimitives_vertexStart_vertexCount(MTLPrimitiveType::Triangle, 0, 3);
            e.setRenderPipelineState(&self.ui_pso[capture as usize]);
            for (t, r) in self.ui_tex.iter().flatten() {
                if r[4] <= 0.001 { continue; }
                let q = UiQuad { rect: [r[0], r[1], r[2], r[3]], screen: [w as f32, h as f32, r[4], 0.0] };
                e.setVertexBytes_length_atIndex(NonNull::from(&q).cast(), std::mem::size_of::<UiQuad>(), 0);
                e.setFragmentBytes_length_atIndex(NonNull::from(&q).cast(), std::mem::size_of::<UiQuad>(), 0);
                e.setFragmentTexture_atIndex(Some(t), 0);
                e.drawPrimitives_vertexStart_vertexCount(MTLPrimitiveType::TriangleStrip, 0, 4);
            }
            e.endEncoding();
        }
    }

    /// The interface layers (v11 menu): uploaded when redrawn.
    pub fn set_ui(&mut self, layers: &mut [Option<crate::ui::Layer>]) {
        if self.ui_tex.len() < layers.len() { self.ui_tex.resize_with(layers.len(), || None); }
        for (i, l) in layers.iter_mut().enumerate() {
            match l {
                None => self.ui_tex[i] = None,
                Some(l) => {
                    let (pw, ph) = (l.pix.width() as usize, l.pix.height() as usize);
                    let rect = [l.x, l.y, pw as f32, ph as f32, l.alpha];
                    if !l.dirty { if let Some((_, r)) = &mut self.ui_tex[i] { *r = rect; } continue; }
                    l.dirty = false;
                    let need = self.ui_tex[i].as_ref().map(|(t, _)| unsafe { t.width() != pw || t.height() != ph }).unwrap_or(true);
                    if need { self.ui_tex[i] = Some((target(&self.device, MTLPixelFormat::RGBA8Unorm, pw, ph, MTLTextureUsage::ShaderRead, MTLStorageMode::Shared), rect)); }
                    let (t, r) = self.ui_tex[i].as_mut().unwrap(); *r = rect;
                    unsafe {
                        let region = MTLRegion { origin: MTLOrigin { x: 0, y: 0, z: 0 }, size: MTLSize { width: pw, height: ph, depth: 1 } };
                        t.replaceRegion_mipmapLevel_withBytes_bytesPerRow(region, 0, NonNull::new(l.pix.data().as_ptr() as *mut c_void).unwrap(), pw * 4);
                    }
                }
            }
        }
    }
    pub fn clear_scorches(&mut self) { self.scorches.clear(); self.damage.ns = 0; }

    pub fn capture_texture(&self, w: usize, h: usize) -> Tex {
        target(&self.device, MTLPixelFormat::RGBA8Unorm, w, h, MTLTextureUsage::RenderTarget, MTLStorageMode::Shared)
    }
}

pub fn save_png(t: &ProtocolObject<dyn MTLTexture>, path: &str) {
    unsafe {
        let (w, h) = (t.width(), t.height());
        let mut px = vec![0u8; w * h * 4];
        let region = MTLRegion { origin: MTLOrigin { x: 0, y: 0, z: 0 }, size: MTLSize { width: w, height: h, depth: 1 } };
        t.getBytes_bytesPerRow_fromRegion_mipmapLevel(NonNull::new(px.as_mut_ptr() as *mut c_void).unwrap(), w * 4, region, 0);
        image::save_buffer(path, &px, w as u32, h as u32, image::ColorType::Rgba8).expect("png");
    }
}

/// Right-handed view matrix (camera looks down -Z).
pub fn look_at(eye: Vec3, target: Vec3, up: Vec3) -> Mat4 {
    let f = (target - eye).normalize();
    let s = f.cross(up).normalize();
    let u = s.cross(f);
    Mat4::from_cols(Vec4::new(s.x, u.x, -f.x, 0.0), Vec4::new(s.y, u.y, -f.y, 0.0), Vec4::new(s.z, u.z, -f.z, 0.0),
        Vec4::new(-s.dot(eye), -u.dot(eye), f.dot(eye), 1.0))
}

/// Right-handed projection, infinite far plane, reverse Z (depth 1 at the near plane, 0 at infinity), Metal clip space.
pub fn perspective_infinite_reverse(fov_y: f32, aspect: f32, near: f32) -> Mat4 {
    let f = 1.0 / (0.5 * fov_y).tan();
    Mat4::from_cols(Vec4::new(f / aspect, 0.0, 0.0, 0.0), Vec4::new(0.0, f, 0.0, 0.0), Vec4::new(0.0, 0.0, 0.0, -1.0), Vec4::new(0.0, 0.0, near, 0.0))
}

/// Right-handed perspective with a near and far plane, Metal depth 0..1 (not reversed: shadow maps).
pub fn perspective(fov_y: f32, aspect: f32, near: f32, far: f32) -> Mat4 {
    let f = 1.0 / (0.5 * fov_y).tan();
    Mat4::from_cols(Vec4::new(f / aspect, 0.0, 0.0, 0.0), Vec4::new(0.0, f, 0.0, 0.0), Vec4::new(0.0, 0.0, far / (near - far), -1.0), Vec4::new(0.0, 0.0, near * far / (near - far), 0.0))
}

/// Right-handed orthographic projection, Metal depth 0..1.
pub fn ortho(l: f32, r: f32, b: f32, t: f32, n: f32, f: f32) -> Mat4 {
    Mat4::from_cols(Vec4::new(2.0 / (r - l), 0.0, 0.0, 0.0), Vec4::new(0.0, 2.0 / (t - b), 0.0, 0.0), Vec4::new(0.0, 0.0, -1.0 / (f - n), 0.0),
        Vec4::new(-(r + l) / (r - l), -(t + b) / (t - b), -n / (f - n), 1.0))
}
