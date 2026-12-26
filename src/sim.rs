//! Simulated chart photos: two halves with a hinge between them, seen through a pinhole camera, each half in its own
//! light and with its own reflection. Only for tests.
use crate::chart::{B, Chart, H, HB, is_factory, spyder};
use crate::core::*;
use rayon::prelude::*;

pub const CAM: M3 = [[0.50, 0.25, 0.08], [0.15, 0.85, 0.20], [0.04, 0.25, 0.60]];
#[derive(Clone, Debug)]
pub struct Shot {
    /// Rotation of the whole chart in degrees
    pub yaw: f64,
    pub pitch: f64,
    pub roll: f64,
    /// How far each half is folded towards the camera, in degrees
    pub fold: [f64; 2],
    /// Width of the flat chart in the image, px (half resolution, image 3000 px wide)
    pub width: f64,
    /// Light color and strength per half
    pub light: [V3; 2],
    /// Reflection per half, as a share of a white surface
    pub veil: [f64; 2],
    /// Color of the reflection compared with the light, and its change from the top to the bottom edge
    pub veil_color: V3,
    pub veil_slope: f64,
    /// Printed colors differ from the stored ones by up to this much in L, a and b
    pub misprint: f64,
    /// Light falloff across the chart
    pub falloff: f64,
    pub blur: f32,
    pub noise: f64,
    /// Covered spot: chart px and radius
    pub finger: Option<[f64; 3]>,
    pub expose: f64,
}
impl Default for Shot {
    fn default() -> Self {
        Shot { yaw: 0.0, pitch: 0.0, roll: 0.0, fold: [0.0; 2], width: 1000.0, light: [[1.0; 3]; 2], veil: [0.0; 2], veil_color: [1.0; 3], veil_slope: 0.0, misprint: 0.0, falloff: 0.0, blur: 0.7, noise: 0.02, finger: None, expose: 0.6 }
    }
}
/// Surface color (linear sRGB) at a chart position, None: outside
pub type Surface<'a> = &'a (dyn Fn(f64, f64) -> Option<V3> + Sync);

