//! Fotos einlesen, Szenen bilden, Korrekturen als Lightroom-Vorgaben ablegen, Dateien übertragen.
use crate::chart::{Chart, home};
use crate::core::*;
use craft_metadata::{Orientation, extract};
use std::fs;
use std::path::{Path, PathBuf};

pub const RAW_EXT: [&str; 9] = ["nef", "nrw", "dng", "arw", "cr2", "cr3", "raf", "orf", "rw2"];

#[derive(Clone)]
pub struct Img {
    pub w: usize,
    pub h: usize,
    pub rgb: Vec<u8>,
}
#[derive(Clone)]
pub struct Photo {
    pub path: PathBuf,
    /// Sekunden, Kamerauhr
    pub time: Option<i64>,
    pub model: String,
    pub info: String,
    pub thumb: Option<Img>,
    /// Seriennummer des Charts auf dem Bild
    pub chart: Option<u32>,
    /// Lichtwert aus Blende, Zeit und ISO: wie hell die Szene war
    pub ev: Option<f64>,
    /// Lichtfarbe laut Kamera: log2 des Verhältnisses der Verstärkung von Blau zu Rot, größer ist wärmer
    pub warm: Option<f64>,
    /// Weißabgleich der Kamera als Farbtemperatur und Tönung
    pub kelvin: Option<(u32, i32)>,
    pub error: Option<String>,
}
pub fn is_raw(p: &Path) -> bool {
    p.extension().is_some_and(|e| RAW_EXT.contains(&e.to_string_lossy().to_lowercase().as_str()))
}
/// RAW-Dateien eines Ordners samt Unterordnern (Speicherkarte: DCIM/100NIKON usw.).
pub fn list(dir: &Path) -> Vec<PathBuf> {
    let (mut out, mut todo) = (vec![], vec![(dir.to_path_buf(), 0)]);
    while let Some((d, n)) = todo.pop() {
        for e in fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() && n < 4 {
                todo.push((p, n + 1));
            } else if is_raw(&p) {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}
/// Eingelegte Speicherkarte: Wechseldatenträger mit einem Ordner DCIM, wie ihn Kameras anlegen.
#[cfg(windows)]
pub fn memory_card() -> Option<PathBuf> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetDriveTypeW(root: *const u16) -> u32;
    }
    const REMOVABLE: u32 = 2;
    ('A'..='Z').find_map(|c| {
        let root = format!("{c}:\\");
        let w: Vec<u16> = root.encode_utf16().chain([0]).collect();
        // SAFETY: nullterminierte Zeichenkette, die den Aufruf überlebt
        let removable = unsafe { GetDriveTypeW(w.as_ptr()) } == REMOVABLE;
        Some(PathBuf::from(root)).filter(|p| removable && p.join("DCIM").is_dir())
    })
}
#[cfg(not(windows))]
pub fn memory_card() -> Option<PathBuf> {
    let user = std::env::var("USER").unwrap_or_default();
    ["/Volumes".to_string(), format!("/media/{user}"), format!("/run/media/{user}")]
        .iter()
        .flat_map(|d| fs::read_dir(d).into_iter().flatten().flatten())
        .map(|e| e.path())
        .find(|p| p.join("DCIM").is_dir())
}

fn decode_preview(b: &[u8], edge: u32) -> Option<image::DynamicImage> {
    let j = craft_raw::embedded_preview_covering(b, edge)?;
    image::load_from_memory(&j).ok()
}
/// Exif-Orientierung anwenden.
fn upright(im: image::DynamicImage, o: u16) -> image::DynamicImage {
    match o {
        2 => im.fliph(),
        3 => im.rotate180(),
        4 => im.flipv(),
        5 => im.rotate90().fliph(),
        6 => im.rotate90(),
        7 => im.rotate270().fliph(),
        8 => im.rotate270(),
        _ => im,
    }
}
fn to_img(im: image::DynamicImage, edge: u32) -> Img {
    let im = im.thumbnail(edge, edge).to_rgb8();
    Img { w: im.width() as usize, h: im.height() as usize, rgb: im.into_raw() }
}
/// Standardprofil der Kamera, je Modell nur einmal gelesen.
fn standard(model: &str) -> Option<std::sync::Arc<Vec<u8>>> {
    type Cache = std::collections::HashMap<String, Option<std::sync::Arc<Vec<u8>>>>;
    static SEEN: std::sync::Mutex<Option<Cache>> = std::sync::Mutex::new(None);
    let mut c = SEEN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    c.get_or_insert_default().entry(model.into()).or_insert_with(|| adobe_profile(model).and_then(|p| fs::read(p).ok()).map(std::sync::Arc::new)).clone()
}
pub fn scan(path: &Path) -> Photo {
    let mut p = Photo { path: path.into(), time: None, model: String::new(), info: String::new(), thumb: None, chart: None, ev: None, warm: None, kelvin: None, error: None };
    let b = match fs::read(path) {
        Ok(b) => b,
        Err(e) => {
            p.error = Some(e.to_string());
            return p;
        }
    };
    let m = extract(&b);
    p.time = m.capture_time.map(|t| t.unix_seconds() + i64::from(t.offset_minutes.unwrap_or(0)) * 60);
    p.model = m.model.clone().unwrap_or_default();
    p.info = [m.exposure_display().map(|s| format!("{s} s")), m.f_number.map(|f| format!("f/{}", (f * 10.0).round() / 10.0)), m.iso.map(|i| format!("ISO {i}"))].into_iter().flatten().collect::<Vec<_>>().join("  ");
    p.ev = match (m.f_number, m.exposure_time, m.iso) {
        (Some(f), Some(t), Some(i)) if f > 0.0 && t > 0.0 && i > 0 => Some((f * f / t * 100.0 / f64::from(i)).log2()),
        _ => None,
    };
    if let Some(w) = craft_raw::probe_info(&b).ok().and_then(|r| r.wb_multipliers).filter(|w| w.iter().all(|v| *v > 0.0)) {
        let w = w.map(f64::from);
        p.warm = Some((w[2] / w[0]).log2());
        p.kelvin = standard(&p.model).and_then(|s| white_balance(&s, [w[1] / w[0], 1.0, w[1] / w[2]]));
    }
    match decode_preview(&b, 1600) {
        Some(im) => {
            // Kleine Charts sind nur in der grossen Vorschau lesbar (Marker ab etwa 25 px bei 3000 px Breite)
            p.chart = scan_chart(&im).or_else(|| {
                let big = decode_preview(&b, 6000).filter(|l| l.width() > im.width() * 3 / 2)?;
                let k = (big.width().max(big.height()) / 3000).max(1);
                scan_chart(&if k > 1 { big.thumbnail(big.width() / k, big.height() / k) } else { big })
            });
            p.thumb = Some(to_img(upright(im, m.orientation.map_or(1, Orientation::to_exif)), 320));
        }
        None => p.error = Some("Keine Vorschau in der Datei".into()),
    }
    p
}

/// Charts in der Vorschau suchen. Liegen beide im Bild, zählt der Passport (Herstellerwerte).
fn scan_chart(im: &image::DynamicImage) -> Option<u32> {
    let c = im.to_rgb8();
    let lin: Vec<f32> = (0..256).map(|v| { let v = v as f32 / 255.0; if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } }).collect();
    let half = Half { w: c.width() as usize, h: c.height() as usize, px: c.pixels().map(|p| p.0.map(|v| lin[v as usize])).collect(), orient: 1, model: String::new() };
    let g = im.to_luma8();
    find_passport(&half).or_else(|| find_chart(&Gray { w: half.w, h: half.h, px: g.into_raw() })).map(|f| f.serial)
}

