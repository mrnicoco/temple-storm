//! Temple of the Storm — native Metal viewer (Phase 12).
//! 12.1: window, CAMetalLayer, frame timing.  12.2: the Blender scene with its baked lighting, measurement shots.
//! Keys: WASD/ZQSD + arrows + Shift to move, drag to look, M menu, P stats, F fullscreen, 1-8 viewpoints, B boulders, R reset, L lightning,
//! T strike the temple, Y day/night, C endless land, N particle density, G grass, Esc quits.  Env: TEMPLE_ASSETS (folder), TEMPLE_SHOT (name), TEMPLE_CAPTURE (png path),
//! TEMPLE_EXIT_AFTER (seconds, prints a JSON summary).
#![allow(unused_unsafe)]

mod intro;
mod lightning;
mod particles;
mod physics;
mod render;
mod scene;
mod ui;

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
use winit::keyboard::{Key, KeyCode, NamedKey, PhysicalKey};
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

struct Gpu { queue: Retained<ProtocolObject<dyn MTLCommandQueue>>, layer: Retained<CAMetalLayer>, renderer: Renderer, physics: physics::Physics, scene: scene::Scene, lightning: lightning::Lightning }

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
    phys_ms: f64,
    phys_peak: f64,
    capture_at: f64,
    lightning_on: bool,
    free: Option<FreeCam>,
    ui: ui::Ui,
    menu: bool,
    stats_on: bool,
    cursor: (f32, f32),
    slider_drag: bool,
    stats_lines: Vec<String>,
    worst_ms: f64,
    last_fps: f64,
    // cinematic flythrough (v10)
    intro_t: Option<f32>,
    intro_ev: usize,
    title_on: bool,
    title_a: f32,
    title_sp: f32,
    bars: f32,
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
        // Benchmarks: without vsync the GPU runs at full clock (with vsync it slows down when it has slack, inflating GPU ms).
        if std::env::var("TEMPLE_NOVSYNC").is_ok() { layer.setDisplaySyncEnabled(false); }
        layer.setContentsScale(window.scale_factor());
        view.setWantsLayer(true);
        view.setLayer(Some(&layer));
    }
    layer
}

impl App {
    fn start_intro(&mut self) {
        self.intro_t = Some(0.0); self.intro_ev = 0; self.title_on = false; self.menu = false;
        if let Some(f) = &mut self.free { f.keys.clear(); f.drag = false; }
    }
    /// v10 endIntro: back to free roaming at the last shot, a boulder wave in 6-10 s.
    fn end_intro(&mut self) {
        self.intro_t = None; self.title_on = false;
        let (_, p, l) = intro::SHOTS[intro::SHOTS.len() - 1];
        self.free = Some(FreeCam::from_shot(p, l));
        if let Some(g) = &mut self.gpu { g.physics.next_wave = 6.0 + g.physics.time.fract() * 4.0; }
    }
    /// The flight's clock (real time) and its scripted events.
    fn update_intro(&mut self, dt: f32) {
        // bars and title ease like the v10 CSS transitions (1.6 s, 2.2 s, 7 s)
        let ease = |cur: f32, target: f32, secs: f32| cur + (target - cur) * (1.0 - (-dt * 4.0 / secs).exp());
        self.bars = ease(self.bars, if self.intro_t.is_some() { 0.11 } else { 0.0 }, 1.6);
        self.title_a = ease(self.title_a, if self.title_on { 1.0 } else { 0.0 }, 2.2);
        self.title_sp = ease(self.title_sp, if self.title_on { 0.5 } else { 0.32 }, 7.0);
        let Some(t) = self.intro_t else { return };
        let t = t + dt.min(0.1);
        self.intro_t = Some(t);
        while self.intro_ev < intro::EVENTS.len() && t >= intro::EVENTS[self.intro_ev].0 {
            let ev = intro::EVENTS[self.intro_ev].1; self.intro_ev += 1;
            let (cam, _) = intro::pose(t);
            let Some(g) = &mut self.gpu else { continue };
            let ph = &g.physics;
            match ev {
                intro::Event::Strike => g.lightning.trigger(None, cam, &|x, z| ph.height_at(x, z)),
                intro::Event::StrikeTemple => g.lightning.strike_temple(cam, &|x, z| ph.height_at(x, z)),
                intro::Event::TitleOn => self.title_on = true,
                intro::Event::TitleOff => self.title_on = false,
                intro::Event::Wave => g.physics.release_in(3, -56.0, -48.0),
                intro::Event::GrazeRock => { let (x, z) = (-10.2, 17.0); let y = g.physics.height_at(x, z) + 1.05; g.physics.spawn(Vec3::new(x, y, z), 1.0, Vec3::new(-0.15, 0.0, -10.0)); }
                intro::Event::ShatterRock => { let y = g.physics.height_at(-8.0, 12.5) + 6.0; g.physics.spawn(Vec3::new(-8.0, y, 12.5), 0.9, Vec3::new(0.5, -4.0, -1.0)); }
            }
        }
        if let Some(g) = &mut self.gpu { g.physics.next_wave = g.physics.next_wave.max(1.0); }   // no automatic waves during the flight
        if t >= intro::END { self.end_intro(); }
    }

