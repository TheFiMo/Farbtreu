//! Core: RAW -> camera RGB, find the chart, measure patches, compute matrix and camera profile.
use crate::chart::{B, Chart, E, H, HB, M, PATCH, factory, is_factory, positions};
use crate::marker::MARKER;
use rayon::prelude::*;

pub type V3 = [f64; 3];
pub type M3 = [[f64; 3]; 3];
pub const D50: V3 = [0.96422, 1.0, 0.82521];
/// Linear sRGB -> XYZ, Bradford-adapted to D50.
pub const RGB_XYZ: M3 = [[0.4360747, 0.3850649, 0.1430804], [0.2225045, 0.7168786, 0.0606169], [0.0139322, 0.0971045, 0.7141733]];

// ---------- small math ----------
pub fn mv(m: &M3, v: V3) -> V3 {
    std::array::from_fn(|i| (0..3).map(|j| m[i][j] * v[j]).sum())
}
pub fn mm(a: &M3, b: &M3) -> M3 {
    std::array::from_fn(|i| std::array::from_fn(|j| (0..3).map(|k| a[i][k] * b[k][j]).sum()))
}
pub fn diag(v: V3) -> M3 {
    std::array::from_fn(|i| std::array::from_fn(|j| if i == j { v[i] } else { 0.0 }))
}
/// Gaussian elimination with pivoting. `None` for a singular matrix.
pub fn solve(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Option<Vec<f64>> {
    let n = b.len();
    for i in 0..n {
        let p = (i..n).max_by(|&x, &y| a[x][i].abs().total_cmp(&a[y][i].abs()))?;
        if a[p][i].abs() < 1e-14 {
            return None;
        }
        a.swap(i, p);
        b.swap(i, p);
        for r in i + 1..n {
            let f = a[r][i] / a[i][i];
            for c in i..n {
                a[r][c] -= f * a[i][c];
            }
            b[r] -= f * b[i];
        }
    }
    for i in (0..n).rev() {
        b[i] = (b[i] - (i + 1..n).map(|c| a[i][c] * b[c]).sum::<f64>()) / a[i][i];
    }
    Some(b)
}
/// Least squares via the normal equations.
fn lstsq(rows: &[Vec<f64>], y: &[f64]) -> Option<Vec<f64>> {
    let n = rows.first()?.len();
    let a = (0..n).map(|i| (0..n).map(|j| rows.iter().map(|r| r[i] * r[j]).sum()).collect()).collect();
    solve(a, (0..n).map(|i| rows.iter().zip(y).map(|(r, y)| r[i] * y).sum()).collect())
}
pub fn inv(m: &M3) -> Option<M3> {
    let a: Vec<Vec<f64>> = m.iter().map(|r| r.to_vec()).collect();
    let c: Vec<Vec<f64>> = (0..3).map(|j| solve(a.clone(), (0..3).map(|i| f64::from(i == j)).collect())).collect::<Option<_>>()?;
    Some(std::array::from_fn(|i| std::array::from_fn(|j| c[j][i])))
}

// ---------- color ----------
pub fn lab_xyz(l: V3) -> V3 {
    let f = |t: f64| if t > 6.0 / 29.0 { t.powi(3) } else { (t - 4.0 / 29.0) * 108.0 / 841.0 };
    let y = (l[0] + 16.0) / 116.0;
    [f(y + l[1] / 500.0) * D50[0], f(y), f(y - l[2] / 200.0) * D50[2]]
}
pub fn xyz_lab(x: V3) -> V3 {
    let f = |t: f64| if t > 216.0 / 24389.0 { t.cbrt() } else { t * 841.0 / 108.0 + 4.0 / 29.0 };
    let (a, b, c) = (f(x[0] / D50[0]), f(x[1]), f(x[2] / D50[2]));
    [116.0 * b - 16.0, 500.0 * (a - b), 200.0 * (b - c)]
}
pub fn lab_rgb(l: V3) -> V3 {
    mv(&inv(&RGB_XYZ).unwrap_or(RGB_XYZ), lab_xyz(l))
}
pub fn encode(v: f64) -> f64 {
    let v = v.clamp(0.0, 1.0);
    if v <= 0.0031308 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }
}
pub fn de2000(p: V3, q: V3) -> f64 {
    let c7 = |c: f64| (c.powi(7) / (c.powi(7) + 25f64.powi(7))).sqrt();
    let cm = (p[1].hypot(p[2]) + q[1].hypot(q[2])) / 2.0;
    let g = 1.5 - 0.5 * c7(cm);
    let (a1, a2) = (p[1] * g, q[1] * g);
    let (c1, c2) = (a1.hypot(p[2]), a2.hypot(q[2]));
    let hue = |b: f64, a: f64| if a == 0.0 && b == 0.0 { 0.0 } else { b.atan2(a).to_degrees().rem_euclid(360.0) };
    let (h1, h2) = (hue(p[2], a1), hue(q[2], a2));
    let mut dh = h2 - h1;
    let mut hm = (h1 + h2) / 2.0;
    if c1 * c2 == 0.0 {
        dh = 0.0;
        hm = h1 + h2;
    } else if dh.abs() > 180.0 {
        dh -= 360.0 * dh.signum();
        hm = (hm + 180.0) % 360.0;
    }
    let (l, c) = ((p[0] + q[0]) / 2.0, (c1 + c2) / 2.0);
    let cs = |x: f64| x.to_radians().cos();
    let t = 1.0 - 0.17 * cs(hm - 30.0) + 0.24 * cs(2.0 * hm) + 0.32 * cs(3.0 * hm + 6.0) - 0.2 * cs(4.0 * hm - 63.0);
    let sl = 1.0 + 0.015 * (l - 50.0).powi(2) / (20.0 + (l - 50.0).powi(2)).sqrt();
    let (sc, sh) = (1.0 + 0.045 * c, 1.0 + 0.015 * c * t);
    let rt = -2.0 * c7(c) * (60.0 * (-((hm - 275.0) / 25.0).powi(2)).exp()).to_radians().sin();
    let (x, y, z) = ((q[0] - p[0]) / sl, (c2 - c1) / sc, 2.0 * (c1 * c2).sqrt() * (dh / 2.0).to_radians().sin() / sh);
    (x * x + y * y + z * z + rt * y * z).sqrt()
}

// ---------- RAW ----------
/// Linear camera RGB at half resolution (one pixel per 2x2 Bayer block), 0..1.
pub struct Half {
    pub w: usize,
    pub h: usize,
    pub px: Vec<[f32; 3]>,
    /// Exif orientation 1..8
    pub orient: u16,
    pub model: String,
}
pub fn load_half(bytes: &[u8]) -> Result<Half, String> {
    let r = craft_raw::decode(bytes).map_err(|e| e.to_string())?;
    let craft_raw::RawData::U16(d) = &r.data else { return Err("RAW files with floating point data are not supported".into()) };
    let cfa = r.cfa.as_ref().filter(|c| c.width == 2 && c.height == 2 && r.cpp == 1).ok_or("Only cameras with a Bayer sensor are supported")?;
    let a = r.active_area;
    let (w, h) = (a.width / 2, a.height / 2);
    let white = r.white_at(0);
    let ch: Vec<usize> = (0..4).map(|i| (cfa.color_at(a.x + i % 2, a.y + i / 2) as usize).min(2)).collect();
    let mut px = vec![[0f32; 3]; w * h];
    px.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        for (x, p) in row.iter_mut().enumerate() {
            let mut n = [0f32; 3];
            for (i, &c) in ch.iter().enumerate() {
                let (sx, sy) = (2 * x + i % 2, 2 * y + i / 2);
                let b = r.black.at(sx, sy, 0, 1);
                p[c] += (f32::from(d[(a.y + sy) * r.width + a.x + sx]) - b) / (white - b);
                n[c] += 1.0;
            }
            for c in 0..3 {
                p[c] /= n[c].max(1.0);
            }
        }
    });
    Ok(Half { w, h, px, orient: r.orientation.to_exif(), model: r.camera.model.clone().unwrap_or_default() })
}

