//! Temple of the Storm — native Metal viewer (Phase 12).
//! Step 12.1: a window backed by a CAMetalLayer, cleared every frame, with
//! CPU frame time and GPU time from the command buffer.
#![allow(unused_unsafe)]

use std::time::Instant;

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

struct Gpu {
    device: Retained<ProtocolObject<dyn MTLDevice>>,
    queue: Retained<ProtocolObject<dyn MTLCommandQueue>>,
    layer: Retained<CAMetalLayer>,
}

#[derive(Default)]
struct Stats {
    frames: u32,
    cpu_ms_sum: f64,
    gpu_ms_sum: f64,
    gpu_n: u32,
    window_start: Option<Instant>,
    total_frames: u64,
}

struct App {
    window: Option<Window>,
    gpu: Option<Gpu>,
    start: Instant,
    last: Instant,
    stats: Stats,
    pending: Option<Retained<ProtocolObject<dyn MTLCommandBuffer>>>,
    exit_after: Option<f64>,
    report: Vec<(f64, f64)>,
}

fn attach_layer(window: &Window, device: &ProtocolObject<dyn MTLDevice>) -> Retained<CAMetalLayer> {
    let handle = window.window_handle().expect("window handle");
    let RawWindowHandle::AppKit(h) = handle.as_raw() else { panic!("not an AppKit window") };
    // SAFETY: winit gives a live NSView pointer, and we are on the main thread.
    let view: &NSView = unsafe { h.ns_view.cast::<NSView>().as_ref() };
    let layer = unsafe { CAMetalLayer::new() };
    unsafe {
        layer.setDevice(Some(device));
        layer.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
        layer.setFramebufferOnly(true);
        layer.setContentsScale(window.scale_factor());
        view.setWantsLayer(true);
        view.setLayer(Some(&layer));
    }
    layer
}

impl App {
    fn resize(&self) {
        if let (Some(w), Some(g)) = (&self.window, &self.gpu) {
            let s = w.inner_size();
            unsafe {
                g.layer.setContentsScale(w.scale_factor());
                g.layer.setDrawableSize(CGSize { width: s.width as f64, height: s.height as f64 });
            }
        }
    }

    fn frame(&mut self) {
        let now = Instant::now();
        let cpu_ms = (now - self.last).as_secs_f64() * 1000.0;
        self.last = now;

        // GPU time of the previous frame, once it has completed.
        if let Some(cb) = self.pending.take() {
            unsafe { cb.waitUntilCompleted() };
            let gpu_ms = unsafe { (cb.GPUEndTime() - cb.GPUStartTime()) * 1000.0 };
            if gpu_ms > 0.0 {
                self.stats.gpu_ms_sum += gpu_ms;
                self.stats.gpu_n += 1;
            }
        }

        let Some(g) = &self.gpu else { return };
        let Some(drawable) = (unsafe { g.layer.nextDrawable() }) else { return };
        let t = (now - self.start).as_secs_f64();
        // A slow storm-night pulse, to show the loop is alive.
        let k = 0.5 + 0.5 * (t * 0.8).sin();
        unsafe {
            let desc = MTLRenderPassDescriptor::new();
            let ca = desc.colorAttachments().objectAtIndexedSubscript(0);
            ca.setTexture(Some(&drawable.texture()));
            ca.setLoadAction(MTLLoadAction::Clear);
            ca.setStoreAction(MTLStoreAction::Store);
            ca.setClearColor(MTLClearColor { red: 0.03 + 0.05 * k, green: 0.04 + 0.06 * k, blue: 0.07 + 0.10 * k, alpha: 1.0 });
            let cb = g.queue.commandBuffer().expect("command buffer");
            let enc = cb.renderCommandEncoderWithDescriptor(&desc).expect("encoder");
            enc.endEncoding();
            cb.presentDrawable(ProtocolObject::from_ref(&*drawable));
            cb.commit();
            self.pending = Some(cb);
        }

        // Stats, every half second, in the window title.
        let st = &mut self.stats;
        st.frames += 1;
        st.total_frames += 1;
        st.cpu_ms_sum += cpu_ms;
        let ws = *st.window_start.get_or_insert(now);
        let span = (now - ws).as_secs_f64();
        if span >= 0.5 {
            let fps = st.frames as f64 / span;
            let gpu = if st.gpu_n > 0 { st.gpu_ms_sum / st.gpu_n as f64 } else { 0.0 };
            if let Some(w) = &self.window {
                w.set_title(&format!("Temple of the Storm — native Metal | {:.1} FPS | frame {:.2} ms | GPU {:.3} ms", fps, st.cpu_ms_sum / st.frames as f64, gpu));
            }
            self.report.push((fps, gpu));
            *st = Stats { total_frames: st.total_frames, ..Default::default() };
        }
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
        eprintln!("window created");
        let device = unsafe { MTLCreateSystemDefaultDevice() }.expect("no Metal device");
        let queue = unsafe { device.newCommandQueue() }.expect("queue");
        let layer = attach_layer(&window, &device);
        unsafe {
            let name = device.name();
            println!("{{\"device\":\"{}\",\"apple7\":{},\"apple8\":{},\"apple9\":{},\"metal3\":{},\"raytracing\":{},\"argbuf_tier\":{},\"max_threads_per_tg\":{}}}",
                name,
                device.supportsFamily(MTLGPUFamily::Apple7),
                device.supportsFamily(MTLGPUFamily::Apple8),
                device.supportsFamily(MTLGPUFamily::Apple9),
                device.supportsFamily(MTLGPUFamily::Metal3),
                device.supportsRaytracing(),
                device.argumentBuffersSupport().0,
                device.maxThreadsPerThreadgroup().width);
        }
        self.gpu = Some(Gpu { device, queue, layer });
        self.window = Some(window);
        self.resize();
        el.set_control_flow(ControlFlow::Poll);
        if let Some(w) = &self.window { w.request_redraw(); }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if let Some(limit) = self.exit_after {
            if self.start.elapsed().as_secs_f64() > limit + 2.0 { el.exit(); }
        }
        if let Some(w) = &self.window { w.request_redraw(); }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, ev: WindowEvent) {
        match ev {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::KeyboardInput { event: KeyEvent { logical_key: Key::Named(NamedKey::Escape), state: ElementState::Pressed, .. }, .. } => el.exit(),
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => self.resize(),
            WindowEvent::RedrawRequested => {
                self.frame();
                if let Some(limit) = self.exit_after {
                    if self.start.elapsed().as_secs_f64() > limit { el.exit(); }
                }
                if let Some(w) = &self.window { w.request_redraw(); }
            }
            _ => {}
        }
    }
}

fn main() {
    let exit_after = std::env::var("TEMPLE_EXIT_AFTER").ok().and_then(|v| v.parse().ok());
    let el = EventLoop::new().expect("event loop");
    let now = Instant::now();
    let mut app = App { window: None, gpu: None, start: now, last: now, stats: Stats::default(), pending: None, exit_after, report: Vec::new() };
    el.run_app(&mut app).expect("run");
    // Summary for scripted checks (skip the first second of warm-up).
    let r: Vec<_> = app.report.iter().skip(2).collect();
    if !r.is_empty() {
        let fps = r.iter().map(|x| x.0).sum::<f64>() / r.len() as f64;
        let gpu = r.iter().map(|x| x.1).sum::<f64>() / r.len() as f64;
        println!("{{\"fps\":{:.1},\"gpu_ms\":{:.3},\"frames\":{}}}", fps, gpu, app.stats.total_frames);
    }
}
