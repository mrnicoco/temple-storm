//! The v11 menu, in the window: the ☰ button, the panel (actions, storm settings), the hint, the stats overlay.
//! Drawn on the CPU (tiny-skia for shapes, fontdue for text with the system fonts) into small premultiplied images,
//! redrawn only when they change, and laid over the final image by the GPU. Sizes are the v11 CSS sizes, in points.
use fontdue::{Font, FontSettings};
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Action { Menu, Skip, Replay, Release, Lightning, Reset, Temple, Day, Land, Density, Stats, Rain, Auto, Freq, Hq }

/// What the panel shows (owned by the app; the panel is redrawn when it changes).
#[derive(Clone, PartialEq)]
pub struct State {
    pub menu: bool, pub day: bool, pub land: bool, pub dense: bool, pub stats: bool,
    pub rain: f32, pub auto: bool, pub freq: bool, pub hq: bool, pub sub: String,
}

/// One image to draw: its pixels and where (window pixels).
pub struct Layer { pub pix: Pixmap, pub x: f32, pub y: f32, pub dirty: bool, pub alpha: f32 }

pub struct Ui {
    sans: Font, serif: Font, mono: Font,
    pub scale: f32,
    pub layers: Vec<Option<Layer>>,               // 0 button, 1 panel, 2 hint, 3 stats, 4 title, 5 skip
    title_key: (i32, i32),
    pub cine: bool,
    hits: Vec<(f32, f32, f32, f32, Action)>,      // window pixels
    pub slider: (f32, f32, f32),                  // x, width, y of the rain track (window pixels)
    last: Option<State>,
    win: (f32, f32),
}

fn rgba(hex: u32, a: f32) -> Color { Color::from_rgba8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8, (a * 255.0) as u8) }
const TEXT: u32 = 0xe9e5dc; const MUTED: u32 = 0x9b968d; const ACCENT: u32 = 0xffb46a;

