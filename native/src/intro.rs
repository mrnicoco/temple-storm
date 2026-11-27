//! The cinematic flythrough (v10 Phase 10): one continuous 44 s flight through every feature, on a centripetal
//! Catmull-Rom path (three.js CatmullRomCurve3 'centripetal', per-segment parameter), with scripted events.
use glam::Vec3;

pub const SHOTS: [(f32, [f32; 3], [f32; 3]); 13] = [
    (0.0, [60.0, 45.0, -140.0], [0.0, 22.0, -10.0]),       // over the valley: the storm and the tiny temple
    (4.0, [25.0, 48.0, -88.0], [0.0, 10.0, -35.0]),
    (8.0, [6.0, 34.0, -52.0], [-2.0, 8.0, -22.0]),         // the hill and its boulders
    (12.0, [-15.0, 7.0, -22.0], [-6.0, 2.0, -6.0]),
    (16.0, [-18.0, 3.0, 4.0], [-8.0, 1.5, 10.0]),          // the west corner: a boulder grazes it
    (19.0, [-14.0, 1.0, 16.0], [-6.0, 0.8, 12.0]),         // down into the grass, a long slow pass
    (23.0, [-9.0, 0.85, 22.0], [-3.0, 1.0, 12.0]),
    (27.0, [-6.5, 1.0, 15.5], [4.2, 1.8, 9.2]),           // west of the gate, clear of its pillars
    (30.0, [2.0, 2.3, 13.0], [4.2, 2.0, 9.2]),            // the braziers in the rain
    (33.0, [12.0, 2.8, 10.0], [4.0, 2.5, 0.0]),           // along the colonnade
    (37.0, [17.0, 7.0, -2.0], [2.0, 7.0, -3.0]),          // the temple struck
    (41.0, [24.0, 11.0, 18.0], [0.0, 3.0, 0.0]),
    (44.0, [26.0, 12.0, 30.0], [0.0, 2.5, 0.0]),
];
pub const END: f32 = 44.0;

#[derive(Clone, Copy, Debug)]
pub enum Event { Strike, TitleOn, TitleOff, Wave, GrazeRock, ShatterRock, StrikeTemple }
pub const EVENTS: [(f32, Event); 12] = [
    (0.5, Event::Strike), (1.0, Event::TitleOn), (3.0, Event::Strike), (5.0, Event::TitleOff), (5.0, Event::Wave), (8.0, Event::Strike),
    (15.0, Event::GrazeRock), (17.5, Event::ShatterRock), (20.0, Event::Strike), (25.0, Event::Strike), (36.0, Event::StrikeTemple), (41.5, Event::Strike),
];

/// v10 shotParam: time to curve parameter (ease in on the first segment, ease out on the last).
fn shot_param(t: f32) -> f32 {
    let n = SHOTS.len();
    for i in 0..n - 1 {
        if t < SHOTS[i + 1].0 {
            let mut f = (t - SHOTS[i].0) / (SHOTS[i + 1].0 - SHOTS[i].0);
            if i == 0 { f = f * f * (3.0 - 2.0 * f) * 0.5 + f * 0.5; }
            if i == n - 2 { f = 1.0 - (1.0 - f) * (1.0 - f); }
            return (i as f32 + f) / (n - 1) as f32;
        }
    }
    1.0
}

/// three.js CatmullRomCurve3.getPoint, centripetal, open curve.
fn curve_point(pts: &[Vec3], u: f32) -> Vec3 {
    let l = pts.len();
    let p = (l - 1) as f32 * u;
    let mut ip = p.floor() as usize; let mut w = p - ip as f32;
    if ip >= l - 1 { ip = l - 2; w = 1.0; }
    let p0 = if ip > 0 { pts[ip - 1] } else { pts[0] * 2.0 - pts[1] };
    let (p1, p2) = (pts[ip], pts[ip + 1]);
    let p3 = if ip + 2 < l { pts[ip + 2] } else { pts[l - 1] * 2.0 - pts[l - 2] };
    let pw = 0.25;   // centripetal: sqrt of the distance (pow of squared distance by 0.25)
    let mut dt0 = p0.distance_squared(p1).powf(pw); let mut dt1 = p1.distance_squared(p2).powf(pw); let mut dt2 = p2.distance_squared(p3).powf(pw);
    if dt1 < 1e-4 { dt1 = 1.0; } if dt0 < 1e-4 { dt0 = dt1; } if dt2 < 1e-4 { dt2 = dt1; }
    let cubic = |x0: f32, x1: f32, x2: f32, x3: f32| -> f32 {
        let mut t1 = (x1 - x0) / dt0 - (x2 - x0) / (dt0 + dt1) + (x2 - x1) / dt1;
        let mut t2 = (x2 - x1) / dt1 - (x3 - x1) / (dt1 + dt2) + (x3 - x2) / dt2;
        t1 *= dt1; t2 *= dt1;
        let (c0, c1) = (x1, t1); let c2 = -3.0 * x1 + 3.0 * x2 - 2.0 * t1 - t2; let c3 = 2.0 * x1 - 2.0 * x2 + t1 + t2;
        c0 + c1 * w + c2 * w * w + c3 * w * w * w
    };
    Vec3::new(cubic(p0.x, p1.x, p2.x, p3.x), cubic(p0.y, p1.y, p2.y, p3.y), cubic(p0.z, p1.z, p2.z, p3.z))
}

/// Camera position and look-at point at time t of the flight.
pub fn pose(t: f32) -> (Vec3, Vec3) {
    let u = shot_param(t);
    let cam: Vec<Vec3> = SHOTS.iter().map(|s| Vec3::from(s.1)).collect();
    let look: Vec<Vec3> = SHOTS.iter().map(|s| Vec3::from(s.2)).collect();
    (curve_point(&cam, u), curve_point(&look, u))
}