/// Volle Auswertung des Chartfotos aus den RAW-Daten.
/// `want`: dieses Chart nehmen, falls mehrere auf dem Foto liegen. Sonst das neueste geeichte.
pub fn solve_chart(path: &Path, charts: &[Chart], want: Option<u32>) -> Result<Correction, String> {
    let half = load(path)?;
    let own = find_charts(&Gray::from_half(&half));
    let seen: Vec<u32> = own.iter().map(|f| f.serial).collect();
    let f = find_passport(&half).or_else(|| pick(own, charts, want)).ok_or(NOT_FOUND)?;
    let chart = charts.iter().find(|c| c.serial == f.serial).ok_or(format!("Keine Eichdaten für Chart {}", crate::chart::label(f.serial)))?;
    let mut c = correction(&measure(&half, &f)?, chart, &half.model)?;
    c.sheet = Some(std::sync::Arc::new(sheet(&half, &f, &c)));
    c.seen = seen;
    let std = adobe_profile(&c.camera).and_then(|p| fs::read(p).ok());
    c.wb = std.as_ref().and_then(|b| white_balance(b, c.neutral));
    c.pick = chart.neutral_field().and_then(|(i, _)| {
        let (p, n) = (&chart.patches[i], c.neutral);
        let g = chart.gray.get(&p.id)?;
        Some((format!("{} {}", p.id, crate::chart::nice(&p.name)), white_balance(std.as_ref()?, [n[0] * g[0], n[1], n[2] * g[1]])?))
    });
    Ok(c)
}
fn pick(found: Vec<Found>, charts: &[Chart], want: Option<u32>) -> Option<Found> {
    let gauged = |s: u32| charts.iter().any(|c| c.serial == s && !c.gray.is_empty());
    found.into_iter().max_by_key(|f| (Some(f.serial) == want, gauged(f.serial), f.serial))
}
const NOT_FOUND: &str = "Chart im RAW nicht gefunden (näher heran, nicht verdecken)";
fn load(path: &Path) -> Result<Half, String> {
    load_half(&fs::read(path).map_err(|e| e.to_string())?)
}
/// Misst einen eigenen Druck am Passport, der im selben Foto daneben liegt. Farbton und Sättigung kommen aus der
/// Messung, das Helligkeitsniveau aus der bisherigen Referenz (das Licht ist nie überall gleich hell).
pub fn remeasure(path: &Path, charts: &[Chart]) -> Result<Chart, String> {
    let b = load(path)?;
    let p = find_passport(&b).ok_or("Passport nicht gefunden")?;
    let f = find_chart(&Gray::from_half(&b)).ok_or("Eigenes Chart nicht gefunden: beide müssen im selben Foto liegen")?;
    let k = correction(&measure(&b, &p)?, &crate::chart::passport(), &b.model)?;
    let m = measure(&b, &f)?;
    let c = charts.iter().find(|c| c.serial == f.serial).cloned().ok_or("Keine Eichdaten für dieses Chart")?;
    absorb(c, &m, &k)
}
/// Übernimmt die mit `k` gemessenen Farben und die Graufeld-Eichung in das Chart.
fn absorb(mut c: Chart, m: &Measured, k: &Correction) -> Result<Chart, String> {
    if m.ok.iter().any(|o| !o) {
        return Err("Chart ist überbelichtet, bitte knapper belichten".into());
    }
    let xyz: Vec<V3> = m.cam.iter().map(|v| mv(&RGB_XYZ, mv(&k.matrix, *v))).collect();
    let mut r: Vec<f64> = xyz.iter().zip(&c.patches).map(|(x, p)| lab_xyz(p.lab)[1] / x[1]).collect();
    r.sort_by(f64::total_cmp);
    let s = (r[11] + r[12]) / 2.0;
    for (x, p) in xyz.iter().zip(&mut c.patches) {
        p.lab = xyz_lab(x.map(|v| v * s)).map(|v| (v * 100.0).round() / 100.0);
    }
    c.gray = (18..23).map(|i| (c.patches[i].id.clone(), [m.cam[i][0] / m.cam[i][1] / k.neutral[0], m.cam[i][2] / m.cam[i][1] / k.neutral[2]].map(|v| (v * 1e4).round() / 1e4))).collect();
    c.reference = format!("Am ColorChecker Passport gemessen, {}", crate::chart::today());
    Ok(c)
}
/// Eicht die Graufelder an einer neutralen Fläche. `u`, `v`: Lage im aufrechten Bild, 0..1.
pub fn calibrate(path: &Path, u: f64, v: f64, charts: &[Chart], serial: u32) -> Result<Chart, String> {
    let b = load(path)?;
    // genau das gewählte Chart eichen, nie stillschweigend ein anderes
    let f = find_charts(&Gray::from_half(&b)).into_iter().find(|f| f.serial == serial).ok_or(NOT_FOUND)?;
    let (x, y) = match b.orient {
        2 => (1.0 - u, v),
        3 => (1.0 - u, 1.0 - v),
        4 => (u, 1.0 - v),
        5 => (v, u),
        6 => (v, 1.0 - u),
        7 => (1.0 - v, 1.0 - u),
        8 => (1.0 - v, u),
        _ => (u, v),
    };
    let p = sample_spot(&b, (x * b.w as f64) as usize, (y * b.h as f64) as usize, 24); // rund 50 px breit: mittelt die Falten im Band
    if p[1] < 0.05 || p.iter().any(|c| *c > 0.95) {
        return Err("Der gewählte Fleck ist zu dunkel oder überbelichtet".into());
    }
    let m = measure(&b, &f)?;
    let mut c = charts.iter().find(|c| c.serial == f.serial).cloned().ok_or("Keine Eichdaten für dieses Chart")?;
    c.gray.clear();
    // D6 (Grau 20) bleibt weg: Streulicht verfaelscht dunkle Felder
    for i in 18..23 {
        if m.ok[i] {
            let e = [m.cam[i][0] / m.cam[i][1] / (p[0] / p[1]), m.cam[i][2] / m.cam[i][1] / (p[2] / p[1])];
            if e.iter().any(|v| !(0.8..1.25).contains(v)) {
                return Err("Der gewählte Fleck ist nicht neutral. Bitte mitten auf das Neutralgrau klicken".into());
            }
            c.gray.insert(c.patches[i].id.clone(), e.map(|v| (v * 1e4).round() / 1e4));
        }
    }
    if c.gray.len() < 3 {
        return Err("Zu viele Graufelder überbelichtet".into());
    }
    // Farbton der Graufelder ist damit gemessen: Grundlage für den nächsten korrigierten Druck
    let k = correction(&m, &c, &b.model)?;
    for i in 18..24 {
        let l = xyz_lab(mv(&RGB_XYZ, mv(&k.matrix, m.cam[i])));
        c.patches[i].lab = [c.patches[i].lab[0], (l[1] * 100.0).round() / 100.0, (l[2] * 100.0).round() / 100.0];
    }
    if !c.reference.contains("PTFE") && !c.reference.contains("Neutralgrau") {
        c.reference += ", Graufelder am Neutralgrau gemessen";
    }
    Ok(c)
}