fn load(path: &str, index: u32) -> Font {
    let data = std::fs::read(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    Font::from_bytes(data, FontSettings { collection_index: index, ..Default::default() }).expect("font")
}

fn rrect(p: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, fill: Color, line: Option<(Color, f32)>) {
    let mut pb = PathBuilder::new();
    let r = r.min(w / 2.0).min(h / 2.0);
    pb.move_to(x + r, y); pb.line_to(x + w - r, y); pb.quad_to(x + w, y, x + w, y + r);
    pb.line_to(x + w, y + h - r); pb.quad_to(x + w, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h); pb.quad_to(x, y + h, x, y + h - r);
    pb.line_to(x, y + r); pb.quad_to(x, y, x + r, y); pb.close();
    let path = pb.finish().unwrap();
    let mut paint = Paint::default(); paint.anti_alias = true; paint.set_color(fill);
    p.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
    if let Some((c, wdt)) = line {
        paint.set_color(c);
        p.stroke_path(&path, &paint, &Stroke { width: wdt, ..Default::default() }, Transform::identity(), None);
    }
}

impl Ui {
    pub fn new() -> Ui {
        Ui { sans: load("/System/Library/Fonts/SFNS.ttf", 0), serif: load("/System/Library/Fonts/Supplemental/Georgia.ttf", 0),
             mono: load("/System/Library/Fonts/Menlo.ttc", 0), scale: 2.0, layers: (0..6).map(|_| None).collect(), hits: Vec::new(),
             slider: (0.0, 0.0, 0.0), last: None, win: (0.0, 0.0), title_key: (-1, -1), cine: false }
    }

    fn measure(&self, font: &Font, s: &str, size: f32, track: f32) -> f32 {
        s.chars().map(|c| font.metrics(c, size).advance_width + track).sum::<f32>() - if s.is_empty() { 0.0 } else { track }
    }
    /// Text at a baseline, premultiplied over the pixmap; returns the advance.
    fn text(&self, p: &mut Pixmap, font: &Font, s: &str, x: f32, base: f32, size: f32, color: u32, alpha: f32, track: f32) -> f32 {
        let (w, h) = (p.width() as i32, p.height() as i32);
        let (cr, cg, cb) = (((color >> 16) & 255) as f32, ((color >> 8) & 255) as f32, (color & 255) as f32);
        let data = p.data_mut();
        let mut pen = x;
        for c in s.chars() {
            let (m, bmp) = font.rasterize(c, size);
            let gx = (pen + m.xmin as f32).round() as i32; let gy = (base - m.height as f32 - m.ymin as f32).round() as i32;
            for j in 0..m.height as i32 { for i in 0..m.width as i32 {
                let (px, py) = (gx + i, gy + j);
                if px < 0 || py < 0 || px >= w || py >= h { continue; }
                let a = bmp[(j * m.width as i32 + i) as usize] as f32 / 255.0 * alpha;
                if a <= 0.0 { continue; }
                let o = ((py * w + px) * 4) as usize;
                for (k, cv) in [cr, cg, cb].iter().enumerate() { data[o + k] = (cv * a + data[o + k] as f32 * (1.0 - a)).round() as u8; }
                data[o + 3] = (255.0 * a + data[o + 3] as f32 * (1.0 - a)).round() as u8;
            } }
            pen += m.advance_width + track;
        }
        pen - x
    }

    /// Rebuilds what changed. Window size in pixels; `scale` = backing scale factor.
    pub fn update(&mut self, st: &State, win: (f32, f32), scale: f32, stats: Option<&[String]>) {
        let resized = (win, scale) != (self.win, self.scale);
        self.win = win; self.scale = scale;
        let k = scale;
        if resized || self.layers[0].is_none() {
            // ☰ button: 38 x 38, top right, 16 from the edges
            let s = (38.0 * k).round() as u32;
            let mut p = Pixmap::new(s, s).unwrap();
            rrect(&mut p, 0.5 * k, 0.5 * k, 37.0 * k, 37.0 * k, 10.0 * k, rgba(0x090b0f, 0.72), Some((rgba(0xffffff, 0.09), k)));
            for i in 0..3 { rrect(&mut p, 12.0 * k, (13.0 + i as f32 * 5.5) * k, 14.0 * k, 1.6 * k, 0.8 * k, rgba(TEXT, 0.9), None); }
            self.layers[0] = Some(Layer { pix: p, x: win.0 - 54.0 * k, y: 16.0 * k, dirty: true, alpha: 0.85 });
            // hint, bottom centre
            let msg = "Drag to look · WASD / ZQSD to move · Shift to run · M menu";
            let tw = self.measure(&self.sans, msg, 12.0 * k, 0.0);
            let (hw, hh) = (tw + 28.0 * k, 28.0 * k);
            let mut p = Pixmap::new(hw.ceil() as u32, hh.ceil() as u32).unwrap();
            rrect(&mut p, 0.5, 0.5, hw - 1.0, hh - 1.0, hh / 2.0, rgba(0x090b0f, 0.62), Some((rgba(0xffffff, 0.09), k)));
            let sans = &self.sans as *const Font;
            self.text(&mut p, unsafe { &*sans }, msg, 14.0 * k, 18.5 * k, 12.0 * k, MUTED, 1.0, 0.0);
            self.layers[2] = Some(Layer { pix: p, x: ((win.0 - hw) / 2.0).round(), y: win.1 - hh - 16.0 * k, dirty: true, alpha: 1.0 });
        }
        if resized || self.last.as_ref() != Some(st) { self.panel(st); self.last = Some(st.clone()); }
        if let Some(lines) = stats { self.stats(lines); } else if !st.stats { self.layers[3] = None; }
        let vis = if self.cine { 0.0 } else { 1.0 };          // the cinematic hides the menu, its button and the hint (v10 body.cine)
        for (i, a) in [(0usize, 0.85f32), (1, 1.0), (2, 1.0)] { if let Some(l) = &mut self.layers[i] { l.alpha = a * vis; } }
        self.hits.retain(|_| true);
    }

    fn panel(&mut self, st: &State) {
        let k = self.scale; let (w, _) = self.win;
        self.hits.clear();
        let (x0, y0) = (w - (16.0 + 38.0) * k, 16.0 * k);
        self.hits.push((x0, y0, 38.0 * k, 38.0 * k, Action::Menu));
        if !st.menu { self.layers[1] = None; return; }
        let pw = 252.0 * k; let pad = 16.0 * k;
        let bh = 33.0 * k; let gap = 6.0 * k;
        // rows of buttons: (label, key, action, full width, primary)
        let day_label = if st.day { "Nightfall" } else { "Daybreak" };
        let land_label = if st.land { "Endless land (v10)" } else { "Endless land (v09)" };
        let dens_label = if st.dense { "Dense particles" } else { "v00 particles" };
        let rows: Vec<Vec<(&str, &str, Action, bool)>> = vec![
            vec![("Release boulders", "B", Action::Release, true)],
            vec![("Lightning", "L", Action::Lightning, false), ("Reset ruins", "R", Action::Reset, false)],
            vec![("Strike the temple", "T", Action::Temple, false)],
            vec![(day_label, "Y", Action::Day, false)],
            vec![(land_label, "C", Action::Land, false), (dens_label, "N", Action::Density, false)],
            vec![("Stats", "P", Action::Stats, false)],
            vec![("Replay flythrough", "", Action::Replay, false)],
        ];
        // content first on a tall transparent image, then cropped and laid on the panel background
        let mut p = Pixmap::new(pw.ceil() as u32, (760.0 * k).ceil() as u32).unwrap();
        let (px, py) = (w - 16.0 * k - pw, 62.0 * k);
        let fonts = (&self.sans as *const Font, &self.serif as *const Font, &self.mono as *const Font);
        let (sans, serif, mono) = unsafe { (&*fonts.0, &*fonts.1, &*fonts.2) };
        let mut y = pad;
        self.text(&mut p, serif, "Temple of the Storm", pad, y + 17.0 * k, 18.0 * k, TEXT, 1.0, 18.0 * k * 0.08); y += 22.0 * k;
        self.text(&mut p, sans, &st.sub, pad, y + 12.0 * k, 11.5 * k, MUTED, 1.0, 0.0); y += 17.0 * k;
        let label = |ui: &Ui, p: &mut Pixmap, s: &str, y: &mut f32| {     // .label: margin 15 / 8, 10.5 px caps, letter-spaced
            *y += 15.0 * k; ui.text(p, sans, s, pad, *y + 10.0 * k, 10.5 * k, MUTED, 1.0, 10.5 * k * 0.13); *y += 13.0 * k + 8.0 * k;
        };
        label(self, &mut p, "ACTION", &mut y);
        let cw = pw - 2.0 * pad;
        for row in &rows {
            let n = if row.len() == 1 && row[0].2 == Action::Stats { 2 } else { row.len() };
            let bw = (cw - gap * (n as f32 - 1.0)) / n as f32;
            for (i, (lab, key, act, primary)) in row.iter().enumerate() {
                let bx = pad + i as f32 * (bw + gap);
                let (fill, line, col) = if *primary { (rgba(ACCENT, 0.08), rgba(ACCENT, 0.5), ACCENT) } else { (rgba(0xffffff, 0.045), rgba(0xffffff, 0.09), TEXT) };
                rrect(&mut p, bx, y, bw, bh, 8.0 * k, fill, Some((line, k)));
                // label + key chip, centred
                let fs = 12.0 * k; let ks = 9.5 * k;   // SF is wider than the browser's default sans: 12 pt keeps 'Endless land (v10)' and its key inside
                let mut fs = fs; let mut lw = self.measure(sans, lab, fs, 0.0); let kw = self.measure(mono, key, ks, 0.0) + 8.0 * k;
                while lw + 4.0 * k + kw > bw - 14.0 * k && fs > 9.0 * k { fs -= 0.5 * k; lw = self.measure(sans, lab, fs, 0.0); }   // shrink to fit
                let tx = bx + (bw - (lw + 4.0 * k + kw)) / 2.0; let base = y + bh / 2.0 + 4.5 * k;
                self.text(&mut p, sans, lab, tx, base, fs, col, 1.0, 0.0);
                let kx = tx + lw + 4.0 * k;
                if !key.is_empty() { rrect(&mut p, kx, base - 10.5 * k, kw, 14.0 * k, 4.0 * k, rgba(0, 0.0), Some((rgba(0xffffff, 0.09), k)));
                self.text(&mut p, mono, key, kx + 4.0 * k, base - 1.0 * k, ks, MUTED, 1.0, 0.0); }
                self.hits.push((px + bx, py + y, bw, bh, *act));
            }
            y += bh + gap;
        }
        y -= gap;
        label(self, &mut p, "STORM", &mut y);
        self.text(&mut p, sans, "Rain", pad, y + 14.0 * k, 13.0 * k, TEXT, 1.0, 0.0);
        let pct = format!("{}%", (st.rain * 100.0).round());
        let pw2 = self.measure(sans, &pct, 13.0 * k, 0.0);
        self.text(&mut p, sans, &pct, pw - pad - pw2, y + 14.0 * k, 13.0 * k, TEXT, 1.0, 0.0);
        y += 22.0 * k;
        // slider: track, filled part, thumb
        let ty = y + 9.0 * k;
        rrect(&mut p, pad, ty - 2.0 * k, cw, 4.0 * k, 2.0 * k, rgba(0xffffff, 0.14), None);
        rrect(&mut p, pad, ty - 2.0 * k, cw * st.rain, 4.0 * k, 2.0 * k, rgba(ACCENT, 1.0), None);
        rrect(&mut p, pad + cw * st.rain - 7.0 * k, ty - 7.0 * k, 14.0 * k, 14.0 * k, 7.0 * k, rgba(ACCENT, 1.0), None);
        self.slider = (px + pad, cw, py + ty);
        self.hits.push((px + pad - 8.0 * k, py + y, cw + 16.0 * k, 20.0 * k, Action::Rain));
        y += 22.0 * k;
        for (lab, on, act) in [("Auto boulder waves", st.auto, Action::Auto), ("Frequent lightning", st.freq, Action::Freq), ("High quality", st.hq, Action::Hq)] {
            self.text(&mut p, sans, lab, pad, y + 15.0 * k, 13.0 * k, TEXT, 1.0, 0.0);
            let bx = pw - pad - 15.0 * k; let by = y + 4.0 * k;
            if on {
                rrect(&mut p, bx, by, 15.0 * k, 15.0 * k, 3.0 * k, rgba(ACCENT, 1.0), None);
                let mut pb = PathBuilder::new(); pb.move_to(bx + 3.5 * k, by + 7.8 * k); pb.line_to(bx + 6.3 * k, by + 10.6 * k); pb.line_to(bx + 11.5 * k, by + 4.6 * k);
                let mut paint = Paint::default(); paint.anti_alias = true; paint.set_color(rgba(0x1a1008, 1.0));
                p.stroke_path(&pb.finish().unwrap(), &paint, &Stroke { width: 1.8 * k, ..Default::default() }, Transform::identity(), None);
            } else {
                rrect(&mut p, bx, by, 15.0 * k, 15.0 * k, 3.0 * k, rgba(0xffffff, 0.06), Some((rgba(0xffffff, 0.35), k)));
            }
            self.hits.push((px + pad, py + y, cw, 24.0 * k, act));
            y += 29.0 * k;
        }
        let ph = y - 5.0 * k + pad;
        let mut bg = Pixmap::new(pw.ceil() as u32, ph.ceil() as u32).unwrap();
        rrect(&mut bg, 0.5 * k, 0.5 * k, pw - k, ph - k, 14.0 * k, rgba(0x090b0f, 0.74), Some((rgba(0xffffff, 0.09), k)));
        bg.draw_pixmap(0, 0, p.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
        self.layers[1] = Some(Layer { pix: bg, x: px, y: py, dirty: true, alpha: 1.0 });
    }

    fn stats(&mut self, lines: &[String]) {
        let k = self.scale;
        let mono = &self.mono as *const Font; let mono = unsafe { &*mono };
        let fs = 12.0 * k; let lh = 12.0 * 1.55 * k;
        let tw = lines.iter().map(|l| self.measure(mono, l, fs, 0.0)).fold(0.0, f32::max);
        let (w, h) = (tw + 24.0 * k, lines.len() as f32 * lh + 20.0 * k);
        let mut p = Pixmap::new(w.ceil() as u32, h.ceil() as u32).unwrap();
        rrect(&mut p, 0.5 * k, 0.5 * k, w - k, h - k, 10.0 * k, rgba(0x090b0f, 0.72), Some((rgba(0xffffff, 0.09), k)));
        for (i, l) in lines.iter().enumerate() { self.text(&mut p, mono, l, 12.0 * k, 10.0 * k + (i as f32 + 0.78) * lh, fs, TEXT, 1.0, 0.0); }
        self.layers[3] = Some(Layer { pix: p, x: 16.0 * k, y: 16.0 * k, dirty: true, alpha: 1.0 });
    }

    /// The intro's title (v10 #title: light serif capitals, letter-spacing opening from .32 to .5 em, fading in and out) and
    /// the 'Skip intro' pill above the bottom bar.
    pub fn cine_layers(&mut self, on: bool, title_alpha: f32, spacing_em: f32, bars: f32) {
        self.cine = on;
        let k = self.scale; let (w, h) = self.win;
        if !on { self.layers[4] = None; self.layers[5] = None; return; }
        let size = (w / k * 0.044).clamp(22.0, 58.0) * k;
        let key = ((spacing_em * 400.0) as i32, (title_alpha * 64.0) as i32);
        if self.layers[4].is_none() || key.0 != self.title_key.0 {
            self.title_key = key;
            let serif = &self.serif as *const Font; let sans = &self.sans as *const Font; let (serif, sans) = unsafe { (&*serif, &*sans) };
            let t = "TEMPLE OF THE STORM"; let sub = "BLENDER-BAKED RUINS · REAL-TIME PHYSICS";
            let tw = self.measure(serif, t, size, size * spacing_em); let sw = self.measure(sans, sub, 11.0 * k, 11.0 * k * 0.34);
            let lw = tw.max(sw) + 80.0 * k; let lh = size * 1.1 + 16.0 * k + 11.0 * k * 1.5 + 60.0 * k;
            let mut p = Pixmap::new(lw.ceil() as u32, lh.ceil() as u32).unwrap();
            // a soft dark halo behind the letters (v10 text-shadow 0 2px 30px)
            for i in 0..6 { let g = i as f32 * 4.0 * k; rrect(&mut p, (lw - tw) / 2.0 - g, 30.0 * k - g * 0.6, tw + 2.0 * g, size * 1.1 + 2.0 * g * 0.6, size * 0.5, rgba(0, 0.035), None); }
            self.text(&mut p, serif, t, (lw - tw) / 2.0, 30.0 * k + size * 0.88, size, TEXT, 1.0, size * spacing_em);
            self.text(&mut p, sans, sub, (lw - sw) / 2.0, 30.0 * k + size * 1.1 + 16.0 * k + 11.0 * k, 11.0 * k, MUTED, 1.0, 11.0 * k * 0.34);
            self.layers[4] = Some(Layer { pix: p, x: ((w - lw) / 2.0).round(), y: ((h - lh) / 2.0).round(), dirty: true, alpha: title_alpha });
        }
        if let Some(l) = &mut self.layers[4] { l.alpha = title_alpha; }
        if self.layers[5].is_none() {
            let sans = &self.sans as *const Font; let sans = unsafe { &*sans };
            let t = "SKIP INTRO ›"; let tw = self.measure(sans, t, 12.0 * k, 12.0 * k * 0.12);
            let (bw, bh) = (tw + 28.0 * k, 28.0 * k);
            let mut p = Pixmap::new(bw.ceil() as u32, bh.ceil() as u32).unwrap();
            rrect(&mut p, 0.5 * k, 0.5 * k, bw - k, bh - k, bh / 2.0, rgba(0, 0.0), Some((rgba(0xffffff, 0.09), k)));
            self.text(&mut p, sans, t, 14.0 * k, 18.5 * k, 12.0 * k, MUTED, 1.0, 12.0 * k * 0.12);
            self.layers[5] = Some(Layer { pix: p, x: w - bw - 22.0 * k, y: 0.0, dirty: true, alpha: 1.0 });
        }
        if let Some(l) = &mut self.layers[5] {
            let bh = l.pix.height() as f32;
            l.y = h - h * bars - 16.0 * k - bh;
            self.hits.retain(|x| x.4 != Action::Skip);
            self.hits.push((l.x, l.y, l.pix.width() as f32, bh, Action::Skip));
        }
    }

    /// The control under a click (window pixels), if any.
    pub fn hit(&self, x: f32, y: f32) -> Option<Action> {
        if self.cine { return self.hits.iter().find(|h| h.4 == Action::Skip && x >= h.0 && x <= h.0 + h.2 && y >= h.1 && y <= h.1 + h.3).map(|h| h.4); }
        self.hits.iter().rev().find(|h| x >= h.0 && x <= h.0 + h.2 && y >= h.1 && y <= h.1 + h.3).map(|h| h.4)
    }
    pub fn slider_value(&self, x: f32) -> f32 { ((x - self.slider.0) / self.slider.1).clamp(0.0, 1.0) }
}

#[allow(dead_code)]
fn unused(_: Rect) {}