// ---------- find markers ----------
pub struct Gray {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
}
impl Gray {
    pub fn from_half(b: &Half) -> Gray {
        let mut s: Vec<f32> = b.px.iter().step_by(37).map(|p| p[1]).collect();
        s.sort_by(f32::total_cmp);
        let top = s[(s.len() - 1) * 999 / 1000].max(1e-4);
        Gray { w: b.w, h: b.h, px: b.px.par_iter().map(|p| ((p[1] / top).clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8).collect() }
    }
    /// Green channel at full resolution, for charts whose markers are too small at half resolution.
    pub fn full(bytes: &[u8]) -> Result<Gray, String> {
        let r = craft_raw::decode(bytes).map_err(|e| e.to_string())?;
        let craft_raw::RawData::U16(d) = &r.data else { return Err("RAW files with floating point data are not supported".into()) };
        let cfa = r.cfa.as_ref().filter(|c| c.width == 2 && c.height == 2 && r.cpp == 1).ok_or("Only cameras with a Bayer sensor are supported")?;
        let a = r.active_area;
        let (w, h) = (a.width / 2 * 2, a.height / 2 * 2);
        let white = r.white_at(0);
        let green: [bool; 4] = std::array::from_fn(|i| cfa.color_at(a.x + i % 2, a.y + i / 2) == 1);
        let v = |x: usize, y: usize| ((f32::from(d[(a.y + y) * r.width + a.x + x]) - r.black.at(x, y, 0, 1)) / (white - r.black.at(x, y, 0, 1))).max(0.0);
        let mut px = vec![0f32; w * h];
        px.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
            for (x, o) in row.iter_mut().enumerate() {
                *o = if green[y % 2 * 2 + x % 2] {
                    v(x, y)
                } else {
                    // red and blue pixels have green neighbors on all four sides
                    let (l, r, u, b) = (if x > 0 { x - 1 } else { x + 1 }, if x + 1 < w { x + 1 } else { x - 1 }, if y > 0 { y - 1 } else { y + 1 }, if y + 1 < h { y + 1 } else { y - 1 });
                    (v(l, y) + v(r, y) + v(x, u) + v(x, b)) / 4.0
                };
            }
        });
        let mut s: Vec<f32> = px.iter().step_by(149).copied().collect();
        s.sort_by(f32::total_cmp);
        let top = s[(s.len() - 1) * 999 / 1000].max(1e-4);
        Ok(Gray { w, h, px: px.par_iter().map(|p| ((p / top).clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8).collect() })
    }
    fn at(&self, x: f64, y: f64) -> f64 {
        let (x, y) = (x.clamp(0.0, self.w as f64 - 1.001), y.clamp(0.0, self.h as f64 - 1.001));
        let (i, j) = (x as usize, y as usize);
        let (u, v) = (x - i as f64, y - j as f64);
        let p = |a: usize, b: usize| f64::from(self.px[b * self.w + a]);
        (p(i, j) * (1.0 - u) + p(i + 1, j) * u) * (1.0 - v) + (p(i, j + 1) * (1.0 - u) + p(i + 1, j + 1) * u) * v
    }
}
type P2 = [f64; 2];
/// Homography a -> b, least squares.
fn homography(a: &[P2], b: &[P2]) -> Option<M3> {
    let norm = |p: &[P2]| {
        let n = p.len() as f64;
        let (cx, cy) = (p.iter().map(|q| q[0]).sum::<f64>() / n, p.iter().map(|q| q[1]).sum::<f64>() / n);
        let s = p.iter().map(|q| (q[0] - cx).hypot(q[1] - cy)).sum::<f64>() / n;
        (cx, cy, s.max(1e-9))
    };
    let (na, nb) = (norm(a), norm(b));
    let (mut rows, mut y) = (vec![], vec![]);
    for (p, q) in a.iter().zip(b) {
        let (x, v) = ((p[0] - na.0) / na.2, (p[1] - na.1) / na.2);
        let (s, t) = ((q[0] - nb.0) / nb.2, (q[1] - nb.1) / nb.2);
        rows.push(vec![x, v, 1.0, 0.0, 0.0, 0.0, -s * x, -s * v]);
        y.push(s);
        rows.push(vec![0.0, 0.0, 0.0, x, v, 1.0, -t * x, -t * v]);
        y.push(t);
    }
    let h = lstsq(&rows, &y)?;
    let hn = [[h[0], h[1], h[2]], [h[3], h[4], h[5]], [h[6], h[7], 1.0]];
    let ta = [[1.0 / na.2, 0.0, -na.0 / na.2], [0.0, 1.0 / na.2, -na.1 / na.2], [0.0, 0.0, 1.0]];
    let tb = [[nb.2, 0.0, nb.0], [0.0, nb.2, nb.1], [0.0, 0.0, 1.0]];
    Some(mm(&tb, &mm(&hn, &ta)))
}
pub fn project(h: &M3, p: P2) -> P2 {
    let v = mv(h, [p[0], p[1], 1.0]);
    [v[0] / v[2], v[1] / v[2]]
}

/// Quadrilateral of a dark area from its edge points, clockwise (image coordinates).
fn quad(p: &[P2]) -> Option<[P2; 4]> {
    let n = p.len() as f64;
    let c = [p.iter().map(|q| q[0]).sum::<f64>() / n, p.iter().map(|q| q[1]).sum::<f64>() / n];
    let far = |o: P2| p.iter().copied().max_by(|a, b| (a[0] - o[0]).hypot(a[1] - o[1]).total_cmp(&(b[0] - o[0]).hypot(b[1] - o[1])));
    let a = far(c)?;
    let b = far(a)?;
    let side = |q: &P2| (b[0] - a[0]) * (q[1] - a[1]) - (b[1] - a[1]) * (q[0] - a[0]);
    let r = p.iter().copied().max_by(|x, y| side(x).total_cmp(&side(y)))?;
    let l = p.iter().copied().min_by(|x, y| side(x).total_cmp(&side(y)))?;
    let d = (b[0] - a[0]).hypot(b[1] - a[1]);
    // both sides of the diagonal must bulge by a similar amount, otherwise it is no quadrilateral
    let (u, v) = (side(&r) / d / d, -side(&l) / d / d);
    (u > 0.12 && v > 0.12 && u / v < 3.0 && v / u < 3.0).then_some([a, l, b, r])
}

/// Refines the corners: find the edge position across each side, fit lines, intersect them.
fn refine(g: &Gray, q: [P2; 4]) -> Option<[P2; 4]> {
    let mut lines = [[0.0; 3]; 4];
    for (i, line) in lines.iter_mut().enumerate() {
        let (a, b) = (q[i], q[(i + 1) % 4]);
        let len = (b[0] - a[0]).hypot(b[1] - a[1]);
        let nrm = [(b[1] - a[1]) / len, -(b[0] - a[0]) / len];
        let r = (len / 14.0).clamp(1.5, 6.0);
        let mut pts: Vec<P2> = vec![];
        for k in 0..24 {
            let t = 0.12 + 0.76 * f64::from(k) / 23.0;
            let c = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
            let (mut sw, mut sp) = (0.0, 0.0);
            let m = 12;
            for s in -m..=m {
                let o = f64::from(s) / f64::from(m) * r;
                let e = r / f64::from(m);
                let v = |o: f64| g.at(c[0] + nrm[0] * o, c[1] + nrm[1] * o);
                let w = (v(o + e) - v(o - e)).abs().powi(2);
                sw += w;
                sp += w * o;
            }
            if sw > 25.0 {
                pts.push([c[0] + nrm[0] * sp / sw, c[1] + nrm[1] * sp / sw]);
            }
        }
        if pts.len() < 8 {
            return None;
        }
        for _ in 0..2 {
            let n = pts.len() as f64;
            let c = [pts.iter().map(|p| p[0]).sum::<f64>() / n, pts.iter().map(|p| p[1]).sum::<f64>() / n];
            let (mut xx, mut xy, mut yy) = (0.0, 0.0, 0.0);
            for p in &pts {
                let (x, y) = (p[0] - c[0], p[1] - c[1]);
                xx += x * x;
                xy += x * y;
                yy += y * y;
            }
            let th = 0.5 * (2.0 * xy).atan2(xx - yy);
            let nn = [-th.sin(), th.cos()];
            *line = [nn[0], nn[1], nn[0] * c[0] + nn[1] * c[1]];
            let mut d: Vec<f64> = pts.iter().map(|p| (p[0] * nn[0] + p[1] * nn[1] - line[2]).abs()).collect();
            let copy = d.clone();
            d.sort_by(f64::total_cmp);
            let lim = d[d.len() / 2] * 3.0 + 0.05;
            pts = pts.into_iter().zip(copy).filter(|(_, e)| *e <= lim).map(|(p, _)| p).collect();
        }
    }
    let mut out = [[0.0; 2]; 4];
    for i in 0..4 {
        let (a, b) = (lines[(i + 3) % 4], lines[i]);
        let det = a[0] * b[1] - a[1] * b[0];
        if det.abs() < 0.2 {
            return None;
        }
        out[i] = [(a[2] * b[1] - a[1] * b[2]) / det, (a[0] * b[2] - a[2] * b[0]) / det];
        if (out[i][0] - q[i][0]).hypot(out[i][1] - q[i][1]) > 8.0 {
            return None;
        }
    }
    Some(out)
}