const LUMA: V3 = [0.2126, 0.7152, 0.0722];
fn linear(v: u8) -> f64 {
    let v = f64::from(v) / 255.0;
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}
fn luma(p: V3) -> f64 {
    p.iter().zip(LUMA).map(|(v, w)| v * w).sum()
}
/// Farbänderung Kamerabild -> korrigiertes RAW als 3x3-Matrix, aus Mittelwerten grober Kacheln.
/// Jede Kachel ist auf Helligkeit 1 gebracht: Belichtung und Kontrastkurve gehen nicht ein.
fn color_change(j: &image::RgbImage, h: &Half, c: &Correction) -> Option<M3> {
    let (nx, ny) = (36usize, 24usize);
    let (jw, jh) = (j.width() as usize, j.height() as usize);
    let top = c.neutral.iter().fold(0f64, |a, b| a.max(*b));
    let mut pairs: Vec<(V3, V3)> = vec![];
    for ty in 0..ny {
        for tx in 0..nx {
            let (mut a, mut b, mut n, mut m, mut hot) = ([0f64; 3], [0f64; 3], 0.0, 0.0, 0.0);
            for y in (ty * jh / ny..(ty + 1) * jh / ny).step_by(2) {
                for x in (tx * jw / nx..(tx + 1) * jw / nx).step_by(2) {
                    let p = j.get_pixel(x as u32, y as u32).0;
                    hot += f64::from(u8::from(p.iter().any(|v| *v > 250)));
                    (0..3).for_each(|i| a[i] += linear(p[i]));
                    n += 1.0;
                }
            }
            for y in (ty * h.h / ny..(ty + 1) * h.h / ny).step_by(4) {
                for x in (tx * h.w / nx..(tx + 1) * h.w / nx).step_by(4) {
                    let v = h.px[y * h.w + x];
                    (0..3).for_each(|i| b[i] += f64::from(v[i]).min(c.neutral[i] / top));
                    m += 1.0;
                }
            }
            let (a, b) = (a.map(|v| v / n), mv(&c.matrix, b.map(|v| v / m)));
            let (ya, yb) = (luma(a), luma(b));
            if hot / n < 0.02 && ya > 0.004 && yb > 1e-5 {
                pairs.push((a.map(|v| v / ya), b.map(|v| v / yb)));
            }
        }
    }
    if pairs.len() < 20 {
        return None;
    }
    // Start: reiner Weissabgleich (Median je Kanal). Dorthin zieht die Regularisierung bei farbarmen Motiven.
    let t0: V3 = std::array::from_fn(|i| {
        let mut r: Vec<f64> = pairs.iter().map(|(a, b)| b[i] / a[i].max(1e-3)).collect();
        r.sort_by(f64::total_cmp);
        r[r.len() / 2]
    });
    let mut t = diag(t0);
    for _ in 0..6 {
        let w: Vec<f64> = pairs.iter().map(|(a, b)| { let q = mv(&t, *a); 1.0 / (0.03 + (0..3).map(|i| (q[i] - b[i]).abs()).sum::<f64>()) }).collect();
        let lam = 0.004 * w.iter().sum::<f64>();
        let mut nt = t;
        for (i, row) in nt.iter_mut().enumerate() {
            let mut a = vec![vec![0f64; 3]; 3];
            let mut y = vec![0f64; 3];
            for ((p, q), w) in pairs.iter().zip(&w) {
                for k in 0..3 {
                    (0..3).for_each(|l| a[k][l] += w * p[k] * p[l]);
                    y[k] += w * p[k] * q[i];
                }
            }
            for k in 0..3 {
                a[k][k] += lam;
                y[k] += lam * if k == i { t0[i] } else { 0.0 };
            }
            let v = solve(a, y)?;
            row.copy_from_slice(&v);
        }
        t = nt;
    }
    Some(t)
}
/// Ändert nur die Farbe. Helligkeit und Lage jedes Bildpunkts bleiben.
fn recolor(im: &mut image::RgbImage, t: &M3) {
    use rayon::prelude::*;
    im.par_chunks_mut(3).for_each(|p| {
        let v = [linear(p[0]), linear(p[1]), linear(p[2])];
        let y = luma(v);
        let mut q = mv(t, v).map(|x| x.max(0.0));
        let yq = luma(q);
        if yq <= 1e-9 {
            return;
        }
        q = q.map(|x| x * y / yq);
        // fast ausgefressenes Weiss hat im JPEG keine verlässliche Farbe mehr: neutral lassen statt einfärben
        let (top, low) = (p.iter().max().copied().unwrap_or(0), p.iter().min().copied().unwrap_or(0));
        let k = ((f64::from(top) - 225.0) / 25.0).clamp(0.0, 1.0) * ((f64::from(low) - 185.0) / 30.0).clamp(0.0, 1.0);
        q = q.map(|x| x + (y - x) * k);
        // ausserhalb des Bildschirmumfangs: Sättigung zurücknehmen statt Helligkeit ändern
        let hi = q.iter().fold(0f64, |a, b| a.max(*b));
        if hi > 1.0 {
            let k = (1.0 - y) / (hi - y);
            q = q.map(|x| y + (x - y) * k);
        }
        (0..3).for_each(|i| p[i] = (encode(q[i]) * 255.0 + 0.5) as u8);
    });
}
/// Tonwerte je Foto: Belichtung in Blenden und Schwarzpunkt, wie auf den Reglern.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Tone {
    pub ev: f64,
    pub lights: i32,
    pub blacks: i32,
}
/// Lineares Licht (1 = Sättigung), auf das die hellsten 5 % gezogen werden. Am 25.12.2026 an der adaptiven Automatik des
/// Raw-Programms gemessen: Sie hebt ein Zimmer mit Fenster um 1,6 Blenden, genau das ergibt dieser Wert.
const WHITE_GOAL: f64 = 0.38;
/// mehr hebt nur noch Rauschen und macht aus Nacht Tag
const MAX_EV: f64 = 2.5;
/// Reglerwert für Schwarz, der die Stufe `low` (0..1, sRGB) nach 0 bringt. An Grauverläufen gemessen: Bei -50 liegt der
/// Schwarzpunkt bei etwa 0,055. Weiter geht es nicht, sonst verlieren dunkle Stoffe und Nebel ihre Zeichnung.
fn blacks_for(low: f64) -> i32 {
    -((50.0 * low / BLACK_CAP).round() as i32).clamp(0, 50)
}
const BLACK_CAP: f64 = 0.055;
fn percentile(mut v: Vec<f32>, p: f64) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    let k = ((v.len() - 1) as f64 * p) as usize;
    f64::from(*v.select_nth_unstable_by(k, f32::total_cmp).1)
}
/// Erst Weiß, dann Schwarz: Belichtung, bis die hellsten 5 % hell sind, danach das dunkelste 1 % auf Schwarz.
/// Aus dem RAW gerechnet und an der Helligkeit gemessen, nicht am stärksten Farbkanal: Bei Lampenlicht würde sonst
/// ein kühles Fenster die Belichtung begrenzen. Was darüber hinausgeht, fangen die Lichter ab. Dunkler wird nie gemacht.
pub fn auto_tone(h: &Half, neutral: V3) -> Tone {
    let n = neutral.map(|v| v as f32);
    let px: Vec<[f32; 3]> = h.px.iter().step_by(23).map(|p| [0, 1, 2].map(|i| (p[i] / n[i]).clamp(0.0, 1.0))).collect();
    let y: Vec<f32> = px.iter().map(|p| 0.25 * p[0] + 0.65 * p[1] + 0.1 * p[2]).collect();
    let ev = ((WHITE_GOAL / percentile(y.clone(), 0.95).max(1e-4)).log2().clamp(0.0, MAX_EV) * 20.0).round() / 20.0;
    let top = percentile(px.iter().map(|p| p[0].max(p[1]).max(p[2])).collect(), 0.995) * ev.exp2();
    Tone { ev, lights: -((40.0 * top.max(1.0).log2()).round() as i32).clamp(0, 60), blacks: blacks_for(encode(base_curve(percentile(y, 0.01) * ev.exp2()))) }
}
/// Grundkurve der Raw-Entwicklung bei Belichtung 0, gemessen an fertig gerechneten Vorschauen und Kamerabildern der Z5 II.
/// Oberhalb von 0,25 fortgesetzt.
fn base_curve(x: f64) -> f64 {
    const AT: [(f64, f64); 14] = [(0.0, 0.0), (0.002, 0.002), (0.004, 0.0046), (0.008, 0.011), (0.016, 0.0345), (0.03, 0.08), (0.06, 0.165), (0.1, 0.295), (0.15, 0.41), (0.25, 0.6), (0.4, 0.78), (0.55, 0.89), (0.75, 0.965), (1.0, 1.0)];
    let x = x.clamp(0.0, 1.0);
    let i = AT.windows(2).position(|w| x <= w[1].0).unwrap_or(AT.len() - 2);
    AT[i].1 + (AT[i + 1].1 - AT[i].1) * (x - AT[i].0) / (AT[i + 1].0 - AT[i].0)
}
fn base_curve_inverse(y: f64) -> f64 {
    let (mut a, mut b) = (0.0, 1.0);
    for _ in 0..24 {
        let m = (a + b) / 2.0;
        if base_curve(m) < y { a = m } else { b = m }
    }
    (a + b) / 2.0
}
/// Weichzeichnen mit drei Kastenfiltern, Ränder fortgesetzt.
fn blur(v: &[f32], w: usize, h: usize, rad: usize) -> Vec<f32> {
    use rayon::prelude::*;
    // eine Richtung filtern und dabei Zeilen und Spalten tauschen
    let pass = |v: &[f32], w: usize, h: usize| {
        let mut rows = vec![0f32; w * h];
        rows.par_chunks_mut(w).zip(v.par_chunks(w)).for_each(|(o, i)| {
            let at = |x: isize| i[x.clamp(0, w as isize - 1) as usize];
            let r = rad as isize;
            let mut sum: f32 = (-r..=r).map(at).sum();
            for x in 0..w as isize {
                o[x as usize] = sum / (2 * r + 1) as f32;
                sum += at(x + r + 1) - at(x - r);
            }
        });
        let mut out = vec![0f32; w * h];
        out.par_chunks_mut(h).enumerate().for_each(|(x, c)| (0..h).for_each(|y| c[y] = rows[y * w + x]));
        out
    };
    let mut v = v.to_vec();
    for _ in 0..3 {
        v = pass(&pass(&v, w, h), h, w);
    }
    v
}
/// Vorschaubild in Anzeigegröße. Mit `look` samt Feinschliff: Weiß- und Schwarzpunkt, Kontrast, Schärfe.
/// Angenähert an die Regler gleichen Namens, geändert wird nur die Helligkeit, nicht der Farbton.
pub fn display(im: &Img, w: usize, h: usize, look: Option<(Steps, Option<Tone>)>) -> Img {
    use rayon::prelude::*;
    let (w, h) = (w.clamp(1, im.w), h.clamp(1, im.h));
    let Some(b) = image::RgbImage::from_raw(im.w as u32, im.h as u32, im.rgb.clone()) else { return Img { w: im.w, h: im.h, rgb: im.rgb.clone() } };
    let mut o = image::imageops::resize(&b, w as u32, h as u32, image::imageops::FilterType::Lanczos3);
    let Some((s, tone)) = look.filter(|s| s.0.finish) else { return Img { w, h, rgb: o.into_raw() } };
    let mut y: Vec<f32> = o.par_chunks(3).map(|p| encode(luma([linear(p[0]), linear(p[1]), linear(p[2])])) as f32).collect();
    let back = |v: f64| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
    if let Some(t) = tone.filter(|_| s.auto) {
        // Das Kamerabild hat schon eine Kurve: zurückrechnen, belichten, Lichter abfangen, Kurve wieder anwenden
        if t.ev > 0.0 {
            let (gain, soft) = (t.ev.exp2(), f64::from(-t.lights) / 60.0);
            let lights = |x: f64| if x > 0.5 { x + (0.5 + 0.5 * (1.0 - (1.0 - 2.0 * x).exp()) - x) * soft } else { x };
            let lut: Vec<f32> = (0..=1024).map(|i| encode(base_curve(lights(base_curve_inverse(back(f64::from(i) / 1024.0)) * gain))) as f32).collect();
            y.par_iter_mut().for_each(|v| {
                let x = *v * 1024.0;
                let i = (x as usize).min(1023);
                *v = lut[i] + (lut[i + 1] - lut[i]) * (x - i as f32);
            });
        }
        let b = if t.blacks < 0 { percentile(y.clone(), 0.01).min(BLACK_CAP) as f32 } else { 0.0 };
        y.par_iter_mut().for_each(|v| *v = ((*v - b) / (1.0 - b)).max(0.0));
    }
    let mid = (y.iter().sum::<f32>() / y.len() as f32).clamp(0.2, 0.7);
    let g = 1.0 + s.contrast as f32 * 0.006;
    let curve = |v: f32| if v < mid { mid * (v / mid).max(0.0).powf(g) } else { 1.0 - (1.0 - mid) * ((1.0 - v) / (1.0 - mid)).max(0.0).powf(g) };
    let fine = blur(&y, w, h, 1);
    let sh = s.sharp as f32 * 0.005;
    let new: Vec<f32> = (0..y.len())
        .map(|i| {
            // Schärfe erst ab einer Kante, damit Rauschen ruhig bleibt
            let e = y[i] - fine[i];
            let e = e * (e.abs() / 0.012).min(1.0);
            (curve(y[i]) + (e * sh).clamp(-0.04, 0.04)).clamp(0.0, 1.0)
        })
        .collect();
    o.par_chunks_mut(3).zip(new.par_iter()).for_each(|(p, n)| {
        let v = [linear(p[0]), linear(p[1]), linear(p[2])];
        let (a, b) = (luma(v), back(f64::from(*n)));
        if a <= 1e-6 {
            return;
        }
        let mut q = v.map(|x| x * b / a);
        let hi = q.iter().fold(0f64, |m, x| m.max(*x));
        if hi > 1.0 {
            let k = ((1.0 - b) / (hi - b)).clamp(0.0, 1.0);
            q = q.map(|x| b + (x - b) * k);
        }
        (0..3).for_each(|i| p[i] = (encode(q[i]) * 255.0 + 0.5) as u8);
    });
    Img { w, h, rgb: o.into_raw() }
}
/// Kamerabild und dasselbe Bild mit der Farbkorrektur, aufrecht.
pub fn preview(path: &Path, c: Option<&Correction>, matrix: bool) -> Result<(Option<Img>, Option<Img>, Option<Tone>), String> {
    let b = fs::read(path).map_err(|e| e.to_string())?;
    let o = extract(&b).orientation.map_or(1, Orientation::to_exif);
    let Some(j) = decode_preview(&b, 1400) else { return Ok((None, None, None)) };
    let j = j.thumbnail(1500, 1500).to_rgb8();
    let show = |i: image::RgbImage| to_img(upright(i.into(), o), 1500);
    let Some(c) = c else { return Ok((Some(show(j)), None, None)) };
    let half = load_half(&b)?;
    let t = color_change(&j, &half, c).ok_or("Farbvorschau nicht möglich: Bild zu dunkel oder überbelichtet")?;
    // nur Weissabgleich: je Kanal ein Faktor, der dieselbe Fläche neutral macht wie die volle Korrektur
    let t = if matrix { t } else { diag(mv(&inv(&t).ok_or("Farbvorschau nicht möglich")?, [1.0; 3]).map(|v| 1.0 / v.max(0.05))) };
    let mut n = j.clone();
    recolor(&mut n, &t);
    Ok((Some(show(j)), Some(show(n)), Some(auto_tone(&half, c.neutral))))
}

