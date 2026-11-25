//! Temple of the Storm — native Metal viewer (Phase 12).
//! 12.1: window, CAMetalLayer, frame timing.  12.2: the Blender scene with its baked lighting, measurement shots.
//! Keys: 1-8 measurement shots, G grass on/off, Esc quits.  Env: TEMPLE_ASSETS (folder), TEMPLE_SHOT (name), TEMPLE_CAPTURE (png path),
//! TEMPLE_EXIT_AFTER (seconds, prints a JSON summary).
#![allow(unused_unsafe)]

mod render;
mod scene;

use std::time::Instant;

use glam::Vec3;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_app_kit::NSView;
use objc2_core_foundation::CGSize;
use objc2_metal::*;
use objc2_quartz_core::{CAMetalDrawable, CAMetalLayer};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::application::ApplicationHandler;
use winit::event::{ElementState, KeyEvent, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{Window, WindowId};

use render::{Camera, Renderer};

/// The measurement shots of the web viewer (camera -> target).
const SHOTS: [(&str, [f32; 3], [f32; 3]); 8] = [
    ("rain", [3.6, 2.1, 1.4], [4.8, 1.5, 14.0]),
    ("brazier", [8.5, 2.6, 13.5], [2.8, 0.8, 5.0]),
    ("wide", [26.0, 12.0, 30.0], [0.0, 2.5, 0.0]),
    ("stone", [-6.4, 2.2, 9.8], [-5.4, 3.0, 4.6]),
    ("low", [-15.0, 0.7, 13.0], [-5.0, 1.6, 2.0]),
    ("field", [20.0, 1.2, 22.0], [8.0, 0.8, 8.0]),
    ("plaza", [4.5, 2.0, 12.0], [6.0, 2.4, 60.0]),
    ("wave", [16.0, 9.0, -16.0], [-1.0, 4.0, -33.0]),
];

struct Gpu { queue: Retained<ProtocolObject<dyn MTLCommandQueue>>, layer: Retained<CAMetalLayer>, renderer: Renderer }

#[derive(Default)]
struct Stats { frames: u32, cpu_ms_sum: f64, gpu_ms_sum: f64, gpu_n: u32, window_start: Option<Instant>, total_frames: u64 }

struct App {
    window: Option<Window>,
    gpu: Option<Gpu>,
    start: Instant,
    last: Instant,
    stats: Stats,
    pending: Option<Retained<ProtocolObject<dyn MTLCommandBuffer>>>,
    exit_after: Option<f64>,
    capture: Option<String>,
    shot: usize,
    report: Vec<(f64, f64)>,
    load_ms: f64,
    tufts: Vec<u32>,
}

fn attach_layer(window: &Window, device: &ProtocolObject<dyn MTLDevice>) -> Retained<CAMetalLayer> {
    let handle = window.window_handle().expect("window handle");
    let RawWindowHandle::AppKit(h) = handle.as_raw() else { panic!("not an AppKit window") };
    // SAFETY: winit gives a live NSView pointer, and we are on the main thread.
    let view: &NSView = unsafe { h.ns_view.cast::<NSView>().as_ref() };
    let layer = unsafe { CAMetalLayer::new() };
    unsafe {
        layer.setDevice(Some(device));
        layer.setPixelFormat(render::OUT_FMT);
        layer.setFramebufferOnly(true);
        layer.setContentsScale(window.scale_factor());
        view.setWantsLayer(true);
        view.setLayer(Some(&layer));
    }
    layer
}

impl App {
    fn camera(&self) -> Camera {
        let (_, p, t) = SHOTS[self.shot];
        Camera { pos: Vec3::from(p), target: Vec3::from(t), fov_y_deg: 38.0 }
    }

    fn resize(&self) {
        if let (Some(w), Some(g)) = (&self.window, &self.gpu) {
            let s = w.inner_size();
            unsafe {
                g.layer.setContentsScale(w.scale_factor());
                g.layer.setDrawableSize(CGSize { width: s.width as f64, height: s.height as f64 });
            }
        }
    }

    fn frame(&mut self) -> bool {
        let now = Instant::now();
        let cpu_ms = (now - self.last).as_secs_f64() * 1000.0;
        self.last = now;
        if let Some(cb) = self.pending.take() {
            unsafe { cb.waitUntilCompleted() };
            if let Some(g) = &self.gpu { self.tufts = g.renderer.grass_counts(); }
            let gpu_ms = unsafe { (cb.GPUEndTime() - cb.GPUStartTime()) * 1000.0 };
            if gpu_ms > 0.0 { self.stats.gpu_ms_sum += gpu_ms; self.stats.gpu_n += 1; }
        }
        let cam = self.camera();
        let take_capture = self.capture.is_some() && self.start.elapsed().as_secs_f64() > 2.0;
        let Some(g) = &mut self.gpu else { return false };
        if take_capture {
            let path = self.capture.take().unwrap();
            let s = self.window.as_ref().unwrap().inner_size();
            let tex = g.renderer.capture_texture(s.width as usize, s.height as usize);
            unsafe {
                let cb = g.queue.commandBuffer().unwrap();
                g.renderer.encode(&cb, &tex, &cam, self.start.elapsed().as_secs_f32(), true);
                cb.commit();
                cb.waitUntilCompleted();
            }
            render::save_png(&tex, &path);
            println!("{{\"captured\":\"{}\",\"w\":{},\"h\":{}}}", path, s.width, s.height);
            return true;
        }
        let Some(drawable) = (unsafe { g.layer.nextDrawable() }) else { return false };
        unsafe {
            let cb = g.queue.commandBuffer().expect("command buffer");
            g.renderer.encode(&cb, &drawable.texture(), &cam, self.start.elapsed().as_secs_f32(), false);
            cb.presentDrawable(ProtocolObject::from_ref(&*drawable));
            cb.commit();
            self.pending = Some(cb);
        }
        let st = &mut self.stats;
        st.frames += 1; st.total_frames += 1; st.cpu_ms_sum += cpu_ms;
        let ws = *st.window_start.get_or_insert(now);
        let span = (now - ws).as_secs_f64();
        if span >= 0.5 {
            let fps = st.frames as f64 / span;
            let gpu = if st.gpu_n > 0 { st.gpu_ms_sum / st.gpu_n as f64 } else { 0.0 };
            if let Some(w) = &self.window {
                w.set_title(&format!("Temple of the Storm — native Metal | shot {} | {:.1} FPS | GPU {:.2} ms | tufts {:?}", SHOTS[self.shot].0, fps, gpu, self.tufts));
            }
            self.report.push((fps, gpu));
            *st = Stats { total_frames: st.total_frames, ..Default::default() };
        }
        false
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_some() { return; }
        let attrs = Window::default_attributes()
            .with_title("Temple of the Storm — native Metal")
            .with_inner_size(winit::dpi::LogicalSize::new(1280.0, 720.0));
        let window = el.create_window(attrs).expect("window");
        window.focus_window();
        let device = unsafe { MTLCreateSystemDefaultDevice() }.expect("no Metal device");
        let queue = unsafe { device.newCommandQueue() }.expect("queue");
        let layer = attach_layer(&window, &device);
        let assets = std::env::var("TEMPLE_ASSETS").unwrap_or_else(|_| format!("{}/blender_bake_demo/temple_storm/v12_native_metal", std::env::var("HOME").unwrap()));
        let t0 = Instant::now();
        let sc = scene::load(&format!("{assets}/storm_ruins_raw.glb")).expect("scene");
        let renderer = Renderer::new(device, &queue, &sc, &assets);
        self.load_ms = t0.elapsed().as_secs_f64() * 1000.0;
        println!("{}", renderer.stats);
        self.gpu = Some(Gpu { queue, layer, renderer });
        self.window = Some(window);
        self.resize();
        self.start = Instant::now();
        el.set_control_flow(ControlFlow::Poll);
        if let Some(w) = &self.window { w.request_redraw(); }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if let Some(limit) = self.exit_after { if self.start.elapsed().as_secs_f64() > limit + 2.0 { el.exit(); } }
        if let Some(w) = &self.window { w.request_redraw(); }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, ev: WindowEvent) {
        match ev {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::KeyboardInput { event: KeyEvent { logical_key, state: ElementState::Pressed, .. }, .. } => match logical_key {
                Key::Named(NamedKey::Escape) => el.exit(),
                Key::Character(c) => {
                    if let Some(d) = c.chars().next().and_then(|c| c.to_digit(10)) { if (1..=8).contains(&d) { self.shot = d as usize - 1; } }
                    if c.as_str() == "g" { if let Some(g) = &mut self.gpu { g.renderer.grass_on = !g.renderer.grass_on; } }
                }
                _ => {}
            },
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => self.resize(),
            WindowEvent::RedrawRequested => {
                if self.frame() { el.exit(); }
                if let Some(limit) = self.exit_after { if self.start.elapsed().as_secs_f64() > limit { el.exit(); } }
                if let Some(w) = &self.window { w.request_redraw(); }
            }
            _ => {}
        }
    }
}

fn main() {
    let exit_after = std::env::var("TEMPLE_EXIT_AFTER").ok().and_then(|v| v.parse().ok());
    let capture = std::env::var("TEMPLE_CAPTURE").ok();
    let shot = std::env::var("TEMPLE_SHOT").ok().and_then(|s| SHOTS.iter().position(|x| x.0 == s)).unwrap_or(2);
    let el = EventLoop::new().expect("event loop");
    let now = Instant::now();
    let mut app = App { window: None, gpu: None, start: now, last: now, stats: Stats::default(), pending: None, exit_after, capture, shot, report: Vec::new(), load_ms: 0.0, tufts: Vec::new() };
    el.run_app(&mut app).expect("run");
    let r: Vec<_> = app.report.iter().skip(2).collect();
    if !r.is_empty() {
        let fps = r.iter().map(|x| x.0).sum::<f64>() / r.len() as f64;
        let gpu = r.iter().map(|x| x.1).sum::<f64>() / r.len() as f64;
        println!("{{\"shot\":\"{}\",\"fps\":{:.1},\"gpu_ms\":{:.3},\"frames\":{},\"load_ms\":{:.0},\"tufts\":{:?}}}", SHOTS[app.shot].0, fps, gpu, app.stats.total_frames, app.load_ms, app.tufts);
    }
}