    fn act(&mut self, a: ui::Action) {
        if a == ui::Action::Skip { self.end_intro(); return; }
        if a == ui::Action::Replay { if let Some(g) = &mut self.gpu { g.physics.build(&g.scene); for l in &g.physics.loose { g.renderer.set_piece_model(l.mesh, g.physics.loose_model(l)); } g.renderer.clear_scorches(); } self.start_intro(); return; }
        let shot = self.shot;
        let Some(g) = &mut self.gpu else { return };
        let cam = self.free.as_ref().map(|f| f.pos).unwrap_or(Vec3::from(SHOTS[shot].1));
        match a {
            ui::Action::Menu => self.menu = !self.menu,
            ui::Action::Skip | ui::Action::Replay => {}
            ui::Action::Release => { let n = 2 + (g.physics.time.fract() * 2.0) as usize; g.physics.release(n.min(3)); }
            ui::Action::Lightning => { let ph = &g.physics; g.lightning.trigger(None, cam, &|x, z| ph.height_at(x, z)); }
            ui::Action::Temple => { let ph = &g.physics; g.lightning.strike_temple(cam, &|x, z| ph.height_at(x, z)); }
            ui::Action::Reset => { g.physics.build(&g.scene); for l in &g.physics.loose { g.renderer.set_piece_model(l.mesh, g.physics.loose_model(l)); } g.renderer.clear_scorches(); }
            ui::Action::Day => g.renderer.day_target = if g.renderer.day_target < 0.5 { 1.0 } else { 0.0 },
            ui::Action::Land => g.renderer.land_on = !g.renderer.land_on,
            ui::Action::Density => g.renderer.dense = !g.renderer.dense,
            ui::Action::Stats => self.stats_on = !self.stats_on,
            ui::Action::Auto => g.physics.auto_waves = !g.physics.auto_waves,
            ui::Action::Freq => { g.lightning.frequent = !g.lightning.frequent; }
            ui::Action::Hq => g.renderer.hq = !g.renderer.hq,
            ui::Action::Rain => { g.renderer.rain_base = self.ui.slider_value(self.cursor.0); }
        }
    }