/// Ordnet jedem Foto das vorausgegangene Chartfoto derselben Kamera zu. Eine Pause von mehr als
/// `gap` Minuten beginnt eine neue Szene, die ohne eigenes Chart unkorrigiert bleibt.
pub fn assign(photos: &[Photo], gap: i64) -> Vec<Option<usize>> {
    let mut out = vec![None; photos.len()];
    let mut order: Vec<usize> = (0..photos.len()).collect();
    order.sort_by(|&a, &b| (photos[a].time, &photos[a].path).cmp(&(photos[b].time, &photos[b].path)));
    let mut state: std::collections::HashMap<&str, (i64, Option<usize>)> = Default::default();
    for i in order {
        let p = &photos[i];
        let Some(t) = p.time else {
            out[i] = p.chart.map(|_| i);
            continue;
        };
        let s = state.entry(&p.model).or_insert((t, None));
        if t - s.0 > gap * 60 {
            s.1 = None;
        }
        s.0 = t;
        if p.chart.is_some() {
            s.1 = Some(i);
        }
        out[i] = s.1;
    }
    out
}

/// Wie `assign`, aber Fotos ohne Chart bilden eigene Szenen: Sie zeigen auf das erste Foto ihrer Reihe.
/// Eine Reihe endet nach `gap` Minuten Pause. Folgt vorher ein Chart derselben Kamera, gilt es auch für die Reihe davor.
pub fn anchors(photos: &[Photo], gap: i64) -> Vec<usize> {
    let auto = assign(photos, gap);
    let mut order: Vec<usize> = (0..photos.len()).collect();
    order.sort_by(|&a, &b| (photos[a].time, &photos[a].path).cmp(&(photos[b].time, &photos[b].path)));
    let mut run: std::collections::HashMap<&str, (Option<i64>, usize)> = Default::default();
    let mut out = vec![0; photos.len()];
    let mut later: std::collections::HashMap<usize, usize> = Default::default();
    for i in order {
        let p = &photos[i];
        out[i] = if let Some(c) = auto[i] {
            if let Some((t, r)) = run.remove(p.model.as_str()) {
                if t.zip(p.time).is_some_and(|(a, b)| b - a <= gap * 60) {
                    later.insert(r, c);
                }
            }
            c
        } else {
            let r = run.entry(&p.model).or_insert((p.time, i));
            if r.0.zip(p.time).map_or(r.0 != p.time, |(a, b)| b - a > gap * 60) {
                r.1 = i;
            }
            r.0 = p.time;
            r.1
        };
    }
    for o in &mut out {
        *o = later.get(o).copied().unwrap_or(*o);
    }
    out
}