pub fn shoot(s: &Shot, surface: Surface) -> Half {
    let (w, h) = (3000usize, 2000usize);
    let f = 4170.0; // 50 mm on full frame
    let dist = f * B as f64 / s.width;
    let rot = |a: f64, i: usize, j: usize| {
        let (sn, cs) = a.to_radians().sin_cos();
        let mut m = diag([1.0; 3]);
        (m[i][i], m[i][j], m[j][i], m[j][j]) = (cs, -sn, sn, cs);
        m
    };
    let r = mm(&rot(s.roll, 0, 1), &mm(&rot(s.pitch, 1, 2), &rot(s.yaw, 0, 2)));
    // image px -> chart px relative to the hinge
    let back: Vec<Option<M3>> = (0..2)
        .map(|k| {
            let (sn, cs) = s.fold[k].to_radians().sin_cos();
            let u = mv(&r, [cs, 0.0, if k == 0 { sn } else { -sn }]);
            let v = mv(&r, [0.0, 1.0, 0.0]);
            let to = |p: V3, z: f64| [f * p[0] + 1500.0 * (p[2] + z), f * p[1] + 1000.0 * (p[2] + z), p[2] + z];
            let (a, b, c) = (to(u, 0.0), to(v, 0.0), to([0.0; 3], dist));
            let m = [[a[0], b[0], c[0]], [a[1], b[1], c[1]], [a[2], b[2], c[2]]];
            let det = m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0]) + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
            (det > 0.0).then(|| inv(&m)).flatten()
        })
        .collect();
    let mut px: Vec<[f32; 3]> = (0..w * h)
        .into_par_iter()
        .map(|i| {
            let mut sum = [0.0; 3];
            for sub in 0..4 {
                let p = [(i % w) as f64 + [-0.25, 0.25][sub % 2], (i / w) as f64 + [-0.25, 0.25][sub / 2]];
                let hit = (0..2)
                    .filter_map(|k| {
                        let q = mv(back[k].as_ref()?, [p[0], p[1], 1.0]);
                        let (u, v) = (q[0] / q[2], q[1] / q[2]);
                        ((u >= 0.0) == (k == 1) && u.abs() < HB as f64 && v.abs() < H as f64 / 2.0).then_some((q[2], k, u + HB as f64, v + H as f64 / 2.0))
                    })
                    .max_by(|a, b| a.0.total_cmp(&b.0));
                let c = hit.and_then(|(_, k, x, y)| {
                    if s.finger.is_some_and(|g| (x - g[0]).hypot(y - g[1]) < g[2]) {
                        return Some(mv(&CAM, [0.45, 0.25, 0.18]));
                    }
                    let t = surface(x, y)?;
                    let l = 1.0 + s.falloff * (x / B as f64 - 0.5 + 0.5 * (y / H as f64 - 0.5));
                    let glow = s.veil[k] * (1.0 + s.veil_slope * (y / H as f64 - 0.5));
                    Some(std::array::from_fn(|n| mv(&CAM, std::array::from_fn(|j| t[j] + glow * s.veil_color[j]))[n] * s.light[k][n] * l))
                });
                let c = c.unwrap_or_else(|| {
                    let (a, b) = ((p[1] / 9.0).sin(), (p[0] / 23.0 + p[1] / 31.0).sin());
                    [0.16 + 0.05 * a + 0.04 * b, 0.22 + 0.06 * a + 0.05 * b, 0.12 + 0.03 * b]
                });
                (0..3).for_each(|n| sum[n] += c[n] / 4.0);
            }
            sum.map(|v| (v * s.expose) as f32)
        })
        .collect();
    if s.blur > 0.0 {
        let im = image::Rgb32FImage::from_raw(w as u32, h as u32, px.iter().flatten().copied().collect()).unwrap();
        px = image::imageops::blur(&im, s.blur).pixels().map(|p| p.0).collect();
    }
    px.par_iter_mut().enumerate().for_each(|(i, p)| {
        let mut seed = (i as u32).wrapping_mul(2654435761) ^ 0x9e37;
        for v in p {
            let mut g = 0.0;
            for _ in 0..4 {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                g += f64::from(seed) / f64::from(u32::MAX) - 0.5;
            }
            *v = (f64::from(*v) + g * 1.73 * s.noise * (f64::from(*v).max(0.0) * 0.2).sqrt()).min(1.0) as f32;
        }
    });
    Half { w, h, px, orient: 1, model: "k".into() }
}