    fn camera(&self) -> Camera {
        if let Some(t) = self.intro_t { let (p, l) = intro::pose(t); return Camera { pos: p, target: l, fov_y_deg: 38.0 }; }
        if let Some(f) = &self.free { return Camera { pos: f.pos, target: f.pos + f.dir(), fov_y_deg: 38.0 }; }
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
        self.update_intro((cpu_ms / 1000.0).min(0.1) as f32);
        if let (Some(f), Some(g), None) = (&mut self.free, &self.gpu, self.intro_t) { let ph = &g.physics; f.update((cpu_ms / 1000.0).min(0.1) as f32, |x, z| ph.height_at(x, z)); }
        let cam = self.camera();
        if let Some(g) = &mut self.gpu {
            let pt = Instant::now();
            g.physics.update((cpu_ms / 1000.0) as f32);
            let pms = pt.elapsed().as_secs_f64() * 1000.0;
            self.phys_ms = self.phys_ms * 0.95 + pms * 0.05;
            if self.start.elapsed().as_secs_f64() > 1.0 { self.phys_peak = self.phys_peak.max(pms); }
            let mut rocks: Vec<_> = g.physics.boulders.iter().map(|b| (b.template, g.physics.boulder_model(b), b.r, scene::Kind::Rock, true)).collect();
            rocks.extend(g.physics.frac.iter().map(|f| (f.mesh, g.physics.frac_model(f), f.r, scene::Kind::Frag, !f.frozen && !g.physics.world.bodies[f.body].is_sleeping())));
            g.renderer.set_rocks(&rocks);
            g.renderer.set_damage(&g.physics.damage);
            let mut fx = std::mem::take(&mut g.physics.effects);
            let dtl = (cpu_ms / 1000.0).min(0.1) as f32;
            let night = g.renderer.day_t < 0.05;                      // calm by day: no lightning, no waves (Phase 11)
            if !night { g.physics.next_wave = g.physics.next_wave.max(3.0); g.lightning.flash = 0.0; }
            if self.lightning_on && night {
                let ph = &g.physics;
                g.lightning.update(dtl, cam.pos, &|x, z| ph.height_at(x, z));
                for &p in &g.lightning.impacts { fx.push((p, 1.2, 3, 0.0)); }
                g.renderer.apply_lightning(&g.lightning, dtl);
            }
            if !(self.lightning_on && night) { g.renderer.apply_lightning(&g.lightning, dtl); }
            g.renderer.apply_day(dtl);
            let ph = &g.physics;
            g.renderer.update_particles((cpu_ms / 1000.0).min(0.1) as f32, &fx, |x, z| ph.height_at(x, z));
            if g.physics.trample_dirty { g.renderer.set_trample(&g.physics.trample); g.physics.trample_dirty = false; }
        }
        if let (Some(g), Some(w)) = (&mut self.gpu, &self.window) {
            let sz = w.inner_size();
            let st = ui::State { menu: self.menu, day: g.renderer.day_target > 0.5, land: g.renderer.land_on, dense: g.renderer.dense, stats: self.stats_on,
                rain: g.renderer.rain_base, auto: g.physics.auto_waves, freq: g.lightning.frequent, hq: g.renderer.hq,
                sub: format!("{} pieces · {:.0} FPS", g.physics.frac.len() + g.physics.boulders.len(), self.last_fps) };
            let stats = if self.stats_on { Some(self.stats_lines.clone()) } else { None };
            let refresh_stats = self.stats_on && self.stats.frames == 1;
            self.ui.update(&st, (sz.width as f32, sz.height as f32), w.scale_factor() as f32, if refresh_stats || self.ui.layers[3].is_none() { stats.as_deref() } else { None });
            if !self.stats_on { self.ui.layers[3] = None; }
            self.ui.cine_layers(self.intro_t.is_some(), self.title_a, self.title_sp, self.bars);
            g.renderer.bars = self.bars;
            g.renderer.set_ui(&mut self.ui.layers);
        }
        let take_capture = self.capture.is_some() && self.start.elapsed().as_secs_f64() > self.capture_at;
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
        self.worst_ms = self.worst_ms.max(cpu_ms);
        let ws = *st.window_start.get_or_insert(now);
        let span = (now - ws).as_secs_f64();
        if span >= 0.5 {
            let fps = st.frames as f64 / span;
            let gpu = if st.gpu_n > 0 { st.gpu_ms_sum / st.gpu_n as f64 } else { 0.0 };
            if let Some(w) = &self.window {
                w.set_title(&format!("Temple of the Storm — native Metal | shot {} | {:.1} FPS | GPU {:.2} ms | physics {:.2} ms | tufts {:?}", SHOTS[self.shot].0, fps, gpu, self.phys_ms, self.tufts));
            }
            self.report.push((fps, gpu));
            self.last_fps = fps;
            if let Some(g) = &self.gpu {
                let tufts: u32 = self.tufts.iter().sum();
                self.stats_lines = vec![
                    format!("FPS          {:.0}", fps),
                    format!("worst frame  {:.1} ms", self.worst_ms),
                    format!("CPU / frame  {:.2} ms", st.cpu_ms_sum / st.frames as f64),
                    format!("GPU / frame  {:.2} ms", gpu),
                    format!("physics      {:.2} ms", self.phys_ms),
                    format!("pieces       {}", g.physics.frac.len() + g.physics.boulders.len()),
                    format!("grass tufts  {}", tufts),
                    format!("density      {}", if g.renderer.dense { "dense (v01)" } else { "v00" }),
                ];
            }
            self.worst_ms = 0.0;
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
        let assets = assets_dir();
        let t0 = Instant::now();
        let mut sc = scene::load(&format!("{assets}/storm_ruins_raw.glb")).expect("scene");
        scene::load_into(&mut sc, &format!("{assets}/boulders_frac_raw.glb"), Some(scene::Kind::Frag)).expect("fractured boulders");
        let tp = Instant::now();
        let physics = physics::Physics::new(&sc);
        let phys_build = tp.elapsed().as_secs_f64() * 1000.0;
        scene::add_land(&mut sc, |x, z| physics.height_at(x, z));
        let mut renderer = Renderer::new(device, &queue, &sc, &assets);
        for l in &physics.loose { renderer.set_piece_model(l.mesh, physics.loose_model(l)); }
        println!("{{\"physics_build_ms\":{:.0},\"loose\":{},\"lowered\":{}}}", phys_build, physics.loose.len(), physics.lowered);
        self.load_ms = t0.elapsed().as_secs_f64() * 1000.0;
        println!("{}", renderer.stats);
        if let Ok(v) = std::env::var("TEMPLE_DAY") { let t: f32 = v.parse().unwrap_or(1.0); renderer.day_t = t; renderer.day_target = t; }
        if std::env::var("TEMPLE_DAYBREAK").is_ok() { renderer.day_target = 1.0; }
        let lightning = lightning::Lightning::new(&sc);
        self.gpu = Some(Gpu { queue, layer, renderer, physics, scene: sc, lightning });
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
            WindowEvent::KeyboardInput { event: KeyEvent { physical_key: PhysicalKey::Code(code), state, .. }, .. } if self.free.is_some() && state == ElementState::Released => {
                if let Some(f) = &mut self.free { f.keys.remove(&code); }
            }
            WindowEvent::MouseInput { state, button: winit::event::MouseButton::Left, .. } => {
                let pressed = state == ElementState::Pressed;
                if pressed { if let Some(a) = self.ui.hit(self.cursor.0, self.cursor.1) {   // a click on the menu is not a camera drag
                    if a == ui::Action::Rain { self.slider_drag = true; }
                    self.act(a); return;
                } }
                if !pressed { self.slider_drag = false; }
                if let (Some(f), None) = (&mut self.free, self.intro_t) { f.drag = pressed; f.last = None; }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = (position.x as f32, position.y as f32);
                if self.slider_drag { self.act(ui::Action::Rain); }
                if let Some(f) = &mut self.free { if f.drag {
                    if let Some((x, y)) = f.last { f.yaw += ((position.x - x) * 0.0035) as f32; f.pitch = (f.pitch - ((position.y - y) * 0.0035) as f32).clamp(-1.4, 1.4); }
                    f.last = Some((position.x, position.y));
                } }
            }
            WindowEvent::KeyboardInput { event: KeyEvent { logical_key, physical_key, state: ElementState::Pressed, .. }, .. } => {
                if let (Some(f), PhysicalKey::Code(code)) = (&mut self.free, physical_key) { f.keys.insert(code); }
                match logical_key {
                Key::Named(NamedKey::Escape) => if self.intro_t.is_some() { self.end_intro(); } else { el.exit(); },
                Key::Character(_) if self.intro_t.is_some() => {}
                Key::Character(c) => {
                    if let Some(d) = c.chars().next().and_then(|c| c.to_digit(10)) { if (1..=8).contains(&d) {
                        self.shot = d as usize - 1;
                        if self.free.is_some() { let (_, p, t) = SHOTS[self.shot]; self.free = Some(FreeCam::from_shot(p, t)); }
                    } }
                    if c.as_str() == "m" { self.menu = !self.menu; }
                    if c.as_str() == "p" { self.stats_on = !self.stats_on; }
                    if c.as_str() == "f" { if let Some(w) = &self.window { w.set_fullscreen(if w.fullscreen().is_some() { None } else { Some(winit::window::Fullscreen::Borderless(None)) }); } }
                    if let Some(g) = &mut self.gpu {
                        match c.as_str() {
                            "g" => g.renderer.grass_on = !g.renderer.grass_on,
                            "n" => g.renderer.dense = !g.renderer.dense,
                            "c" => g.renderer.land_on = !g.renderer.land_on,
                            "y" => g.renderer.day_target = if g.renderer.day_target < 0.5 { 1.0 } else { 0.0 },
                            "l" => { let ph = &g.physics; let cam = Vec3::from(SHOTS[self.shot].1); g.lightning.trigger(None, cam, &|x, z| ph.height_at(x, z)); }
                            "t" => { let ph = &g.physics; let cam = Vec3::from(SHOTS[self.shot].1); g.lightning.strike_temple(cam, &|x, z| ph.height_at(x, z)); }
                            "b" => g.physics.release(3),
                            "r" => { g.physics.build(&g.scene); for l in &g.physics.loose { g.renderer.set_piece_model(l.mesh, g.physics.loose_model(l)); } }
                            _ => {}
                        }
                    }
                }
                _ => {}
            } }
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

/// Where the scene files are: TEMPLE_ASSETS, else the app bundle's Resources/assets (packaged), else the version folder.
fn assets_dir() -> String {
    if let Ok(a) = std::env::var("TEMPLE_ASSETS") { return a; }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(contents) = exe.parent().and_then(|p| p.parent()) {
            let r = contents.join("Resources/assets");
            if r.join("storm_ruins_raw.glb").exists() { return r.to_string_lossy().into_owned(); }
        }
    }
    format!("{}/blender_bake_demo/temple_storm/v12_native_metal", std::env::var("HOME").unwrap_or_default())
}

/// Free camera (v11 Phase 10 roaming): WASD / ZQSD (physical keys), arrows up/down to rise and sink, Shift to run,
/// drag to look; kept within ±58 m and above the ground.
struct FreeCam { pos: Vec3, yaw: f32, pitch: f32, keys: std::collections::HashSet<KeyCode>, drag: bool, last: Option<(f64, f64)> }
impl FreeCam {
    fn from_shot(p: [f32; 3], t: [f32; 3]) -> FreeCam {
        let d = (Vec3::from(t) - Vec3::from(p)).normalize();
        FreeCam { pos: Vec3::from(p), yaw: d.x.atan2(-d.z), pitch: d.y.asin(), keys: Default::default(), drag: false, last: None }
    }
    fn dir(&self) -> Vec3 { Vec3::new(self.yaw.sin() * self.pitch.cos(), self.pitch.sin(), -self.yaw.cos() * self.pitch.cos()) }
    fn update(&mut self, dt: f32, ground: impl Fn(f32, f32) -> f32) {
        let k = |c| self.keys.contains(&c);
        let fwd = Vec3::new(self.yaw.sin(), 0.0, -self.yaw.cos()); let right = Vec3::new(self.yaw.cos(), 0.0, self.yaw.sin());
        let mut m = Vec3::ZERO;
        if k(KeyCode::KeyW) { m += fwd; } if k(KeyCode::KeyS) { m -= fwd; }
        if k(KeyCode::KeyD) { m += right; } if k(KeyCode::KeyA) { m -= right; }
        if k(KeyCode::ArrowUp) { m += Vec3::Y; } if k(KeyCode::ArrowDown) { m -= Vec3::Y; }
        let speed = if k(KeyCode::ShiftLeft) || k(KeyCode::ShiftRight) { 12.0 } else { 4.0 };
        if m != Vec3::ZERO { self.pos += m.normalize() * speed * dt; }
        self.pos.x = self.pos.x.clamp(-58.0, 58.0); self.pos.z = self.pos.z.clamp(-58.0, 58.0);
        self.pos.y = self.pos.y.clamp(ground(self.pos.x, self.pos.z) + 0.6, 60.0);
    }
}

fn main() {
    let exit_after = std::env::var("TEMPLE_EXIT_AFTER").ok().and_then(|v| v.parse().ok());
    let capture = std::env::var("TEMPLE_CAPTURE").ok();
    let shot = std::env::var("TEMPLE_SHOT").ok().and_then(|s| SHOTS.iter().position(|x| x.0 == s)).unwrap_or(2);
    let el = EventLoop::new().expect("event loop");
    let now = Instant::now();
    let mut app = App { window: None, gpu: None, start: now, last: now, stats: Stats::default(), pending: None, exit_after, capture, shot, report: Vec::new(), load_ms: 0.0, tufts: Vec::new(), phys_ms: 0.0, phys_peak: 0.0, lightning_on: std::env::var("TEMPLE_NOLIGHTNING").is_err(), free: None, ui: ui::Ui::new(), menu: false, stats_on: false, cursor: (0.0, 0.0), slider_drag: false, stats_lines: Vec::new(), worst_ms: 0.0, last_fps: 0.0, intro_t: None, intro_ev: 0, title_on: false, title_a: 0.0, title_sp: 0.32, bars: 0.0, capture_at: std::env::var("TEMPLE_CAPTURE_AT").ok().and_then(|v| v.parse().ok()).unwrap_or(2.0) };
    app.menu = std::env::var("TEMPLE_MENU").is_ok(); app.stats_on = std::env::var("TEMPLE_STATS").is_ok();
    if std::env::var("TEMPLE_SHOT").is_err() {
        let (_, p, t) = SHOTS[2]; app.free = Some(FreeCam::from_shot(p, t));
        if std::env::var("TEMPLE_NOINTRO").is_err() { app.start_intro(); }   // v10: the flight opens the app; Esc or 'Skip intro'
    }
    el.run_app(&mut app).expect("run");
    let r: Vec<_> = app.report.iter().skip(2).collect();
    if !r.is_empty() {
        let fps = r.iter().map(|x| x.0).sum::<f64>() / r.len() as f64;
        let gpu = r.iter().map(|x| x.1).sum::<f64>() / r.len() as f64;
        println!("{{\"shot\":\"{}\",\"fps\":{:.1},\"gpu_ms\":{:.3},\"frames\":{},\"load_ms\":{:.0},\"tufts\":{:?},\"phys_ms\":{:.2},\"phys_peak_ms\":{:.2},\"pieces\":{},\"ruptures\":{},\"scars\":{}}}", SHOTS[app.shot].0, fps, gpu, app.stats.total_frames, app.load_ms, app.tufts, app.phys_ms, app.phys_peak, app.gpu.as_ref().map(|g| g.physics.frac.len()).unwrap_or(0), app.gpu.as_ref().map(|g| g.physics.ruptures).unwrap_or(0), app.gpu.as_ref().map(|g| g.physics.damage.len()).unwrap_or(0));
    }
}