/// Hinweis, dass ein Foto vermutlich in anderem Licht entstand als sein Chartfoto. Nur ein Verdacht: Die Kameraautomatik
/// schwankt im selben Licht um bis zu 0,4 bei der Farbe und 2,5 Blenden, je nach Motiv.
pub fn other_light(p: &Photo, chart: &Photo) -> Option<&'static str> {
    if p.model != chart.model || p.path == chart.path {
        return None;
    }
    if let (Some(a), Some(b)) = (p.warm, chart.warm) {
        if (a - b).abs() > 0.45 {
            return Some(if a > b { "wärmer als am Chart" } else { "kühler als am Chart" });
        }
    }
    let d = p.ev? - chart.ev?;
    (d.abs() > 3.0).then_some(if d > 0.0 { "viel heller als am Chart" } else { "viel dunkler als am Chart" })
}
/// Kennung eines Fotos, die auch gilt, wenn die Karte einen anderen Laufwerksbuchstaben bekommt.
pub fn key(p: &Photo) -> String {
    format!("{}@{}", p.path.file_name().unwrap_or_default().to_string_lossy(), p.time.unwrap_or(0))
}

// ---------- Lightroom ----------
fn camera_raw_dirs() -> (PathBuf, PathBuf) {
    if cfg!(target_os = "macos") {
        (dirs::home_dir().unwrap_or_default().join("Library/Application Support/Adobe/CameraRaw/CameraProfiles"), "/Library/Application Support/Adobe/CameraRaw/CameraProfiles".into())
    } else {
        (dirs::config_dir().unwrap_or_default().join("Adobe/CameraRaw/CameraProfiles"), std::env::var_os("ProgramData").map(PathBuf::from).unwrap_or_default().join("Adobe/CameraRaw/CameraProfiles"))
    }
}
/// Adobes Schreibweise des Kameranamens, z. B. "NIKON Z5_2" -> "Nikon Z 5 2".
/// Lightroom zeigt ein Profil nur, wenn sie exakt stimmt.
pub fn adobe_model(model: &str) -> String {
    let key = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
    let want = key(model);
    for e in fs::read_dir(camera_raw_dirs().1.join("Adobe Standard")).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        if key(n.trim_end_matches(".dcp").trim_end_matches("Adobe Standard")) == want {
            if let Some(p) = fs::read(e.path()).ok().and_then(|b| craft_raw::dcp::parse_dcp(&b).ok()) {
                return p.camera_model;
            }
        }
    }
    let m = model.replace("NIKON CORPORATION", "").trim().replace("NIKON", "Nikon");
    match m.strip_prefix("Nikon Z") {
        Some(r) if r.starts_with(|c: char| c.is_ascii_digit()) => format!("Nikon Z {}", r.replace('_', " ")),
        _ => m,
    }
}
/// Die sichtbaren, schaltbaren Schritte.
#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Steps {
    /// Farbmatrix; aus = Adobes Farben, nur Weissabgleich
    pub matrix: bool,
    pub linear: bool,
    /// neuer Name, damit der Standardwert auch bei älteren Einstellungen greift
    #[serde(rename = "objektiv")]
    pub lens: bool,
    pub ca: bool,
    /// Feinschliff: Werte wie auf den Reglern im Raw-Programm
    pub finish: bool,
    /// Weiss- und Schwarzpunkt je Foto
    pub auto: bool,
    pub contrast: i32,
    pub sharp: i32,
}
impl Default for Steps {
    fn default() -> Self {
        Steps { matrix: true, linear: false, lens: true, ca: false, finish: true, auto: true, contrast: 20, sharp: 60 }
    }
}
/// Adobes Standardprofil der Kamera, falls Lightroom oder Camera Raw installiert ist.
pub fn adobe_profile(camera: &str) -> Option<PathBuf> {
    let p = camera_raw_dirs().1.join("Adobe Standard").join(format!("{} Adobe Standard.dcp", adobe_model(camera)));
    p.exists().then_some(p)
}
/// Profilname je Chartfoto und Einstellung: Ein zweiter Lauf ersetzt dasselbe Profil, andere Schritte
/// ergeben ein eigenes, damit sich schon importierte Fotos nicht unbemerkt ändern.
pub fn profile_name(shot: &Photo, serial: u32, st: Steps) -> String {
    let t = shot.time.unwrap_or(0);
    let (d, s) = (crate::chart::date(t.div_euclid(86400)), t.rem_euclid(86400));
    let stem = shot.path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let kind = match (st.matrix, st.linear) { (true, false) => " Farben", (true, true) => " Farben linear", (false, true) => " Standard linear", (false, false) => return "Adobe Standard".into() };
    format!("Farbtreu {d} {:02}.{:02} {} {stem}{kind}", s / 3600, s / 60 % 60, crate::chart::label(serial))
}
pub fn profile_dir() -> PathBuf {
    std::env::var_os("FARBTREU_PROFILES").map(PathBuf::from).unwrap_or_else(|| camera_raw_dirs().0)
}
/// Früher geschriebene Farbtreu-Profile auf den lesbaren Aufbau umstellen. Farbwerte bleiben gleich.
pub fn renew_profiles() -> usize {
    let mut n = 0;
    for dir in [profile_dir(), home().join("profile")] {
        for p in fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()) {
            let own = p.file_name().is_some_and(|f| f.to_string_lossy().starts_with("Farbtreu ")) && p.extension().is_some_and(|e| e == "dcp");
            if let (true, Some(b)) = (own, fs::read(&p).ok().and_then(|b| crate::core::dcp_renew(&b))) {
                n += usize::from(fs::write(&p, b).is_ok());
            }
        }
    }
    n
}
/// Schreibt das Kameraprofil. None: Es genügt das vorhandene Standardprofil.
pub fn install_profile(c: &Correction, name: &str, s: Steps) -> Result<Option<PathBuf>, String> {
    if !s.matrix && !s.linear {
        return Ok(None);
    }
    let dir = profile_dir();
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let std = adobe_profile(&c.camera).map(fs::read).transpose().map_err(|e| e.to_string())?;
    let bytes = if s.matrix { dcp(c, name, &adobe_model(&c.camera), s.linear, std.as_deref())? } else { dcp_standard_linear(name, &std.ok_or("Standardprofil für diese Kamera fehlt")?)? };
    let p = dir.join(format!("{name}.dcp"));
    fs::write(&p, &bytes).map_err(|e| format!("{}: {e}", p.display()))?;
    // Kopie zum Weitergeben und Sichern
    let own = home().join("profile");
    fs::create_dir_all(&own).and_then(|()| fs::write(own.join(format!("{name}.dcp")), &bytes)).map_err(|e| e.to_string())?;
    Ok(Some(p))
}