/// Reads the marker number. Returns the number and the corners, clockwise from top left.
fn read_marker(g: &Gray, q: [P2; 4]) -> Option<(usize, [P2; 4])> {
    let h = homography(&[[0.0, 0.0], [6.0, 0.0], [6.0, 6.0], [0.0, 6.0]], &q)?;
    let mut c = [[0.0; 6]; 6];
    for (y, row) in c.iter_mut().enumerate() {
        for (x, v) in row.iter_mut().enumerate() {
            for k in 0..9 {
                let p = project(&h, [x as f64 + 0.3 + 0.2 * f64::from(k % 3), y as f64 + 0.3 + 0.2 * f64::from(k / 3)]);
                *v += g.at(p[0], p[1]) / 9.0;
            }
        }
    }
    let (lo, hi) = c.iter().flatten().fold((255f64, 0f64), |(a, b), &v| (a.min(v), b.max(v)));
    if hi - lo < 40.0 {
        return None;
    }
    let bit = |x: usize, y: usize| c[y][x] > (lo + hi) / 2.0;
    if (0..6).any(|i| bit(i, 0) || bit(i, 5) || bit(0, i) || bit(5, i)) {
        return None;
    }
    for r in 0..4 {
        let mut code = 0u16;
        for y in 0..4 {
            for x in 0..4 {
                let (u, v) = [(x, y), (3 - y, x), (3 - x, 3 - y), (y, 3 - x)][r];
                code = code << 1 | u16::from(bit(u + 1, v + 1));
            }
        }
        if let Some(id) = MARKER.iter().position(|&m| m == code) {
            return Some((id, std::array::from_fn(|i| q[(i + r) % 4])));
        }
    }
    None
}

/// A detected chart: serial number and one homography per half, chart px -> image px.
#[derive(Clone)]
pub struct Found {
    pub serial: u32,
    pub hs: [M3; 2],
    pub markers: usize,
}
impl Found {
    /// From full to half resolution: pixel (x, y) covers full pixels 2x and 2x + 1.
    pub fn halved(mut self) -> Found {
        let m = [[0.5, 0.0, -0.25], [0.0, 0.5, -0.25], [0.0, 0.0, 1.0]];
        self.hs = self.hs.map(|h| mm(&m, &h));
        self
    }
}
/// The most visible chart.
pub fn find_chart(g: &Gray) -> Option<Found> {
    let mut v = find_charts(g);
    v.sort_by_key(|f| std::cmp::Reverse(f.markers));
    v.into_iter().next()
}
/// All self-printed charts in the image.
pub fn find_charts(g: &Gray) -> Vec<Found> {
    let (w, h) = (g.w, g.h);
    let mut sum = vec![0u32; (w + 1) * (h + 1)];
    for y in 0..h {
        let mut s = 0;
        for x in 0..w {
            s += u32::from(g.px[y * w + x]);
            sum[(y + 1) * (w + 1) + x + 1] = sum[y * (w + 1) + x + 1].wrapping_add(s);
        }
    }
    let hits: Vec<(usize, [P2; 4])> = [12usize, 32, 80]
        .into_par_iter()
        .flat_map_iter(|r| {
            // adaptive threshold, then connected dark areas
            let mut dark = vec![false; w * h];
            dark.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
                let (y0, y1) = (y.saturating_sub(r), (y + r + 1).min(h));
                for (x, d) in row.iter_mut().enumerate() {
                    let (x0, x1) = (x.saturating_sub(r), (x + r + 1).min(w));
                    let s = |a: usize, b: usize| sum[b * (w + 1) + a];
                    let t = s(x1, y1).wrapping_sub(s(x0, y1)).wrapping_sub(s(x1, y0)).wrapping_add(s(x0, y0));
                    *d = (u32::from(g.px[y * w + x]) + 7) * ((x1 - x0) * (y1 - y0)) as u32 <= t;
                }
            });
            let mut out = vec![];
            let mut stack = vec![];
            let mut edge: Vec<P2> = vec![];
            let (mut area, mut rows) = (Vec::<(usize, usize)>::new(), Vec::<(usize, usize)>::new());
            for i in 0..w * h {
                if !dark[i] {
                    continue;
                }
                dark[i] = false;
                stack.push(i);
                edge.clear();
                let (mut n, mut bx) = (0usize, [w, h, 0, 0]);
                // edge points: the first and last pixel of each row are enough for the hull
                area.clear();
                while let Some(p) = stack.pop() {
                    let (x, y) = (p % w, p / w);
                    n += 1;
                    bx = [bx[0].min(x), bx[1].min(y), bx[2].max(x), bx[3].max(y)];
                    area.push((x, y));
                    for (ok, q) in [(x > 0, p.wrapping_sub(1)), (x + 1 < w, p + 1), (y > 0, p.wrapping_sub(w)), (y + 1 < h, p + w)] {
                        if ok && dark[q] {
                            dark[q] = false;
                            stack.push(q);
                        }
                    }
                }
                let (bw, bh) = (bx[2] - bx[0] + 1, bx[3] - bx[1] + 1);
                if bw < 12 || bh < 12 || bw > w / 3 || bh > h / 3 || bw > 3 * bh || bh > 3 * bw || n * 5 < bw * bh {
                    continue;
                }
                rows.clear();
                rows.resize(bh, (w, 0));
                for &(x, y) in &area {
                    let e = &mut rows[y - bx[1]];
                    *e = (e.0.min(x), e.1.max(x));
                }
                edge.extend(rows.iter().enumerate().flat_map(|(y, &(a, b))| [a, b].map(|x| [x as f64, (y + bx[1]) as f64])));
                if let Some(m) = quad(&edge).and_then(|q| refine(g, q)).and_then(|q| read_marker(g, q)) {
                    out.push(m);
                }
            }
            out
        })
        .collect();
    // 8 markers per serial number: 0-3 left half, 4-7 right half
    let mut all: Vec<Found> = vec![];
    for s in 0..crate::chart::MAX_SERIAL as usize {
        let mut hs = [[[0.0; 3]; 3]; 2];
        let mut markers = 0;
        let ok = (0..2).all(|half| {
            let (mut a, mut b) = (vec![], vec![]);
            for k in 0..4 {
                let Some((_, q)) = hits.iter().find(|(id, _)| *id == s * 8 + half * 4 + k) else { continue };
                let (e, m, hb, hh) = (E as f64, M as f64, HB as f64, H as f64);
                let o = [[e, e], [hb - e - m, e], [hb - e - m, hh - e - m], [e, hh - e - m]][k];
                let x = o[0] + half as f64 * hb - 0.5;
                let y = o[1] - 0.5;
                a.extend([[x, y], [x + m, y], [x + m, y + m], [x, y + m]]);
                b.extend(*q);
            }
            let Some(hm) = (a.len() >= 12).then(|| homography(&a, &b)).flatten() else { return false };
            let err = a.iter().map(|p| project(&hm, *p)).zip(&b).map(|(p, q)| (p[0] - q[0]).hypot(p[1] - q[1])).sum::<f64>() / a.len() as f64;
            hs[half] = hm;
            markers += a.len() / 4;
            err < 4.0
        });
        if ok {
            all.push(Found { serial: s as u32 + 1, hs, markers });
        }
    }
    all
}

