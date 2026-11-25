//! Metal renderer: scene pass into a half-float target, then tone mapping into the window (or a capture texture).
use std::ffi::c_void;
use std::ptr::NonNull;

use glam::{Mat4, Vec3, Vec4};
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_foundation::{NSString, NSURL};
use objc2_metal::*;

use crate::scene::{Kind, Scene};

type Dev = ProtocolObject<dyn MTLDevice>;
type Tex = Retained<ProtocolObject<dyn MTLTexture>>;
type Buf = Retained<ProtocolObject<dyn MTLBuffer>>;

#[repr(C)]
#[derive(Clone, Copy)]
struct Frame { view_proj: Mat4, cam_pos: Vec4, lm_k: [Vec4; 6], lmu: Vec4, lm_gain: Vec4, braz_tint: Vec4, hemi_sky: Vec4, hemi_ground: Vec4, fog: Vec4, occ: Vec4 }

#[repr(C)]
#[derive(Clone, Copy)]
struct Draw { model: Mat4, ext: Vec4, tint: Vec4, kind: i32, pad: [i32; 3] }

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
    textures: Vec<Tex>,             // bound in order to fs_scene texture slots 0..7
    hdr: Option<Tex>,
    depth: Option<Tex>,
    size: (usize, usize),
    frame: Frame,
    pub exposure: f32,
    pub stats: String,
}