/// Setzt Profil und Weissabgleich im XMP. Alle anderen Angaben eines vorhandenen XMP bleiben erhalten.
fn signed(v: i32) -> String {
    if v == 0 { "0".into() } else { format!("{v:+}") }
}
pub fn xmp(old: Option<&str>, profile: &str, wb: (u32, i32), s: Steps, tone: Option<Tone>) -> Result<String, String> {
    let esc = profile.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;");
    let mut set = vec![("WhiteBalance", "Custom".to_string()), ("Temperature", wb.0.to_string()), ("Tint", if wb.1 == 0 { "0".into() } else { format!("{:+}", wb.1) }), ("CameraProfile", esc)];
    if s.lens {
        set.extend([("LensProfileEnable", "1".into()), ("LensProfileSetup", "LensDefaults".into())]);
    }
    if s.ca {
        set.push(("AutoLateralCA", "1".into()));
    }
    let look = [("Contrast2012", signed(s.contrast)), ("Sharpness", s.sharp.to_string()), ("SharpenRadius", "+1.0".into()), ("SharpenDetail", "25".into()), ("SharpenEdgeMasking", "20".into())];
    // ausgeschaltet: einen früher von Farbtreu geschriebenen Feinschliff entfernen, eigene Werte bleiben
    let has = |k: &str, v: &str| old.is_some_and(|o| o.contains(&format!("crs:{k}=\"{v}\"")));
    let mut drop: Vec<&str> = vec![];
    if s.finish {
        // Klarheit stammt aus Version 0.6.0
        if has("Clarity2012", "+12") && has("Contrast2012", "+20") {
            drop.push("Clarity2012");
        }
        set.extend(look);
    } else if look.iter().all(|(k, v)| has(k, v)) {
        drop.extend(look.iter().map(|x| x.0));
    }
    if let Some(t) = tone {
        let v = [("Exposure2012", if t.ev == 0.0 { "0.00".into() } else { format!("{:+.2}", t.ev) }), ("Highlights2012", signed(t.lights)), ("Blacks2012", signed(t.blacks))];
        if s.finish && s.auto {
            set.extend(v);
        } else if v.iter().all(|(k, v)| has(k, v)) {
            drop.extend(v.iter().map(|x| x.0));
        }
    }
    let attrs: String = set.iter().map(|(k, v)| format!("\n   crs:{k}=\"{v}\"")).collect();
    let Some(old) = old else {
        return Ok(format!(
            "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">\n <rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n  <rdf:Description rdf:about=\"\"\n   xmlns:crs=\"http://ns.adobe.com/camera-raw-settings/1.0/\"\n   crs:Version=\"17.0\"\n   crs:ProcessVersion=\"15.4\"{attrs}\n   crs:HasSettings=\"True\"\n   crs:AlreadyApplied=\"False\"/>\n </rdf:RDF>\n</x:xmpmeta>\n"
        ));
    };
    let mut s = old.to_string();
    for k in set.iter().map(|x| x.0).chain(["CameraProfileDigest", "HasSettings"]).chain(drop) {
        while let Some(i) = s.find(&format!("crs:{k}=\"")) {
            let v = i + k.len() + 6;
            let e = v + s[v..].find('"').ok_or("XMP beschädigt")? + 1;
            s.replace_range(i..e, "");
        }
        while let Some(i) = s.find(&format!("<crs:{k}>")) {
            let end = format!("</crs:{k}>");
            let e = i + s[i..].find(&end).ok_or("XMP beschädigt")? + end.len();
            s.replace_range(i..e, "");
        }
    }
    let i = s.find("<rdf:Description").ok_or("XMP ohne rdf:Description")? + "<rdf:Description".len();
    let e = i + s[i..].find('>').ok_or("XMP beschädigt")?;
    let ns = if s[i..e].contains("xmlns:crs=") { "" } else { "\n   xmlns:crs=\"http://ns.adobe.com/camera-raw-settings/1.0/\"" };
    let pv = if s.contains("crs:ProcessVersion") { "" } else { "\n   crs:ProcessVersion=\"15.4\"" };
    s.insert_str(i, &format!("{ns}{pv}{attrs}\n   crs:HasSettings=\"True\""));
    Ok(s)
}