// ---------- purchased charts with 24 patches: ColorChecker, SpyderCheckr ----------
/// Finds plain areas of similar size, lays a 6x4 grid over them and checks the colors of all known charts.
pub fn find_factory(b: &Half) -> Option<Found> {
    let k = (b.w.max(b.h) / 1300).max(1);
    let (w, h) = (b.w / k, b.h / k);
    if w < 40 || h < 40 {
        return None;
    }
    let mut s: Vec<f32> = b.px.iter().step_by(41).map(|p| p[1]).collect();
    s.sort_by(f32::total_cmp);
    let top = s[(s.len() - 1) * 995 / 1000].max(1e-4);
    let small: Vec<[f32; 3]> = (0..w * h)
        .into_par_iter()
        .map(|i| {
            let mut c = [0f32; 3];
            for j in 0..k * k {
                let p = b.px[(i / w * k + j / k) * b.w + i % w * k + j % k];
                (0..3).for_each(|n| c[n] += p[n]);
            }
            c.map(|v| v / (k * k) as f32)
        })
        .collect();
    let enc: Vec<[f32; 3]> = small.par_iter().map(|p| p.map(|v| (v / top).clamp(0.0, 1.0).powf(1.0 / 2.2))).collect();
    let mut flat: Vec<bool> = (0..w * h)
        .into_par_iter()
        .map(|i| {
            let (x, y) = (i % w, i / w);
            x > 0 && y > 0 && x + 1 < w && y + 1 < h && (0..3).all(|n| (enc[i + 1][n] - enc[i - 1][n]).abs() < 0.045 && (enc[i + w][n] - enc[i - w][n]).abs() < 0.045)
        })
        .collect();
    // plain areas: center and edge length
    let mut blobs: Vec<(P2, f64)> = vec![];
    let mut stack = vec![];
    for i in 0..w * h {
        if !flat[i] {
            continue;
        }
        flat[i] = false;
        stack.push(i);
        let (mut n, mut sx, mut sy, mut bx) = (0usize, 0usize, 0usize, [w, h, 0, 0]);
        while let Some(p) = stack.pop() {
            let (x, y) = (p % w, p / w);
            n += 1;
            sx += x;
            sy += y;
            bx = [bx[0].min(x), bx[1].min(y), bx[2].max(x), bx[3].max(y)];
            for q in [p - 1, p + 1, p - w, p + w] {
                if flat[q] {
                    flat[q] = false;
                    stack.push(q);
                }
            }
        }
        let (bw, bh) = (bx[2] - bx[0] + 1, bx[3] - bx[1] + 1);
        if bw >= 5 && bh >= 5 && bw < w / 5 && bh < w / 5 && bw < 3 * bh && bh < 3 * bw && n * 100 > bw * bh * 42 {
            blobs.push(([sx as f64 / n as f64, sy as f64 / n as f64], (n as f64).sqrt() + 2.0));
        }
    }
    let known: Vec<(u32, Vec<V3>, Vec<V3>)> = factory().iter().map(|c| (c.serial, c.patches.iter().map(|p| p.lab).collect(), c.patches.iter().map(|p| lab_rgb(p.lab)).collect())).collect();
    let sub = |a: P2, b: P2| [a[0] - b[0], a[1] - b[1]];
    let len = |a: P2| a[0].hypot(a[1]);
    let mut used = vec![false; blobs.len()];
    let mut best: Option<(f64, M3, u32)> = None;
    for s in 0..blobs.len() {
        if used[s] {
            continue;
        }
        let (c, z) = blobs[s];
        let near: Vec<usize> = (0..blobs.len()).filter(|&j| j != s && (0.6..1.6).contains(&(blobs[j].1 / z)) && (0.6..2.3).contains(&(len(sub(blobs[j].0, c)) / z))).collect();
        for &a in &near {
            for &d in &near {
                let (u, v) = (sub(blobs[a].0, c), sub(blobs[d].0, c));
                let (cross, dot) = (u[0] * v[1] - u[1] * v[0], u[0] * v[0] + u[1] * v[1]);
                if cross <= 0.0 || dot.abs() > 0.6 * cross || !(0.42..2.4).contains(&(len(u) / len(v))) || used[s] {
                    continue;
                }
                // grow the grid; the steps follow the perspective
                let mut grid: std::collections::BTreeMap<(i32, i32), (P2, P2, P2)> = Default::default();
                grid.insert((0, 0), (c, u, v));
                let mut members = vec![s];
                let mut todo = vec![(0, 0)];
                while let Some(g) = todo.pop() {
                    let (p, u, v) = grid[&g];
                    for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                        let t = (g.0 + dx, g.1 + dy);
                        if grid.contains_key(&t) || t.0.abs() > 6 || t.1.abs() > 6 {
                            continue;
                        }
                        let (fx, fy) = (f64::from(dx), f64::from(dy));
                        let e = [p[0] + u[0] * fx + v[0] * fy, p[1] + u[1] * fx + v[1] * fy];
                        let Some(j) = (0..blobs.len()).filter(|&j| (0.6..1.6).contains(&(blobs[j].1 / z))).min_by(|&i, &j| len(sub(blobs[i].0, e)).total_cmp(&len(sub(blobs[j].0, e)))) else { continue };
                        if len(sub(blobs[j].0, e)) > 0.22 * len(u).min(len(v)) {
                            continue;
                        }
                        let q = blobs[j].0;
                        let st = [(q[0] - p[0]) * (fx + fy), (q[1] - p[1]) * (fx + fy)];
                        grid.insert(t, if dx != 0 { (q, st, v) } else { (q, u, st) });
                        members.push(j);
                        todo.push(t);
                    }
                }
                if grid.len() < 10 {
                    continue;
                }
                members.iter().for_each(|&j| used[j] = true);
                let (x0, x1) = grid.keys().fold((9, -9), |a, g| (a.0.min(g.0), a.1.max(g.0)));
                let (y0, y1) = grid.keys().fold((9, -9), |a, g| (a.0.min(g.1), a.1.max(g.1)));
                for r in 0..4 {
                    let (gw, gh) = if r % 2 == 0 { (6, 4) } else { (4, 6) };
                    for ox in (x0.min(x1 - gw + 1) - 1)..=(x0.max(x1 - gw + 1) + 1) {
                        for oy in (y0.min(y1 - gh + 1) - 1)..=(y0.max(y1 - gh + 1) + 1) {
                            // grid position -> column/row of the chart, four rotations
                            let map = |g: &(i32, i32)| {
                                let (i, j) = (g.0 - ox, g.1 - oy);
                                let (col, row) = [(i, j), (j, 3 - i), (5 - i, 3 - j), (5 - j, i)][r as usize];
                                ((0..6).contains(&col) && (0..4).contains(&row)).then_some([f64::from(col), f64::from(row)])
                            };
                            let (p, q): (Vec<P2>, Vec<P2>) = grid.iter().filter_map(|(g, v)| map(g).map(|m| (m, v.0))).unzip();
                            if p.len() < 10 {
                                continue;
                            }
                            let Some(hm) = homography(&p, &q) else { continue };
                            let mut cam = vec![];
                            for i in 0..24 {
                                let t = project(&hm, [f64::from(i % 6), f64::from(i / 6)]);
                                if t[0] < 1.0 || t[1] < 1.0 || t[0] > w as f64 - 2.0 || t[1] > h as f64 - 2.0 {
                                    break;
                                }
                                cam.push(small[t[1].round() as usize * w + t[0].round() as usize].map(f64::from));
                            }
                            if cam.len() < 24 {
                                continue;
                            }
                            for (serial, labs, target) in &known {
                                let Some(m) = fit(&cam, target, &[true; 24], None) else { continue };
                                let e = (0..24).map(|i| de2000(xyz_lab(mv(&RGB_XYZ, mv(&m, cam[i]))), labs[i])).sum::<f64>() / 24.0;
                                if best.is_none_or(|b| e < b.0) {
                                    best = Some((e, hm, *serial));
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    // random grids (color fans, tiles) score far worse
    let (e, hm, serial) = best?;
    if e > 9.0 {
        return None;
    }
    let f = k as f64;
    let up = [[f, 0.0, (f - 1.0) / 2.0], [0.0, f, (f - 1.0) / 2.0], [0.0, 0.0, 1.0]];
    let hm = mm(&up, &hm);
    Some(Found { serial, hs: [hm, hm], markers: 0 })
}

// ---------- measure ----------
fn median(v: &mut [f32]) -> f64 {
    let m = v.len() / 2;
    f64::from(*v.select_nth_unstable_by(m, f32::total_cmp).1)
}
fn sample(b: &Half, h: &M3, x: f64, y: f64, r: f64, step: f64) -> Option<V3> {
    let n = (2.0 * r / step) as i32;
    let mut c: [Vec<f32>; 3] = Default::default();
    for j in 0..=n {
        for i in 0..=n {
            let p = project(h, [x - r + f64::from(i) * step, y - r + f64::from(j) * step]);
            if p[0] < 0.0 || p[1] < 0.0 || p[0] >= b.w as f64 - 0.5 || p[1] >= b.h as f64 - 0.5 {
                return None;
            }
            let q = b.px[p[1].round() as usize * b.w + p[0].round() as usize];
            (0..3).for_each(|k| c[k].push(q[k]));
        }
    }
    Some(std::array::from_fn(|k| median(&mut c[k])))
}
pub fn sample_spot(b: &Half, x: usize, y: usize, r: usize) -> V3 {
    let mut c: [Vec<f32>; 3] = Default::default();
    for j in y.saturating_sub(r)..(y + r + 1).min(b.h) {
        for i in x.saturating_sub(r)..(x + r + 1).min(b.w) {
            (0..3).for_each(|k| c[k].push(b.px[j * b.w + i][k]));
        }
    }
    std::array::from_fn(|k| if c[k].is_empty() { 0.0 } else { median(&mut c[k]) })
}

pub struct Measured {
    /// Camera RGB per patch, with the illumination gradient removed.
    pub cam: Vec<V3>,
    pub ok: Vec<bool>,
    /// Brightest to darkest spot, minus 1.
    pub light: Option<f64>,
    /// Unmodified camera RGB, 1 = saturation, and illumination per patch (mean 1, empty: not measurable)
    pub raw: Vec<V3>,
    pub map: Vec<f64>,
    /// Gray background per half, in the same units as `cam`. None: chart without a background
    pub back: Option<[V3; 2]>,
    /// Difference in light color between the halves in percent, evened out
    pub two_lights: f64,
}
/// Raw values of the patches and of the background left and right of each patch.
pub fn samples(b: &Half, f: &Found) -> Result<(Vec<V3>, Vec<[V3; 2]>), String> {
    let k = PATCH as f64 / 2.0;
    let cut = "The chart is cut off in the photo";
    let (mut raw, mut bg) = (vec![], vec![]);
    for p in positions() {
        let h = &f.hs[usize::from(p[0] >= HB as f64)];
        raw.push(sample(b, h, p[0], p[1], k * 0.5, 4.0).ok_or(cut)?);
        bg.push([sample(b, h, p[0] - k - 22.0, p[1], 9.0, 2.0).ok_or(cut)?, sample(b, h, p[0] + k + 22.0, p[1], 9.0, 2.0).ok_or(cut)?]);
    }
    Ok((raw, bg))
}
pub fn measure(b: &Half, f: &Found) -> Result<Measured, String> {
    if is_factory(f.serial) {
        // unit: patch pitch. There is no gray background, so illumination is not evened out
        let cam: Vec<V3> = (0..24).map(|i| sample(b, &f.hs[0], (i % 6) as f64, (i / 6) as f64, 0.22, 0.02)).collect::<Option<_>>().ok_or("The chart is cut off in the photo")?;
        return Ok(Measured { ok: cam.iter().map(|v| v.iter().all(|c| *c < 0.97)).collect(), raw: cam.clone(), map: vec![], cam, light: None, back: None, two_lights: 0.0 });
    }
    let pos = positions();
    let mut raw = vec![[0.0; 3]; pos.len()];
    let mut light = vec![1.0; pos.len()];
    let row = |x: f64, y: f64| {
        let (x, y) = (x / B as f64, y / H as f64);
        vec![1.0, x, y, x * x, x * y, y * y]
    };
    let k = PATCH as f64 / 2.0;
    let mut color = [[0.0; 3]; 2];
    for half in 0..2 {
        let (mut rows, mut bg) = (vec![], vec![]);
        for (i, p) in pos.iter().enumerate().filter(|(_, p)| (p[0] >= HB as f64) == (half == 1)) {
            raw[i] = sample(b, &f.hs[half], p[0], p[1], k * 0.5, 4.0).ok_or("The chart is cut off in the photo")?;
            for x in [p[0] - k - 22.0, p[0] + k + 22.0] {
                let v = sample(b, &f.hs[half], x, p[1], 9.0, 2.0).ok_or("The chart is cut off in the photo")?;
                (0..3).for_each(|n| color[half][n] += v[n]);
                rows.push(row(x, p[1]));
                bg.push(v.iter().sum::<f64>() / 3.0);
            }
        }
        let c = lstsq(&rows, &bg).ok_or("Illumination could not be determined")?;
        for (i, p) in pos.iter().enumerate().filter(|(_, p)| (p[0] >= HB as f64) == (half == 1)) {
            light[i] = row(p[0], p[1]).iter().zip(&c).map(|(a, b)| a * b).sum();
        }
    }
    let mean = light.iter().sum::<f64>() / light.len() as f64;
    let (lo, hi) = light.iter().fold((f64::MAX, f64::MIN), |(a, b), &v| (a.min(v), b.max(v)));
    if lo <= 0.0 {
        return Err("The chart is too dark".into());
    }
    let ok = raw.iter().map(|v| v.iter().all(|c| *c < 0.97)).collect();
    // Folded halves can face light of different color, e.g. sky and lawn. Both backgrounds are the same print, so they
    // must look the same. Up to 2.5 % is within the evenness of a print and stays as it is.
    let color = color.map(|c| c.map(|v| v * 3.0 / (c[0] + c[1] + c[2])));
    let ratio: V3 = std::array::from_fn(|n| color[0][n] / color[1][n]);
    let apart = [0, 2].map(|n| (ratio[n] / ratio[1]).ln().abs() * 100.0).into_iter().fold(0.0, f64::max);
    let part = ((apart - 2.5) / 3.5).clamp(0.0, 1.0);
    let even = |half: usize| ratio.map(|q| q.powf(if half == 0 { -0.5 } else { 0.5 } * part));
    let cam = raw.iter().zip(&light).enumerate().map(|(i, (v, l))| { let e = even(usize::from(pos[i][0] >= HB as f64)); std::array::from_fn(|n| v[n] * mean / l * e[n]) }).collect();
    let back = std::array::from_fn(|half| { let e = even(half); std::array::from_fn(|n| color[half][n] * mean * e[n]) });
    Ok(Measured { cam, ok, light: Some(hi / lo - 1.0), map: light.iter().map(|l| l / mean).collect(), raw, back: Some(back), two_lights: if part > 0.0 { apart } else { 0.0 } })
}

// ---------- correction ----------
#[derive(Clone, Default)]
pub struct Correction {
    pub serial: u32,
    pub chart_name: String,
    pub camera: String,
    /// Camera RGB -> linear sRGB.
    pub matrix: M3,
    /// Camera RGB of a neutral surface, G = 1.
    pub neutral: V3,
    /// The neutral point comes from calibrated gray patches; R/B spread in percent.
    pub gray_spread: Option<f64>,
    pub de: Vec<f64>,
    pub ok: Vec<bool>,
    pub loo: f64,
    pub light: Option<f64>,
    pub raw: Vec<V3>,
    pub map: Vec<f64>,
    /// Reflection on the chart per half, as a share of a white surface. Already subtracted.
    pub veil: [f64; 2],
    /// The same in camera RGB
    pub haze: [V3; 2],
    /// Patches that do not fit at all, e.g. covered by a finger. Left out.
    pub odd: Vec<usize>,
    pub two_lights: f64,
    /// Best eyedropper patch and the white balance a click on it would give
    pub pick: Option<(String, (u32, i32))>,
    /// Per patch: label, reference and the Lab value measured in the photo after correction.
    pub fields: Vec<(String, V3, V3)>,
    /// Rectified, corrected chart for the fit view.
    pub sheet: Option<std::sync::Arc<crate::scene::Img>>,
    /// White balance as temperature and tint, matching the color matrices of the camera's standard profile.
    /// None: there is no standard profile, so our own profile carries the white balance at TEMP/TINT.
    pub wb: Option<(u32, i32)>,
    /// All charts in the photo, a purchased one first.
    pub seen: Vec<u32>,
    /// Outlines of these charts in the upright photo, 0 to 1
    pub frames: Vec<Frame>,
}
/// A chart in the photo: serial number and its corners, 0 to 1 of width and height.
pub type Frame = (u32, [[f64; 2]; 4]);
impl Correction {
    pub fn mean(&self) -> f64 {
        let v: Vec<f64> = self.de.iter().zip(&self.ok).filter(|x| *x.1).map(|x| *x.0).collect();
        v.iter().sum::<f64>() / v.len().max(1) as f64
    }
    pub fn max(&self) -> f64 {
        self.de.iter().zip(&self.ok).filter(|x| *x.1).map(|x| *x.0).fold(0.0, f64::max)
    }
    /// Preview: camera RGB -> 8-bit sRGB. Clipped areas stay neutral.
    pub fn apply(&self, c: [f32; 3]) -> [u8; 3] {
        let n = self.neutral.iter().fold(0f64, |a, b| a.max(*b));
        let v = mv(&self.matrix, std::array::from_fn(|i| f64::from(c[i]).min(self.neutral[i] / n)));
        v.map(|x| (encode(x) * 255.0 + 0.5) as u8)
    }
}

/// Rectifies the chart and applies the correction.
pub fn sheet(b: &Half, f: &Found, c: &Correction) -> crate::scene::Img {
    let pass = is_factory(f.serial);
    let (w, h) = if pass { (870, 580) } else { (B / 2, H / 2) };
    let mut rgb = vec![0u8; w * h * 3];
    rgb.par_chunks_mut(w * 3).enumerate().for_each(|(y, row)| {
        for x in 0..w {
            let p = if pass { [x as f64 / 145.0 - 0.5, y as f64 / 145.0 - 0.5] } else { [x as f64 * 2.0, y as f64 * 2.0] };
            let q = project(&f.hs[usize::from(!pass && x >= w / 2)], p);
            if q[0] >= 0.0 && q[1] >= 0.0 && q[0] < b.w as f64 - 1.0 && q[1] < b.h as f64 - 1.0 {
                let (v, z) = (b.px[q[1].round() as usize * b.w + q[0].round() as usize], c.haze[usize::from(!pass && x >= w / 2)]);
                row[x * 3..x * 3 + 3].copy_from_slice(&c.apply(std::array::from_fn(|n| v[n] - z[n] as f32)));
            }
        }
    });
    crate::scene::Img { w, h, rgb }
}

/// 3x3 without offset, relative weighting. `neutral` is mapped exactly to R = G = B.
fn fit(cam: &[V3], target: &[V3], use_: &[bool], neutral: Option<V3>) -> Option<M3> {
    let (mut rows, mut y): (Vec<Vec<f64>>, [Vec<f64>; 3]) = (vec![], Default::default());
    for ((c, t), _) in cam.iter().zip(target).zip(use_).filter(|x| *x.1) {
        let w = 1.0 / ((t[0] + t[1] + t[2]) / 3.0 + 0.03);
        rows.push(c.iter().map(|v| v * w).collect());
        (0..3).for_each(|k| y[k].push(t[k] * w));
    }
    let mut m = [[0.0; 3]; 3];
    for k in 0..3 {
        m[k] = lstsq(&rows, &y[k])?.try_into().ok()?;
    }
    if let Some(n) = neutral {
        let ata = (0..3).map(|i| (0..3).map(|j| rows.iter().map(|r| r[i] * r[j]).sum()).collect()).collect();
        let c = solve(ata, n.to_vec())?;
        let cur = mv(&m, n);
        let want = cur[0] * 0.2126 + cur[1] * 0.7152 + cur[2] * 0.0722;
        let q: f64 = (0..3).map(|i| n[i] * c[i]).sum();
        for i in 0..3 {
            for j in 0..3 {
                m[i][j] += (want - cur[i]) * c[j] / q;
            }
        }
    }
    Some(m)
}

/// Lightness of the printed background, linear
const BACK: f64 = 0.128;
/// Smaller reflections are within the measuring uncertainty and stay as they are.
const VEIL_MIN: f64 = 0.01;
/// Neutral point from the calibrated gray patches, with the spread in percent
fn gray_point(cam: &[V3], ok: &[bool], chart: &Chart, target: &[V3]) -> Option<(V3, f64)> {
    let back = if is_factory(chart.serial) { fit(cam, target, ok, None).and_then(|m| inv(&m)) } else { None };
    let g: Vec<[f64; 2]> = (0..cam.len())
        .filter(|&i| ok[i])
        .filter_map(|i| {
            let mut e = *chart.gray.get(&chart.patches[i].id)?;
            if let Some(b) = &back {
                // purchased chart: residual color of the gray patch the way this camera sees it
                let (g, w) = (mv(b, target[i]), mv(b, [1.0; 3]));
                e = [g[0] / g[1] / (w[0] / w[1]), g[2] / g[1] / (w[2] / w[1])];
            }
            Some([cam[i][0] / cam[i][1] / e[0], cam[i][2] / cam[i][1] / e[1]])
        })
        .collect();
    if g.len() < 3 {
        return None;
    }
    let n = g.len() as f64;
    let a: [f64; 2] = std::array::from_fn(|k| g.iter().map(|v| v[k]).sum::<f64>() / n);
    let spread = (0..2).map(|k| (g.iter().map(|v| (v[k] / a[k] - 1.0).powi(2)).sum::<f64>() / n).sqrt() * 100.0).fold(0.0, f64::max);
    Some(([a[0], 1.0, a[1]], spread))
}
/// Camera RGB of reflected light per unit of reflection, for each half. Own chart: the light color is that of the gray
/// background. Purchased chart: that of the gray patches, scaled by its white patch.
fn haze_unit(m: &Measured, ok: &[bool], chart: &Chart, target: &[V3]) -> Option<[V3; 2]> {
    if let Some(b) = m.back {
        return Some(b.map(|c| c.map(|v| v / BACK)));
    }
    let i = (18..24).find(|&i| ok[i])?;
    let n = gray_point(&m.cam, ok, chart, target)?.0;
    Some([n.map(|v| v * m.cam[i][1] / target[i][1]); 2])
}
/// Removes the reflection `v` per half. Own chart: the background keeps its value, so the exposure stays the same.
fn clear(m: &Measured, unit: &[V3; 2], v: [f64; 2]) -> Vec<V3> {
    let own = m.back.is_some();
    m.cam
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let k = usize::from(own && i % 6 > 2);
            let s = if own { v[k] / BACK } else { 0.0 };
            std::array::from_fn(|n| c[n] * (1.0 + s) - unit[k][n] * v[k])
        })
        .collect()
}
/// Reflections add the same light to all patches of a half. No matrix can explain that, so it can be separated: the
/// best value is the one with which all patches fit their known colors best.
fn find_veil(m: &Measured, ok: &[bool], chart: &Chart, target: &[V3], labs: &[V3], unit: &[V3; 2]) -> [f64; 2] {
    let own = m.back.is_some();
    let cost = |v: [f64; 2]| -> f64 {
        let cam = clear(m, unit, v);
        if cam.iter().zip(ok).any(|(c, o)| *o && c.iter().any(|x| *x <= 0.0)) {
            return f64::MAX;
        }
        let n = gray_point(&cam, ok, chart, target).map(|g| g.0);
        let Some(mat) = fit(&cam, target, ok, n) else { return f64::MAX };
        // a single misfit must not steer the result
        (0..cam.len()).filter(|&i| ok[i]).map(|i| de2000(xyz_lab(mv(&RGB_XYZ, mv(&mat, cam[i]))), labs[i]).min(8.0)).sum()
    };
    let at = |a: f64, b: f64| if own { [a, b] } else { [a, a] };
    let mut best = ([0.0; 2], cost([0.0; 2]));
    for a in 0..=12 {
        for b in 0..=if own { 12 } else { 0 } {
            let v = at(f64::from(a) * 0.035, f64::from(b) * 0.035);
            let e = cost(v);
            if e < best.1 {
                best = (v, e);
            }
        }
    }
    let mut step = 0.0175;
    while step > 0.0004 {
        let from = best.0;
        for (a, b) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0), (1.0, 1.0), (-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0)] {
            let v = at((from[0] + a * step).max(0.0), (from[1] + b * step).max(0.0));
            let e = cost(v);
            if e < best.1 {
                best = (v, e);
            }
        }
        if best.0 == from {
            step /= 2.0;
        }
    }
    if best.0.iter().all(|v| *v < VEIL_MIN) { [0.0; 2] } else { best.0 }
}

pub fn correction(m: &Measured, chart: &Chart, camera: &str) -> Result<Correction, String> {
    if m.ok.iter().filter(|o| **o).count() < 12 {
        return Err("Too many patches are overexposed, expose the chart a little less".into());
    }
    let labs: Vec<V3> = chart.patches.iter().map(|p| p.lab).collect();
    let target: Vec<V3> = labs.iter().map(|l| lab_rgb(*l)).collect();
    let bad = "The matrix cannot be computed";
    let mut use_ = m.ok.clone();
    let mut odd: Vec<usize> = vec![];
    let (cam, veil, unit) = loop {
        let unit = haze_unit(m, &use_, chart, &target);
        let veil = unit.map_or([0.0; 2], |u| find_veil(m, &use_, chart, &target, &labs, &u));
        let cam = unit.map_or_else(|| m.cam.clone(), |u| clear(m, &u, veil));
        // A covered patch stands out only when it is not part of the fit itself, and only if everything else fits
        let used: Vec<usize> = (0..labs.len()).filter(|&i| use_[i]).collect();
        let without = |i: usize| -> Option<(f64, f64)> {
            let mut u = use_.clone();
            u[i] = false;
            let mat = fit(&cam, &target, &u, gray_point(&cam, &u, chart, &target).map(|g| g.0))?;
            let e = |i: usize| de2000(xyz_lab(mv(&RGB_XYZ, mv(&mat, cam[i]))), labs[i]);
            Some((e(i), used.iter().filter(|&&j| j != i).map(|&j| e(j)).sum::<f64>() / (used.len() - 1) as f64))
        };
        let worst = used.iter().filter_map(|&i| without(i).map(|(e, rest)| (i, e, rest))).min_by(|a, b| a.2.total_cmp(&b.2));
        match worst {
            Some((i, e, rest)) if odd.len() < 3 && used.len() > 16 && e > 10.0 && e > 5.0 * rest => {
                use_[i] = false;
                odd.push(i);
            }
            _ => break (cam, veil, unit),
        }
    };
    let gray = gray_point(&cam, &use_, chart, &target);
    let (neutral, spread) = (gray.map(|g| g.0), gray.map(|g| g.1));
    let mat = fit(&cam, &target, &use_, neutral).ok_or(bad)?;
    let err = |mat: &M3, i: usize| de2000(xyz_lab(mv(&RGB_XYZ, mv(mat, cam[i]))), labs[i]);
    let mut loo = vec![];
    for i in (0..labs.len()).filter(|&i| use_[i]) {
        let mut u = use_.clone();
        u[i] = false;
        loo.push(err(&fit(&cam, &target, &u, neutral).ok_or(bad)?, i));
    }
    let n = match neutral {
        Some(n) => n,
        None => {
            let n = mv(&inv(&mat).ok_or(bad)?, [1.0; 3]);
            n.map(|v| v / n[1])
        }
    };
    if n.iter().any(|v| !v.is_finite() || *v <= 0.0) {
        return Err(bad.into());
    }
    let haze = unit.map_or([[0.0; 3]; 2], |u| std::array::from_fn(|k| u[k].map(|c| c * veil[k] / if m.back.is_some() { 1.0 + veil[k] / BACK } else { 1.0 })));
    Ok(Correction {
        serial: chart.serial,
        chart_name: chart.name.clone(),
        camera: camera.into(),
        neutral: n,
        gray_spread: spread,
        de: (0..labs.len()).map(|i| err(&mat, i)).collect(),
        matrix: mat,
        ok: use_,
        loo: loo.iter().sum::<f64>() / loo.len() as f64,
        light: m.light,
        raw: m.raw.clone(),
        map: m.map.clone(),
        veil,
        haze,
        odd,
        two_lights: m.two_lights,
        pick: None,
        fields: chart.patches.iter().enumerate().map(|(i, p)| (format!("{} {}", p.id, p.name), p.lab, xyz_lab(mv(&RGB_XYZ, mv(&mat, cam[i]))))).collect(),
        sheet: None,
        wb: None,
        seen: vec![],
        frames: vec![],
    })
}

// ---------- Lightroom profile ----------
/// White point Lightroom assumes at 5000 K / tint +10. The profile matrix maps exactly this point
/// to the neutral point of the chart, which is why the XMP always contains these two values.
pub const TEMP: u32 = 5000;
pub const TINT: i32 = 10;
/// Robertson: mired, u, v, slope of the isotemperature line (table from the DNG specification).
const ISO: [[f64; 4]; 31] = [
    [0.0, 0.18006, 0.26352, -0.24341], [10.0, 0.18066, 0.26589, -0.25479], [20.0, 0.18133, 0.26846, -0.26876], [30.0, 0.18208, 0.27119, -0.28539],
    [40.0, 0.18293, 0.27407, -0.30470], [50.0, 0.18388, 0.27709, -0.32675], [60.0, 0.18494, 0.28021, -0.35156], [70.0, 0.18611, 0.28342, -0.37915],
    [80.0, 0.18740, 0.28668, -0.40955], [90.0, 0.18880, 0.28997, -0.44278], [100.0, 0.19032, 0.29326, -0.47888], [125.0, 0.19462, 0.30141, -0.58204],
    [150.0, 0.19962, 0.30921, -0.70471], [175.0, 0.20525, 0.31647, -0.84901], [200.0, 0.21142, 0.32312, -1.0182], [225.0, 0.21807, 0.32909, -1.2168],
    [250.0, 0.22511, 0.33439, -1.4512], [275.0, 0.23247, 0.33904, -1.7298], [300.0, 0.24010, 0.34308, -2.0637], [325.0, 0.24702, 0.34655, -2.4681],
    [350.0, 0.25591, 0.34951, -2.9641], [375.0, 0.26400, 0.35200, -3.5814], [400.0, 0.27218, 0.35407, -4.3633], [425.0, 0.28039, 0.35577, -5.3762],
    [450.0, 0.28863, 0.35714, -6.7262], [475.0, 0.29685, 0.35823, -8.5955], [500.0, 0.30505, 0.35907, -11.324], [525.0, 0.31320, 0.35968, -15.628],
    [550.0, 0.32129, 0.36011, -23.325], [575.0, 0.32931, 0.36038, -40.770], [600.0, 0.33724, 0.36051, -116.45],
];
fn unit(t: f64) -> [f64; 2] {
    let l = (1.0 + t * t).sqrt();
    [1.0 / l, t / l]
}
/// XYZ (Y = 1) for a temperature and tint.
pub fn white_xyz(temp: f64, tint: f64) -> V3 {
    let m = (1e6 / temp).clamp(0.0, 600.0);
    let i = ISO.iter().skip(1).position(|r| m <= r[0]).unwrap_or(29);
    let (a, b) = (ISO[i], ISO[i + 1]);
    let f = (b[0] - m) / (b[0] - a[0]);
    let (p, q) = (unit(a[3]), unit(b[3]));
    let d = [p[0] * f + q[0] * (1.0 - f), p[1] * f + q[1] * (1.0 - f)];
    let l = d[0].hypot(d[1]);
    let o = tint / -3000.0;
    let (u, v) = (a[1] * f + b[1] * (1.0 - f) + d[0] / l * o, a[2] * f + b[2] * (1.0 - f) + d[1] / l * o);
    let k = u - 4.0 * v + 2.0;
    let (x, y) = (1.5 * u / k, v / k);
    [x / y, 1.0, (1.0 - x - y) / y]
}
/// Inverse of `white_xyz`.
pub fn temp_tint(w: V3) -> (f64, f64) {
    let n: f64 = w.iter().sum();
    let (x, y) = (w[0] / n, w[1] / n);
    let k = 1.5 - x + 6.0 * y;
    let (u, v) = (2.0 * x / k, 3.0 * y / k);
    let (mut ld, mut last) = (0.0, [0.0; 2]);
    for i in 1..ISO.len() {
        let d = unit(ISO[i][3]);
        let dt = -(u - ISO[i][1]) * d[1] + (v - ISO[i][2]) * d[0];
        if dt <= 0.0 || i == ISO.len() - 1 {
            let dt = -dt.min(0.0);
            let f = if i == 1 { 0.0 } else { dt / (ld + dt) };
            let e = |c: usize| ISO[i - 1][c] * f + ISO[i][c] * (1.0 - f);
            let g = [last[0] * f + d[0] * (1.0 - f), last[1] * f + d[1] * (1.0 - f)];
            let l = g[0].hypot(g[1]);
            return (1e6 / e(0).max(1.0), ((u - e(1)) * g[0] / l + (v - e(2)) * g[1] / l) * -3000.0);
        }
        (ld, last) = (dt, d);
    }
    (5000.0, 0.0)
}
/// XYZ -> camera at temperature `t`, interpolated in mired between the two calibration illuminants.
fn camera_matrix(c: &craft_raw::ColorData, t: f64) -> Option<M3> {
    let (a, b) = (c.color_matrix[0]?, c.color_matrix[1].or(c.color_matrix[0])?);
    let kelvin = |i: u16| match i { 17 | 3 => 2856.0, 20 => 5503.0, 23 => 5003.0, 22 => 7504.0, _ => 6504.0f64 };
    let (ta, tb) = (1.0 / kelvin(c.illuminant[0]), 1.0 / kelvin(c.illuminant[1]));
    let g = if (ta - tb).abs() < 1e-9 { 1.0 } else { ((1.0 / t - tb) / (ta - tb)).clamp(0.0, 1.0) };
    Some(std::array::from_fn(|i| std::array::from_fn(|k| a[i][k] * g + b[i][k] * (1.0 - g))))
}
/// Camera RGB (G = 1) of a neutral surface at this white balance.
pub fn neutral_at(c: &craft_raw::ColorData, temp: f64, tint: f64) -> Option<V3> {
    let n = mv(&camera_matrix(c, temp)?, white_xyz(temp, tint));
    Some(n.map(|v| v / n[1]))
}
/// White balance entered by hand: the colors of the standard profile, neutral at this temperature and tint.
pub fn by_hand(standard: &[u8], camera: &str, wb: (u32, i32)) -> Option<Correction> {
    let c = craft_raw::dcp::parse_dcp(standard).ok()?.color;
    let (t, tint) = (f64::from(wb.0), f64::from(wb.1));
    let neutral = neutral_at(&c, t, tint)?;
    // camera -> XYZ, white of this light moved to D50
    let w = white_xyz(t, tint);
    let to = mm(&diag(std::array::from_fn(|i| D50[i] / w[i])), &inv(&camera_matrix(&c, t)?)?);
    Some(Correction { camera: camera.into(), matrix: mm(&inv(&RGB_XYZ)?, &to), neutral, wb: Some(wb), ..Default::default() })
}
/// Temperature and tint at which `neutral` becomes neutral with the matrices of the standard profile.
pub fn white_balance(standard: &[u8], neutral: V3) -> Option<(u32, i32)> {
    let c = craft_raw::dcp::parse_dcp(standard).ok()?.color;
    let (mut t, mut tint) = (5000.0, 0.0);
    for _ in 0..40 {
        (t, tint) = temp_tint(mv(&inv(&camera_matrix(&c, t)?)?, neutral));
        t = t.clamp(2000.0, 50000.0);
    }
    let (k, i) = (t.round(), tint.round());
    // outside the slider range or not matched: fall back to the profile that carries the white balance
    let n = neutral_at(&c, k, i)?;
    ((-150.0..=150.0).contains(&i) && (0..3).all(|j| (n[j] / (neutral[j] / neutral[1]) - 1.0).abs() < 0.01)).then_some((k as u32, i as i32))
}
fn white() -> V3 {
    white_xyz(f64::from(TEMP), f64::from(TINT))
}
pub fn dcp(c: &Correction, name: &str, camera_model: &str, linear: bool, standard: Option<&[u8]>) -> Result<Vec<u8>, String> {
    let g = mv(&c.matrix, c.neutral)[1];
    let mut fm = mm(&mm(&RGB_XYZ, &c.matrix), &diag(c.neutral));
    fm.iter_mut().flatten().for_each(|v| *v /= g);
    // row sums must be exactly D50, otherwise Lightroom tints white
    for i in 0..3 {
        let s: f64 = fm[i].iter().sum();
        fm[i].iter_mut().for_each(|v| *v *= D50[i] / s);
    }
    let w = white();
    let mut cm = mm(&mm(&diag(c.neutral), &inv(&fm).ok_or("The matrix cannot be inverted")?), &diag(std::array::from_fn(|i| D50[i] / w[i])));
    let top = mv(&cm, D50).into_iter().fold(0.0, f64::max);
    cm.iter_mut().flatten().for_each(|v| *v /= top);
    let mut color = craft_raw::ColorData::default();
    color.illuminant = [23, 0];
    color.color_matrix = [Some(cm), None];
    color.forward_matrix = [Some(fm), None];
    // matrices of the standard profile: temperature and tint then mean the same as in any other profile
    if let (Some(b), true) = (standard, c.wb.is_some()) {
        let p = craft_raw::dcp::parse_dcp(b).map_err(|e| e.to_string())?.color;
        (color.illuminant, color.color_matrix, color.forward_matrix) = (p.illuminant, p.color_matrix, p.color_matrix.map(|m| m.map(|_| fm)));
    }
    if linear {
        color.profile.tone_curve = Some(craft_raw::profile::ToneCurve { points: vec![[0.0, 0.0], [1.0, 1.0]] });
    }
    craft_raw::dcp::write_dcp(&craft_raw::dcp::DcpProfile { name: name.into(), camera_model: camera_model.into(), color }).map_err(|e| e.to_string()).map(|b| dcp_layout(&b))
}
/// Lays the file out like Adobe's own profiles: directory at byte 8, then the data, plus signature,
/// copy permission and author. With the directory at the end, Lightroom records no camera model.
fn dcp_layout(b: &[u8]) -> Vec<u8> {
    let u16_at = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
    let u32_at = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    let ifd = u32_at(4) as usize;
    let mut tags: std::collections::BTreeMap<u16, (u16, u32, Vec<u8>)> = Default::default();
    for e in (0..u16_at(ifd) as usize).map(|i| ifd + 2 + 12 * i) {
        let (ty, n) = (u16_at(e + 2), u32_at(e + 4));
        let len = n as usize * match ty { 3 | 8 => 2, 4 | 9 | 11 => 4, 5 | 10 | 12 => 8, _ => 1 };
        let at = if len <= 4 { e + 8 } else { u32_at(e + 8) as usize };
        tags.insert(u16_at(e), (ty, n, b[at..at + len].to_vec()));
    }
    for (t, v) in [(50932, "com.adobe\0"), (50942, "Farbtreu\0")] {
        tags.insert(t, (2, v.len() as u32, v.into()));
    }
    tags.insert(50941, (4, 1, vec![0; 4]));
    let mut out = b[..4].to_vec();
    out.extend(8u32.to_le_bytes());
    out.extend((tags.len() as u16).to_le_bytes());
    let (start, mut data) = (8 + 2 + 12 * tags.len() + 4, vec![]);
    for (t, (ty, n, mut v)) in tags {
        out.extend(t.to_le_bytes());
        out.extend(ty.to_le_bytes());
        out.extend(n.to_le_bytes());
        if v.len() <= 4 {
            v.resize(4, 0);
            out.extend(v);
        } else {
            out.extend(((start + data.len()) as u32).to_le_bytes());
            data.extend(v);
            data.resize(data.len().next_multiple_of(2), 0);
        }
    }
    out.extend([0; 4]);
    out.extend(data);
    out
}
/// Converts an older Farbtreu profile to the layout of `dcp_layout`. None: already current.
pub fn dcp_renew(b: &[u8]) -> Option<Vec<u8>> {
    let ok = b.len() > 12 && b.starts_with(b"IIRC") && b[4..8] != 8u32.to_le_bytes() && craft_raw::dcp::parse_dcp(b).is_ok();
    ok.then(|| dcp_layout(b))
}
/// Standard profile of the camera with a linear tone curve.
pub fn dcp_standard_linear(name: &str, standard: &[u8]) -> Result<Vec<u8>, String> {
    let mut p = craft_raw::dcp::parse_dcp(standard).map_err(|e| e.to_string())?;
    p.color.profile.tone_curve = Some(craft_raw::profile::ToneCurve { points: vec![[0.0, 0.0], [1.0, 1.0]] });
    p.name = name.into();
    craft_raw::dcp::write_dcp(&p).map_err(|e| e.to_string()).map(|b| dcp_layout(&b))
}