pub const HDR_FMT: MTLPixelFormat = MTLPixelFormat::RGBA16Float;
pub const OUT_FMT: MTLPixelFormat = MTLPixelFormat::BGRA8Unorm_sRGB;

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
        let lib_path = concat!(env!("OUT_DIR"), "/scene.metallib");
        let lib = unsafe { dev.newLibraryWithURL_error(&NSURL::fileURLWithPath(&NSString::from_str(lib_path))) }.expect("metallib");
        let func = |n: &str| unsafe { lib.newFunctionWithName(&NSString::from_str(n)) }.unwrap_or_else(|| panic!("no shader {n}"));
        let pso = |vs: &str, fs: &str, fmt: MTLPixelFormat, depth: bool| unsafe {
            let d = MTLRenderPipelineDescriptor::new();
            d.setVertexFunction(Some(&func(vs)));
            d.setFragmentFunction(Some(&func(fs)));
            d.colorAttachments().objectAtIndexedSubscript(0).setPixelFormat(fmt);
            if depth { d.setDepthAttachmentPixelFormat(MTLPixelFormat::Depth32Float); }
            dev.newRenderPipelineStateWithDescriptor_error(&d).expect("pipeline")
        };
        let scene_pso = pso("vs_scene", "fs_scene", HDR_FMT, true);
        let tone_pso = pso("vs_full", "fs_tonemap", OUT_FMT, false);
        let tone_pso_capture = pso("vs_full", "fs_tonemap", MTLPixelFormat::RGBA8Unorm_sRGB, false);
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
        let draws = scene.meshes.iter().map(|m| (Draw { model: m.model, ext: Vec4::from(m.ext), tint: Vec3::from(m.tint).extend(1.0), kind: m.kind as i32, pad: [0; 3] }, m.first_index, m.index_count, m.base_vertex)).collect();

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
        let cool_t = w["moon"].as_f64().unwrap() as f32 * moon + w["sky"].as_f64().unwrap() as f32 * sky;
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
        };
        let counts = [Kind::Temple, Kind::Loose, Kind::Terrain, Kind::Cliff, Kind::Brazier, Kind::Coals].map(|k| scene.meshes.iter().filter(|m| m.kind == k).count());
        let stats = format!("{{\"meshes\":{},\"vertices\":{},\"triangles\":{},\"temple\":{},\"loose\":{},\"terrain\":{},\"cliffs\":{},\"braziers\":{},\"coals\":{}}}",
            scene.meshes.len(), scene.vertices.len(), scene.indices.len() / 3, counts[0], counts[1], counts[2], counts[3], counts[4], counts[5]);
        Renderer { device, scene_pso, tone_pso, tone_pso_capture, depth_state, s_rep, s_clamp, vb, ib, draws, textures, hdr: None, depth: None, size: (0, 0), frame, exposure: 1.3, stats }
    }

    fn ensure_targets(&mut self, w: usize, h: usize) {
        if self.size == (w, h) && self.hdr.is_some() { return; }
        self.hdr = Some(target(&self.device, HDR_FMT, w, h, MTLTextureUsage::RenderTarget | MTLTextureUsage::ShaderRead, MTLStorageMode::Private));
        self.depth = Some(target(&self.device, MTLPixelFormat::Depth32Float, w, h, MTLTextureUsage::RenderTarget, MTLStorageMode::Memoryless));
        self.size = (w, h);
    }

    /// Encodes the scene and the tone mapping into `out` (the drawable, or a capture texture).
    pub fn encode(&mut self, cb: &ProtocolObject<dyn MTLCommandBuffer>, out: &ProtocolObject<dyn MTLTexture>, cam: &Camera, time: f32, capture: bool) {
        let (w, h) = unsafe { (out.width(), out.height()) };
        self.ensure_targets(w, h);
        let aspect = w as f32 / h as f32;
        let proj = perspective_infinite_reverse(cam.fov_y_deg.to_radians(), aspect, 0.1);
        let view = look_at(cam.pos, cam.target, Vec3::Y);
        self.frame.view_proj = proj * view;
        self.frame.cam_pos = cam.pos.extend(time);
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
            let da = rp.depthAttachment();
            da.setTexture(Some(depth));
            da.setLoadAction(MTLLoadAction::Clear);
            da.setClearDepth(0.0);
            da.setStoreAction(MTLStoreAction::DontCare);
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
            for (i, t) in self.textures.iter().enumerate() { e.setFragmentTexture_atIndex(Some(t), i); }
            e.setFragmentSamplerState_atIndex(Some(&self.s_rep), 0);
            e.setFragmentSamplerState_atIndex(Some(&self.s_clamp), 1);
            for (d, first, count, base) in &self.draws {
                let dp = NonNull::from(d).cast::<c_void>();
                e.setVertexBytes_length_atIndex(dp, std::mem::size_of::<Draw>(), 2);
                e.setFragmentBytes_length_atIndex(dp, std::mem::size_of::<Draw>(), 2);
                e.drawIndexedPrimitives_indexCount_indexType_indexBuffer_indexBufferOffset_instanceCount_baseVertex_baseInstance(
                    MTLPrimitiveType::Triangle, *count as usize, MTLIndexType::UInt32, &self.ib, *first as usize * 4, 1, *base as isize, 0);
            }
            e.endEncoding();

            let rp = MTLRenderPassDescriptor::new();
            let ca = rp.colorAttachments().objectAtIndexedSubscript(0);
            ca.setTexture(Some(out));
            ca.setLoadAction(MTLLoadAction::DontCare);
            ca.setStoreAction(MTLStoreAction::Store);
            let e = cb.renderCommandEncoderWithDescriptor(&rp).expect("tone encoder");
            e.setRenderPipelineState(if capture { &self.tone_pso_capture } else { &self.tone_pso });
            e.setFragmentTexture_atIndex(Some(hdr), 0);
            e.setFragmentBytes_length_atIndex(NonNull::from(&self.exposure).cast(), 4, 0);
            e.drawPrimitives_vertexStart_vertexCount(MTLPrimitiveType::Triangle, 0, 3);
            e.endEncoding();
        }
    }

    pub fn capture_texture(&self, w: usize, h: usize) -> Tex {
        target(&self.device, MTLPixelFormat::RGBA8Unorm_sRGB, w, h, MTLTextureUsage::RenderTarget, MTLStorageMode::Shared)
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