#[derive(Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Mode {
    InPlace,
    Copy,
    Move,
}
pub struct Item {
    pub path: PathBuf,
    pub time: Option<i64>,
    /// Profilname, Weißabgleich und Kamera-RGB von Neutral
    pub profile: Option<(String, (u32, i32), V3)>,
    pub steps: Steps,
}
fn same(a: &Path, b: &Path) -> std::io::Result<bool> {
    Ok(fs::metadata(a)?.len() == fs::metadata(b)?.len() && fs::read(a)? == fs::read(b)?)
}
/// Überträgt ein Foto und legt das XMP daneben. Überschreibt nie ein fremdes Foto und löscht das
/// Original erst, wenn Kopie und XMP geprüft im Ziel liegen.
pub fn transfer(it: &Item, mode: Mode, target: &Path, by_day: bool) -> Result<PathBuf, String> {
    let err = |e: std::io::Error| format!("{}: {e}", it.path.display());
    let src_x = ["xmp", "XMP"].map(|e| it.path.with_extension(e)).into_iter().find(|p| p.exists());
    let mut dst = it.path.clone();
    let mut fresh = false;
    if mode != Mode::InPlace {
        let mut dir = target.to_path_buf();
        if by_day {
            let d = it.time.map_or("ohne Datum".into(), |t| crate::chart::date(t.div_euclid(86400)));
            dir = if d.len() == 10 { dir.join(&d[..4]).join(d) } else { dir.join(d) };
        }
        fs::create_dir_all(&dir).map_err(err)?;
        let (stem, ext) = (it.path.file_stem().unwrap_or_default().to_string_lossy().into_owned(), it.path.extension().unwrap_or_default().to_string_lossy().into_owned());
        for n in 1.. {
            dst = dir.join(if n == 1 { format!("{stem}.{ext}") } else { format!("{stem}_{n}.{ext}") });
            if dst == it.path {
                break;
            }
            // Name reservieren: scheitert, wenn die Datei schon existiert, auch bei parallelen Kopien
            match fs::OpenOptions::new().write(true).create_new(true).open(&dst) {
                Ok(f) => {
                    drop(f);
                    fresh = true;
                    break;
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    if same(&it.path, &dst).map_err(err)? {
                        break;
                    }
                }
                Err(e) => return Err(err(e)),
            }
        }
        if fresh {
            let r = fs::copy(&it.path, &dst).and_then(|_| {
                let t = fs::metadata(&it.path)?.modified()?;
                fs::OpenOptions::new().write(true).open(&dst)?.set_modified(t)?;
                same(&it.path, &dst)
            });
            if !matches!(r, Ok(true)) {
                let _ = fs::remove_file(&dst); // nur die eben selbst angelegte, unvollstaendige Kopie
                return Err(r.err().map_or(format!("{}: Kopie weicht ab", it.path.display()), err));
            }
        }
    }
    let dst_x = dst.with_extension("xmp");
    // ein im Ziel schon vorhandenes XMP (spaetere Lightroom-Bearbeitung) hat Vorrang
    let base = if dst_x.exists() { Some(dst_x.clone()) } else { src_x.clone() };
    let old = base.map(fs::read_to_string).transpose().map_err(err)?;
    if let Some((p, wb, neutral)) = &it.profile {
        // auch ausgeschaltet nötig, um früher geschriebene eigene Werte zu erkennen
        let tone = if (it.steps.finish && it.steps.auto) || old.as_ref().is_some_and(|o| o.contains("crs:Exposure2012=")) { Some(auto_tone(&load(&dst)?, *neutral)) } else { None };
        if dst_x.exists() && !dst.with_extension("xmp.bak").exists() {
            fs::copy(&dst_x, dst.with_extension("xmp.bak")).map_err(err)?;
        }
        fs::write(&dst_x, xmp(old.as_deref(), p, *wb, it.steps, tone)?).map_err(err)?;
    } else if let (Some(o), false) = (&old, dst_x.exists()) {
        fs::write(&dst_x, o).map_err(err)?;
    }
    if mode == Mode::Move && dst != it.path {
        fs::remove_file(&it.path).map_err(err)?;
        if let Some(x) = src_x.filter(|x| *x != dst_x) {
            fs::remove_file(x).map_err(err)?;
        }
    }
    Ok(dst)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn dir(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("farbtreu-test-{}-{n}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        d
    }
    #[test]
    fn move_keeps_data_and_never_overwrites() {
        let (a, b) = (dir("a"), dir("b"));
        let src = a.join("X.NEF");
        fs::write(&src, b"neu").unwrap();
        fs::write(a.join("X.xmp"), "<rdf:Description rdf:about=\"\" xmlns:crs=\"u\" crs:Tint=\"+3\" xmp:Rating=\"4\"/>").unwrap();
        fs::write(b.join("X.NEF"), b"fremd").unwrap();
        let it = Item { path: src.clone(), time: Some(0), profile: Some(("P & Q".into(), (5350, 10), [0.5, 1.0, 0.6])), steps: Steps { lens: true, auto: false, ..Default::default() } };
        let d = transfer(&it, Mode::Move, &b, false).unwrap();
        assert_eq!(d, b.join("X_2.NEF"));
        assert_eq!((fs::read(&d).unwrap(), fs::read(b.join("X.NEF")).unwrap()), (b"neu".to_vec(), b"fremd".to_vec()));
        assert!(!src.exists());
        let x = fs::read_to_string(b.join("X_2.xmp")).unwrap();
        assert!(x.contains("Rating=\"4\"") && x.contains("crs:Tint=\"+10\"") && !x.contains("+3") && x.contains("P &amp; Q"), "{x}");
        assert_eq!(x, xmp(Some(&x), "P & Q", (5350, 10), it.steps, None).map(|y| { assert_eq!((y.matches("crs:Tint").count(), y.matches("LensProfileEnable").count()), (1, 1)); x.clone() }).unwrap());
        // Quelle = Ziel darf nichts loeschen
        let it = Item { path: d.clone(), time: None, profile: None, steps: Steps::default() };
        assert_eq!(transfer(&it, Mode::Move, &b, false).unwrap(), d);
        assert!(d.exists() && b.join("X_2.xmp").exists());
    }
    #[test]
    fn scenes_follow_the_last_chart() {
        let p = |t: i64, c: Option<u32>| Photo { path: format!("{t}").into(), time: Some(t * 60), model: "k".into(), info: String::new(), thumb: None, chart: c, ev: None, warm: None, kelvin: None, error: None };
        let v = [p(0, None), p(1, Some(1)), p(5, None), p(30, Some(1)), p(31, None), p(200, None)];
        assert_eq!(assign(&v, 60), [None, Some(1), Some(1), Some(3), Some(3), None]);
        let v = [p(0, None), p(1, None), p(5, Some(1)), p(6, None), p(200, None), p(201, None), p(300, None)];
        assert_eq!(anchors(&v, 60), [2, 2, 2, 2, 4, 4, 6]);
        // nach langer Pause gehört das Chart nicht mehr dazu
        assert_eq!(anchors(&[p(0, None), p(90, Some(1)), p(91, None)], 60), [0, 1, 1]);
        // Hinweis auf anderes Licht: echte Werte aus Tageslicht- und Lampenserien
        let l = |t: i64, ev: f64, warm: Option<f64>| Photo { ev: Some(ev), warm, ..p(t, None) };
        assert_eq!(other_light(&l(1, 4.9, Some(-0.21)), &l(0, 7.3, Some(-0.28))), None);
        assert_eq!(other_light(&l(1, 5.3, Some(0.24)), &l(0, 5.3, Some(0.61))), None);
        assert_eq!(other_light(&l(1, 5.3, Some(1.09)), &l(0, 5.3, Some(-0.21))), Some("wärmer als am Chart"));
        assert_eq!(other_light(&l(1, 11.0, None), &l(0, 5.3, None)), Some("viel heller als am Chart"));
    }
    /// Gerendertes Chart muss erkannt werden, und Lightroom muss Neutral als R=G=B sehen.
    #[test]
    fn rendered_chart_and_profile() {
        let r = crate::chart::render(7, "t", "", Path::new("testdata/srgb.icc"), None, false).unwrap();
        r.rgb.save(std::env::temp_dir().join("farbtreu-chart7.png")).unwrap();
        drop(r.chart);
        let g = image::DynamicImage::from(r.rgb).to_luma8();
        assert_eq!(find_chart(&Gray { w: g.width() as usize, h: g.height() as usize, px: g.into_raw() }).map(|f| (f.serial, f.markers)), Some((7, 8)));
        let n = [0.45, 1.0, 0.6];
        let c = Correction { serial: 7, chart_name: String::new(), camera: "k".into(), matrix: [[2.0 / 0.45, -0.5, -0.5 / 0.6], [-0.3 / 0.45, 1.6, -0.3 / 0.6], [0.0, -0.4, 1.4 / 0.6]], neutral: n, ..Default::default() };
        let d = craft_raw::dcp::parse_dcp(&dcp(&c, "p", "Nikon Z 5 2", true, None).unwrap()).unwrap().color;
        let fm = mv(&d.forward_matrix[0].unwrap(), [1.0; 3]);
        // Weiss bei 5000 K / +10 ergibt genau den Neutralpunkt
        let w = mv(&d.color_matrix[0].unwrap(), [0.345749 / 0.358837, 1.0, (1.0 - 0.345749 - 0.358837) / 0.358837]);
        assert!((0..3).all(|i| (fm[i] - D50[i]).abs() < 1e-4 && (w[i] / w[1] - n[i]).abs() < 2e-3), "{fm:?} {w:?}");
    }
    /// Korrigierter Druck: Graufelder neutral, Farben nah am Soll.
    #[test]
    fn corrected_print_hits_targets() {
        let base: Chart = serde_json::from_str(include_str!("../testdata/chart.json")).unwrap();
        // braucht ein echtes Druckerprofil, das hier aus Lizenzgründen nicht beiliegt
        let Some(icc) = std::env::var_os("FARBTREU_TEST_ICC").map(PathBuf::from) else { return println!("übersprungen: FARBTREU_TEST_ICC nicht gesetzt") };
        let icc = icc.as_path();
        let r = crate::chart::render(2, "t", "", icc, Some(&base), false).unwrap();
        for (n, s, l) in &r.expect { println!("{n:<14} Soll {s:?} erwartet {l:.1?} dE {:.2}", de2000(*s, *l)); }
        assert!(r.expect[18..23].iter().all(|(_, _, l)| l[1].hypot(l[2]) < 1.0));
        assert!(r.expect.iter().map(|(_, s, l)| de2000(*s, *l)).sum::<f64>() / 24.0 < 1.0);
        let g = crate::chart::render(2, "t", "", icc, Some(&base), true).unwrap();
        println!("Graukarte {:?} Geraet {:?}", g.expect, g.rgb.get_pixel(800, 500));
        assert!(g.expect[0].2[1].hypot(g.expect[0].2[2]) < 1.0);
    }
    /// Künstliches Passport-Foto: schräg, verrauscht, in Kamerafarben, auf gemustertem Tisch, in vier Drehungen.
    #[test]
    fn passport_is_found_and_measured() {
        let c = crate::chart::passport();
        let cam = [[0.50, 0.25, 0.08], [0.15, 0.85, 0.20], [0.04, 0.25, 0.60]];
        let col: Vec<V3> = c.patches.iter().map(|p| mv(&cam, lab_rgb(p.lab)).map(|v| v * 0.7)).collect();
        for turn in 0..4 {
            let (w, h) = (3000usize, 2000usize);
            let (sn, cs) = (turn as f64 * std::f64::consts::FRAC_PI_2 + 0.15).sin_cos();
            let mut seed = 1u32;
            let mut px = vec![[0f32; 3]; w * h];
            for (i, p) in px.iter_mut().enumerate() {
                let (x, y) = ((i % w) as f64 - 1500.0, (i / w) as f64 - 1000.0);
                let z = 1.0 + x * 5e-5 - y * 4e-5;
                let (u, v) = ((x * cs + y * sn) / z / 90.0 + 2.5, (-x * sn + y * cs) / z / 90.0 + 1.5);
                let (a, b) = (u.round(), v.round());
                let base = if (0.0..6.0).contains(&a) && (0.0..4.0).contains(&b) && (u - a).abs() < 0.43 && (v - b).abs() < 0.43 {
                    col[b as usize * 6 + a as usize]
                } else if (-1.0..6.0).contains(&u) && (-1.0..4.0).contains(&v) {
                    [0.012; 3]
                } else {
                    [0.16 + 0.05 * (y / 9.0).sin(), 0.22 + 0.06 * (y / 9.0).sin(), 0.12]
                };
                *p = base.map(|q| {
                    seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                    (q * (1.0 + (f64::from(seed >> 16) / 65536.0 - 0.5) * 0.06)) as f32
                });
            }
            let b = Half { w, h, px, orient: 1, model: "k".into() };
            let f = find_passport(&b).expect("nicht gefunden");
            let k = correction(&measure(&b, &f).unwrap(), &c, "k").unwrap();
            println!("Drehung {turn}: dE {:.2} max {:.2} neutral {:.3?}", k.mean(), k.max(), k.neutral);
            assert!(k.mean() < 0.5 && k.max() < 1.5);
        }
    }

    /// Weißabgleich in K und Tönung: bekannte Lichtarten, Hin- und Rückweg, und das eigene Profil trifft Neutral.
    #[test]
    fn white_balance_is_real_and_editable() {
        for (xy, t) in [([0.3457, 0.3585], 5003.0), ([0.3127, 0.3290], 6504.0), ([0.4476, 0.4074], 2856.0)] {
            let (k, i) = temp_tint([xy[0] / xy[1], 1.0, (1.0 - xy[0] - xy[1]) / xy[1]]);
            println!("{xy:?} -> {k:.0} K {i:+.1}");
            assert!((k / t - 1.0).abs() < 0.01 && i.abs() < 15.0);
        }
        for t in [2500.0, 3200.0, 5000.0, 5555.0, 7300.0, 12000.0] {
            for i in [-40.0, 0.0, 25.0] {
                let (a, b) = temp_tint(white_xyz(t, i));
                assert!((a / t - 1.0).abs() < 2e-3 && (b - i).abs() < 0.6, "{t} {i}: {a} {b}");
            }
        }
        let Some(a) = adobe_profile("NIKON Z5_2") else { return println!("übersprungen: kein Standardprofil") };
        let a = fs::read(a).unwrap();
        for n in [[0.5626, 1.0, 0.7299], [0.4615, 1.0, 0.8881], [0.80, 1.0, 0.40]] {
            let wb = white_balance(&a, n).unwrap();
            let mut c = Correction { neutral: n, matrix: [[2.0 / n[0], -0.5, -0.5 / n[2]], [-0.3 / n[0], 1.6, -0.3 / n[2]], [0.0, -0.4, 1.4 / n[2]]], ..Default::default() };
            c.wb = Some(wb);
            let p = craft_raw::dcp::parse_dcp(&dcp(&c, "p", "Nikon Z 5 2", false, Some(&a)).unwrap()).unwrap().color;
            let m = neutral_at(&p, f64::from(wb.0), f64::from(wb.1)).unwrap();
            println!("{n:?} -> {wb:?}, Neutral {m:.4?}");
            assert!((0..3).all(|k| (m[k] / n[k] - 1.0).abs() < 4e-3));
            let w = mv(&p.forward_matrix[1].unwrap(), [1.0; 3]);
            assert!((0..3).all(|k| (w[k] - D50[k]).abs() < 1e-4));
        }
    }

    /// Weißpunkt zieht hoch, Schwarzpunkt herunter, Grau bleibt grau, abschaltbar, eigene Werte bleiben.
    #[test]
    fn finish_stretches_and_is_removable() {
        // Verlauf von 4 bis 40 % Sättigung, Farbstich wie eine echte Kamera
        let n = [0.5, 1.0, 0.7];
        let half = |lo: f64, hi: f64| Half { w: 300, h: 200, px: (0..60000).map(|i| n.map(|c| (c * (lo + (hi - lo) * (i % 300) as f64 / 299.0)) as f32)).collect(), orient: 1, model: String::new() };
        let t = auto_tone(&half(0.04, 0.4), n);
        println!("{t:?}, dunkel {:?}, voll {:?}", auto_tone(&half(0.0, 0.02), n), auto_tone(&half(0.0, 1.0), n));
        assert!(t.ev <= 0.05 && t.blacks < -30);
        let t = auto_tone(&half(0.001, 0.2), n);
        assert!((t.ev - 1.0).abs() < 0.06 && t.lights == 0 && t.blacks < 0);
        // warmes Licht, kühles Fenster: Blau darf die Belichtung nicht begrenzen, die Lichter fangen es ab
        let mut win = half(0.0, 0.2);
        win.px.iter_mut().skip(1).step_by(50).for_each(|p| *p = [0.1, 0.25, 0.7]);
        let w = auto_tone(&win, n);
        println!("Fenster {w:?}");
        assert!(w.ev > 0.9 && w.lights < -10);
        let full = auto_tone(&half(0.0, 1.0), n);
        assert!(auto_tone(&half(0.0, 0.02), n).ev == MAX_EV && full.ev == 0.0);
        assert!((0..50).all(|i| (base_curve_inverse(base_curve(f64::from(i) / 50.0)) - f64::from(i) / 50.0).abs() < 1e-5));

        let (w, h) = (300usize, 200usize);
        let im = Img { w, h, rgb: (0..w * h).flat_map(|i| [(8 + (i % w) * 152 / w) as u8; 3]).collect() };
        let fog = Img { w, h, rgb: (0..w * h).flat_map(|i| [(60 + (i % w) * 100 / w) as u8; 3]).collect() };
        let on = Steps::default();
        let (a, b) = (display(&im, w, h, None), display(&im, w, h, Some((on, Some(t)))));
        let ends = |v: &Img| (v.rgb.iter().min().copied().unwrap(), v.rgb.iter().max().copied().unwrap());
        println!("{:?} -> {:?}", ends(&a), ends(&b));
        assert!(ends(&b).1 > ends(&a).1 + 30 && ends(&b).0 <= 3 && ends(&display(&fog, w, h, Some((on, Some(t))))).0 > 60 && b.rgb.chunks_exact(3).all(|c| c[0] == c[1] && c[1] == c[2]));
        let off = Steps { finish: false, ..on };
        assert_eq!(a.rgb, display(&im, w, h, Some((off, Some(t)))).rgb);

        let x = xmp(None, "p", (5000, 0), on, Some(t)).unwrap();
        assert!(x.contains(&format!("Exposure2012=\"{:+.2}\"", t.ev)) && x.contains(&format!("Blacks2012=\"{}\"", t.blacks)) && !x.contains("Clarity"));
        let y = xmp(Some(&x), "p", (5000, 0), off, Some(t)).unwrap();
        assert!(!y.contains("Contrast2012") && !y.contains("Exposure2012") && !y.contains("Blacks2012"));
        let own = x.replace(&format!("Exposure2012=\"{:+.2}\"", t.ev), "Exposure2012=\"+0.33\"");
        assert!(xmp(Some(&own), "p", (5000, 0), off, Some(t)).unwrap().contains("Exposure2012=\"+0.33\""));
    }
    #[test]
    fn best_neutral_field_is_the_least_tinted() {
        let mut c: Chart = serde_json::from_str(include_str!("../testdata/chart.json")).unwrap();
        c.gray = [("D1", [1.0, 1.0]), ("D2", [0.997, 1.021]), ("D3", [1.0, 1.011]), ("D4", [0.983, 1.008]), ("D5", [0.971, 1.021])].map(|(k, v)| (k.to_string(), v)).into_iter().collect();
        let (i, d) = c.neutral_field().unwrap();
        assert_eq!(c.patches[i].id, "D3");
        assert!((d - 1.1).abs() < 1e-9);
        c.gray.clear();
        assert!(c.neutral_field().is_none());
    }

    #[test]
    fn preview_changes_color_only() {
        let src = image::RgbImage::from_fn(64, 64, |x, y| image::Rgb([(x * 4) as u8, (y * 4) as u8, ((x + y) * 2) as u8]));
        let mut out = src.clone();
        recolor(&mut out, &[[1.1, -0.05, 0.0], [0.02, 0.97, 0.0], [0.0, 0.05, 0.8]]);
        for (a, b) in src.pixels().zip(out.pixels()) {
            let y = |p: &image::Rgb<u8>| encode(luma(p.0.map(linear)));
            assert!((y(a) - y(b)).abs() < 0.012, "{a:?} {b:?}");
        }
    }

    #[test]
    fn profil_aufbau() {
        let c = Correction { matrix: [[1.6, -0.5, -0.1], [-0.2, 1.4, -0.2], [0.0, -0.4, 1.4]], neutral: [0.5, 1.0, 0.7], ..Default::default() };
        let b = crate::core::dcp(&c, "Farbtreu Test", "Nikon Z 5 2", true, None).unwrap();
        assert_eq!(&b[..8], b"IIRC\x08\0\0\0");
        let p = craft_raw::dcp::parse_dcp(&b).unwrap();
        assert_eq!((p.name.as_str(), p.camera_model.as_str()), ("Farbtreu Test", "Nikon Z 5 2"));
        // alter Aufbau -> neuer Aufbau, gleiche Werte
        let old = craft_raw::dcp::write_dcp(&p).unwrap();
        let new = crate::core::dcp_renew(&old).unwrap();
        assert_eq!((&new[..8], new.len()), (&b[..8], b.len()));
        let q = craft_raw::dcp::parse_dcp(&new).unwrap();
        assert_eq!((&q.name, &q.camera_model), (&p.name, &p.camera_model));
        for (x, y) in [(p.color.color_matrix[0], q.color.color_matrix[0]), (p.color.forward_matrix[0], q.color.forward_matrix[0])] {
            assert!(x.unwrap().iter().flatten().zip(y.unwrap().iter().flatten()).all(|(a, b)| (a - b).abs() < 2e-6));
        }
        assert!(crate::core::dcp_renew(&b).is_none());
    }
}