/// A self-printed chart and its surface
pub fn own(serial: u32) -> (Chart, image::RgbImage) {
    let r = crate::chart::render(serial, "t", "", std::path::Path::new("testdata/srgb.icc"), None, false, false).unwrap();
    let mut c = r.chart.unwrap();
    for (p, pos) in c.patches.iter_mut().zip(crate::chart::positions()) {
        let q = r.rgb.get_pixel(pos[0] as u32, pos[1] as u32).0.map(lin);
        p.lab = xyz_lab(mv(&RGB_XYZ, q));
        if p.id.starts_with('D') && p.id != "D6" {
            c.gray.insert(p.id.clone(), [1.0; 2]);
        }
    }
    (c, r.rgb)
}
pub fn lin(v: u8) -> f64 {
    let v = f64::from(v) / 255.0;
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}
/// Surface of a ColorChecker Passport: the 24 patches right of the hinge, a page with other patches left of it
pub fn passport_surface(x: f64, y: f64) -> Option<V3> {
    const P: f64 = 132.0;
    let page = x >= HB as f64;
    let (u, v) = ((x - if page { HB as f64 } else { 0.0 } - 107.0) / P, (y - 392.0) / P);
    if !(-0.75..5.75).contains(&u) || !(-1.0..4.0).contains(&v) {
        return None;
    }
    let (a, b) = (u.round(), v.round());
    if !(0.0..4.0).contains(&b) || !(0.0..6.0).contains(&a) || (u - a).abs() > 0.43 || (v - b).abs() > 0.43 {
        return Some([0.02; 3]);
    }
    let i = b as usize * 6 + a as usize;
    Some(if page {
        lab_rgb(crate::chart::passport().patches[i].lab)
    } else {
        // tinted grays and saturated hues as on the creative page
        let t = i as f64;
        if i < 12 { lab_rgb([80.0 - t, (t - 6.0) * 0.8, (t - 6.0) * 1.6]) } else { lab_rgb([60.0, 45.0 * (t * 0.52).cos(), 45.0 * (t * 0.52).sin()]) }
    })
}
/// Columns A to D of the large SpyderCheckr, left of the hinge
const LEFT: [[V3; 4]; 6] = [
    [[61.35, 34.81, 18.38], [82.68, 5.03, 3.02], [85.42, 9.41, 14.49], [92.72, 1.89, 2.76]],
    [[75.5, 5.84, 50.42], [82.25, -2.42, 3.78], [74.28, 9.05, 27.21], [88.85, 1.59, 2.27]],
    [[66.82, -25.06, 23.47], [82.29, 2.2, -2.04], [64.57, 12.39, 37.24], [73.42, 0.99, 1.89]],
    [[60.53, -22.62, -20.4], [24.89, 4.43, 0.78], [44.49, 17.23, 26.24], [57.15, 0.57, 1.19]],
    [[59.66, -2.03, -28.46], [25.16, -3.88, 2.13], [25.29, 7.95, 8.87], [41.57, 0.24, 1.45]],
    [[59.15, 30.83, -5.72], [26.13, 2.61, -5.03], [22.67, 2.11, -1.1], [25.65, 1.24, 0.05]],
];
/// Surface of an open SpyderCheckr with 48 patches: columns A to D left, E to H right of the hinge, both upright
pub fn spyder_surface(x: f64, y: f64) -> Option<V3> {
    const P: f64 = 180.0;
    let page = x >= HB as f64;
    let (u, v) = ((x - if page { HB as f64 } else { 0.0 } - (HB as f64 - 3.0 * P) / 2.0) / P, (y - (H as f64 - 5.0 * P) / 2.0) / P);
    let (a, b) = (u.round(), v.round());
    if !(0.0..4.0).contains(&a) || !(0.0..6.0).contains(&b) || (u - a).abs() > 0.42 || (v - b).abs() > 0.42 {
        return Some([0.02; 3]);
    }
    let (a, b) = (a as usize, b as usize);
    Some(lab_rgb(if page { spyder().patches[(3 - a) * 6 + b].lab } else { LEFT[b][a] }))
}

pub struct Outcome {
    /// Mean color difference that the correction itself reports
    pub fit: f64,
    /// What a subject in the same light really gets, mean and largest patch
    pub real: f64,
    pub worst: f64,
}
/// Finds, measures and corrects; None: not found.
pub fn judge(s: &Shot, c: &Chart, surface: Surface) -> Option<Result<Outcome, String>> {
    let b = shoot(s, surface);
    // the correction only knows slightly wrong reference colors
    let mut seed = 77u32;
    let mut known = c.clone();
    for v in known.patches.iter_mut().flat_map(|p| p.lab.iter_mut()) {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        *v += s.misprint * (f64::from(seed >> 16) / 32768.0 - 1.0);
    }
    let f = if is_factory(c.serial) { find_factory(&b).filter(|f| f.serial == c.serial)? } else { find_charts(&Gray::from_half(&b)).into_iter().find(|f| f.serial == c.serial)? };
    Some(measure(&b, &f).and_then(|m| correction(&m, &known, "k")).map(|k| {
        let sides: &[usize] = if is_factory(c.serial) { &[1] } else { &[0, 1] };
        let light: V3 = std::array::from_fn(|n| sides.iter().map(|&h| s.light[h][n] / s.light[h][1]).sum::<f64>() / sides.len() as f64);
        let see = |t: V3| { let v = mv(&CAM, t); mv(&k.matrix, std::array::from_fn(|n| v[n] * light[n])) };
        let g = 1.0 / see([1.0; 3])[1];
        let d: Vec<f64> = c.patches.iter().map(|p| de2000(xyz_lab(mv(&RGB_XYZ, see(lab_rgb(p.lab)).map(|v| v * g))), p.lab)).collect();
        Outcome { fit: k.mean(), real: d.iter().sum::<f64>() / 24.0, worst: d.iter().copied().fold(0.0, f64::max) }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn cases() -> Vec<(String, Shot)> {
        let d = Shot::default;
        let mut v = vec![("flat, straight".to_string(), d())];
        for a in [15.0, 30.0, 45.0, 55.0, 65.0] {
            v.push((format!("whole chart turned {a}"), Shot { yaw: a, ..d() }));
            v.push((format!("whole chart tilted {a}"), Shot { pitch: a, roll: 20.0, ..d() }));
        }
        for a in [10.0, 20.0, 30.0, 45.0, 60.0] {
            v.push((format!("folded towards camera {a}+{a}"), Shot { fold: [a, a], pitch: 10.0, ..d() }));
            v.push((format!("folded away {a}+{a}"), Shot { fold: [-a, -a], roll: -8.0, ..d() }));
            v.push((format!("one half folded {a}"), Shot { fold: [0.0, a], yaw: 10.0, roll: 5.0, ..d() }));
        }
        v.push(("fold 25+25, turned 30, tilted 20, rolled 35".into(), Shot { fold: [25.0; 2], yaw: 30.0, pitch: 20.0, roll: 35.0, ..d() }));
        for r in [90.0, 137.0, 180.0, 270.0] {
            v.push((format!("rotated {r}, fold 20"), Shot { roll: r, fold: [20.0; 2], ..d() }));
        }
        for w in [2200.0, 600.0, 400.0, 300.0, 230.0, 180.0] {
            v.push((format!("chart {w} px wide, fold 15"), Shot { width: w, fold: [15.0; 2], ..d() }));
        }
        for (n, l) in [("1.3x", 1.3), ("1.8x", 1.8), ("2.5x", 2.5)] {
            v.push((format!("right half {n} brighter, fold 20"), Shot { fold: [20.0; 2], light: [[1.0 / l; 3], [1.0; 3]], ..d() }));
        }
        for c in [0.05, 0.12, 0.25] {
            v.push((format!("halves in light of other color, {:.0} %", c * 200.0), Shot { fold: [20.0; 2], light: [[1.0 + c, 1.0, 1.0 - c], [1.0 - c, 1.0, 1.0 + c]], ..d() }));
        }
        for (a, b) in [(0.03, 0.03), (0.08, 0.08), (0.15, 0.15), (0.0, 0.08), (0.02, 0.15), (0.3, 0.3)] {
            v.push((format!("reflection {:.0} % / {:.0} %", a * 100.0, b * 100.0), Shot { veil: [a, b], fold: [15.0; 2], ..d() }));
        }
        for b in [2.0, 4.0, 6.0] {
            v.push((format!("blurred {b} px"), Shot { blur: b, fold: [15.0; 2], ..d() }));
        }
        for n in [0.08, 0.2] {
            v.push((format!("noise {n}"), Shot { noise: n, fold: [15.0; 2], ..d() }));
        }
        let sky = [0.75, 1.0, 1.45];
        v.push(("hard: blue reflection 8 %".into(), Shot { veil: [0.08; 2], veil_color: sky, ..d() }));
        v.push(("hard: uneven reflection 8 %, half to one and a half".into(), Shot { veil: [0.08; 2], veil_slope: 1.0, ..d() }));
        v.push(("hard: reference off by up to 1.5, no reflection".into(), Shot { misprint: 1.5, ..d() }));
        v.push(("hard: reference off by up to 1.5, reflection 8 %".into(), Shot { misprint: 1.5, veil: [0.08; 2], ..d() }));
        v.push(("hard: all three, 4 % / 12 %, fold 20".into(), Shot { misprint: 1.5, veil: [0.04, 0.12], veil_color: sky, veil_slope: 0.7, fold: [20.0; 2], ..d() }));
        v.push(("light falloff 40 %".into(), Shot { falloff: 0.4, ..d() }));
        v.push(("dark, 4 stops under".into(), Shot { expose: 0.04, ..d() }));
        v.push(("bright, white patches clipped".into(), Shot { expose: 1.25, ..d() }));
        v.push(("finger on a corner marker".into(), Shot { finger: Some([1660.0, 1090.0, 110.0]), fold: [15.0; 2], ..d() }));
        v.push(("finger at the lower edge".into(), Shot { finger: Some([437.0, 1130.0, 90.0]), ..d() }));
        v.push(("finger on one patch".into(), Shot { finger: Some([1130.0, 900.0, 70.0]), ..d() }));
        v.push(("everything at once".into(), Shot { fold: [18.0, 28.0], yaw: -22.0, pitch: 18.0, roll: 25.0, width: 600.0, light: [[0.75, 0.72, 0.7], [1.0, 1.0, 1.05]], veil: [0.03, 0.1], blur: 1.2, noise: 0.05, falloff: 0.1, ..d() }));
        v
    }
    /// The cases that matter in the field, with limits
    #[test]
    fn folded_and_reflecting_charts_stay_accurate() {
        let (c, im) = own(3);
        let paper = |x: f64, y: f64| im.get_pixel_checked(x as u32, y as u32).map(|p| p.0.map(lin));
        let p = crate::chart::passport();
        let q = spyder();
        let tough = Shot { fold: [18.0, 28.0], yaw: -22.0, pitch: 18.0, roll: 25.0, width: 700.0, light: [[0.7; 3], [1.0; 3]], veil: [0.03, 0.12], blur: 1.0, ..Shot::default() };
        for s in [Shot::default(), Shot { fold: [45.0; 2], ..Shot::default() }, Shot { yaw: 55.0, ..Shot::default() }, tough.clone()] {
            let (a, b) = (judge(&s, &c, &paper).expect("own chart").unwrap(), judge(&s, &p, &passport_surface).expect("ColorChecker").unwrap());
            println!("{:.2} {:.2} | {:.2} {:.2}", a.real, a.worst, b.real, b.worst);
            let y = judge(&s, &q, &spyder_surface).expect("SpyderCheckr").unwrap();
            println!("SpyderCheckr {:.2} {:.2}", y.real, y.worst);
            assert!(a.real < 0.5 && b.real < 0.5 && y.real < 0.5, "{s:?}");
        }
        // numbers beyond the first 250 markers
        for n in [32, 125] {
            let (c, im) = own(n);
            let paper = |x: f64, y: f64| im.get_pixel_checked(x as u32, y as u32).map(|p| p.0.map(lin));
            let o = judge(&tough, &c, &paper).expect("high number").unwrap();
            assert!(c.serial == n && o.real < 0.5);
        }
        // finger on a patch, halves in light of different color
        let s = Shot { finger: Some([1130.0, 900.0, 70.0]), light: [[1.05, 1.0, 0.95], [0.95, 1.0, 1.05]], ..Shot::default() };
        assert!(judge(&s, &c, &paper).unwrap().unwrap().real < 0.8);
    }
    #[test]
    #[ignore = "long table for studying the method"]
    fn table() {
        let (c, im) = own(3);
        let paper = |x: f64, y: f64| im.get_pixel_checked(x as u32, y as u32).map(|p| p.0.map(lin));
        let (p, q) = (crate::chart::passport(), spyder());
        println!("{:<52} {:^24} {:^24} {:^24}", "", "own chart", "ColorChecker", "SpyderCheckr");
        println!("{:<52} {:>7} {:>7} {:>7}  {:>7} {:>7} {:>7}  {:>7} {:>7} {:>7}", "case", "fit", "real", "worst", "fit", "real", "worst", "fit", "real", "worst");
        let only = std::env::var("FARBTREU_CASES").unwrap_or_default();
        for (n, s) in cases().into_iter().filter(|c| c.0.contains(&only)) {
            let show = |r: Option<Result<Outcome, String>>| match r { None => format!("{:>23}", "NOT FOUND"), Some(Err(e)) => format!("{:>23}", &e[..e.len().min(23)]), Some(Ok(o)) => format!("{:7.2} {:7.2} {:7.2}", o.fit, o.real, o.worst) };
            println!("{n:<52} {}  {}  {}", show(judge(&s, &c, &paper)), show(judge(&s, &p, &passport_surface)), show(judge(&s, &q, &spyder_surface)));
        }
    }
}
