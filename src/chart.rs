//! Testcharts: Aufbau, Eichdaten (JSON), Druckdatei mit eingerechnetem ICC-Profil, Druck.
use crate::core::{D50, V3, lab_xyz, xyz_lab};
use crate::marker::MARKER;
use craft_cms::{Builtin, Intent, Profile, Transform};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

// Masse in px bei 300 dpi
pub const B: usize = 1748;
pub const H: usize = 1181;
pub const HB: usize = B / 2;
/// Markerkante, Randabstand, Ruhezone, Feldkante
pub const M: usize = 96;
pub const E: usize = 47;
const Q: usize = 16;
pub const PATCH: usize = 166;
pub const MAX_SERIAL: u32 = 31;

/// Name und Soll-Lab, in Feldreihenfolge A1..D6.
const COLORS: [(&str, V3); 24] = [
    ("Rot", [45., 48., 28.]), ("Gelb", [80., 3., 62.]), ("Cyan", [55., -24., -22.]), ("Orange", [63., 30., 52.]), ("Gruen", [52., -36., 28.]), ("Blau", [35., 8., -38.]),
    ("Magenta", [48., 46., -12.]), ("Gelbgruen", [70., -22., 48.]), ("Rosa", [72., 24., 6.]), ("Violett", [35., 24., -28.]), ("Tuerkis", [68., -28., 0.]), ("Hellblau", [72., -6., -20.]),
    ("Haut hell", [78., 12., 17.]), ("Haut dunkel", [38., 13., 15.]), ("Himmel", [52., -4., -22.]), ("Haut mittel", [64., 15., 20.]), ("Laub", [42., -14., 22.]), ("Braun", [34., 16., 24.]),
    ("Weiss 95", [95., 0., 0.]), ("Grau 65", [65., 0., 0.]), ("Grau 35", [35., 0., 0.]), ("Grau 80", [80., 0., 0.]), ("Grau 50", [50., 0., 0.]), ("Grau 20", [20., 0., 0.]),
];
/// Feldmitten in Chart-px.
pub fn positions() -> Vec<[f64; 2]> {
    let mx = (HB - 3 * PATCH - 2 * 60) / 2;
    (0..24)
        .map(|i| {
            let (r, k) = (i / 6, i % 6);
            [(mx + (k % 3) * (PATCH + 60) + (k / 3) * HB) as f64 + 83.0, (183 + r * (PATCH + 40)) as f64 + 83.0]
        })
        .collect()
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Patch {
    pub id: String,
    pub name: String,
    /// Tatsaechliche Druckfarbe, Lab D50/2°
    pub lab: V3,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Chart {
    pub serial: u32,
    pub name: String,
    pub printer: String,
    pub profile: String,
    pub created: String,
    /// Woher die Lab-Werte stammen
    pub reference: String,
    pub patches: Vec<Patch>,
    /// Graufelder relativ zur Neutralreferenz: [R/G, B/G]
    #[serde(default)]
    pub gray: BTreeMap<String, [f64; 2]>,
    /// Gedruckte Geraetefarben je Feld. Leer: Sollfarben ohne Korrektur durch das Profil.
    #[serde(default)]
    pub device: Vec<[u8; 3]>,
}
/// Seriennummer 0 steht für den ColorChecker mit 24 Feldern (Passport Photo 2, Classic, Mini).
pub const PASSPORT: u32 = 0;
/// Herstellerwerte ab November 2014, Lab D50/2° (X-Rite, über colour-science).
const CLASSIC: [(&str, V3); 24] = [
    ("Dunkle Haut", [37.54, 14.37, 14.92]), ("Helle Haut", [64.66, 19.27, 17.5]), ("Himmelblau", [49.32, -3.82, -22.54]), ("Laub", [43.46, -12.74, 22.72]), ("Blaue Blume", [54.94, 9.61, -24.79]), ("Blaugrün", [70.48, -32.26, -0.37]),
    ("Orange", [62.73, 35.83, 56.5]), ("Violettblau", [39.43, 10.75, -45.17]), ("Mittelrot", [50.57, 48.64, 16.67]), ("Purpur", [30.1, 22.54, -20.87]), ("Gelbgrün", [71.77, -24.13, 58.19]), ("Orangegelb", [71.51, 18.24, 67.37]),
    ("Blau", [28.37, 15.42, -49.8]), ("Grün", [54.38, -39.72, 32.27]), ("Rot", [42.43, 51.05, 28.62]), ("Gelb", [81.8, 2.67, 80.41]), ("Magenta", [50.63, 51.28, -14.12]), ("Cyan", [49.57, -29.71, -28.32]),
    ("Weiß 9.5", [95.19, -1.03, 2.93]), ("Neutral 8", [81.29, -0.57, 0.44]), ("Neutral 6.5", [66.89, -0.75, -0.06]), ("Neutral 5", [50.76, -0.13, 0.14]), ("Neutral 3.5", [35.63, -0.46, -0.48]), ("Schwarz 2", [20.64, 0.07, -0.46]),
];
pub fn passport() -> Chart {
    let patches: Vec<Patch> = CLASSIC.iter().enumerate().map(|(i, (n, lab))| Patch { id: format!("{}{}", ["A", "B", "C", "D"][i / 6], i % 6 + 1), name: (*n).into(), lab: *lab }).collect();
    // Neutral 8 / 6.5 / 5 sind spektral flach; ihre kleine Restfarbe wird herausgerechnet
    let gray = patches[19..22].iter().map(|p| { let c = crate::core::lab_rgb(p.lab); (p.id.clone(), [c[0] / c[1], c[2] / c[1]]) }).collect();
    Chart { serial: PASSPORT, name: "ColorChecker Passport Photo 2 / Classic 24".into(), printer: "Calibrite / X-Rite".into(), profile: "kein Druckprofil".into(), created: "Fertigung ab November 2014".into(), reference: "Herstellerwerte".into(), patches, gray, device: vec![] }
}
/// Feldnamen mit Umlauten; die Eichdateien verwenden ASCII.
pub fn nice(s: &str) -> String {
    s.replace("Gruen", "Grün").replace("gruen", "grün").replace("Tuerkis", "Türkis").replace("Weiss", "Weiß").replace(", noch nicht nachgemessen, Graufelder", ", Graufelder").replace("am PTFE", "am Neutralgrau").replace("geschaetzt (Pantone-Faecher + PTFE)", "Geschätzt mit Pantone-Fächer und Neutralgrau")
}
pub fn label(serial: u32) -> String {
    if serial == PASSPORT {
        return "Passport".into();
    }
    format!("FT-{serial:04}")
}

/// Kopie des Fotos, mit dem ein Chart geeicht wurde: „eichfotos/FT-0002 DSC_0522.NEF“.
pub fn gauge_photo(serial: u32) -> Option<PathBuf> {
    let pre = format!("{} ", label(serial));
    std::fs::read_dir(home().join("eichfotos")).ok()?.flatten().map(|e| e.path()).find(|p| {
        let raw = p.extension().is_some_and(|x| crate::scene::RAW_EXT.iter().any(|r| x.eq_ignore_ascii_case(r)));
        raw && p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(&pre))
    })
}
/// Dateiname des Fotos ohne die vorangestellte Chartnummer der Kopie.
pub fn photo_name(p: &Path) -> String {
    let n = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
    match n.split_once(' ') {
        Some((a, b)) if p.parent() == Some(&home().join("eichfotos")) && a.starts_with("FT-") => b.into(),
        _ => n,
    }
}
/// Behält das Eichfoto auf diesem Rechner. Die Kopie der vorigen Eichung dieses Charts wird ersetzt.
pub fn keep_photo(serial: u32, from: &Path) -> Result<(), String> {
    let (dir, old) = (home().join("eichfotos"), gauge_photo(serial));
    let to = dir.join(format!("{} {}", label(serial), photo_name(from)));
    if to == from {
        return Ok(());
    }
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let tmp = to.with_extension("teil");
    std::fs::copy(from, &tmp).and_then(|_| std::fs::rename(&tmp, &to)).map_err(|e| e.to_string())?;
    if let Some(o) = old.filter(|o| *o != to) {
        let _ = std::fs::remove_file(o);
    }
    Ok(())
}
/// Daten liegen sichtbar im Dokumente-Ordner (überschreibbar mit FARBTREU_HOME).
pub fn home() -> PathBuf {
    std::env::var_os("FARBTREU_HOME").map(PathBuf::from).unwrap_or_else(|| dirs::document_dir().or_else(dirs::home_dir).unwrap_or_default().join("Farbtreu"))
}
impl Chart {
    /// Bestes Feld für die Weißabgleich-Pipette: kleinste größte Abweichung unter den mittleren Graufeldern.
    /// Weiß 95 frisst zu leicht aus, Grau 20 ist zu dunkel. Liefert Feldnummer und Abweichung in Prozent.
    pub fn neutral_field(&self) -> Option<(usize, f64)> {
        (19..23)
            .filter_map(|i| Some((i, self.gray.get(&self.patches.get(i)?.id)?.iter().map(|v| (v - 1.0).abs() * 100.0).fold(0.0, f64::max))))
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }
    pub fn path(serial: u32) -> PathBuf {
        home().join("charts").join(format!("{}.json", label(serial)))
    }
    pub fn save(&self) -> Result<(), String> {
        let p = Self::path(self.serial);
        std::fs::create_dir_all(home().join("charts")).map_err(|e| e.to_string())?;
        std::fs::write(p, serde_json::to_string_pretty(self).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
    }
}
pub fn load_all() -> Result<Vec<Chart>, String> {
    std::fs::create_dir_all(home().join("charts")).map_err(|e| e.to_string())?;
    let mut v = vec![passport()];
    for e in std::fs::read_dir(home().join("charts")).map_err(|e| e.to_string())?.flatten() {
        let p = e.path();
        if p.extension().is_some_and(|x| x == "json") {
            let c: Chart = std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|s| serde_json::from_str(&s).map_err(|e| e.to_string())).map_err(|e| format!("{}: {e}", p.display()))?;
            if c.patches.len() != 24 {
                return Err(format!("{}: 24 Felder erwartet", p.display()));
            }
            if c.serial != PASSPORT {
                v.push(c);
            }
        }
    }
    v.sort_by_key(|c| c.serial);
    Ok(v)
}

// ---------- Abgleich ----------
fn sync_file() -> PathBuf {
    home().join("abgleich-ordner.txt")
}
pub fn sync_dir() -> Option<PathBuf> {
    std::fs::read_to_string(sync_file()).ok().map(|s| PathBuf::from(s.trim())).filter(|p| !p.as_os_str().is_empty())
}
pub fn set_sync_dir(p: Option<&Path>) -> std::io::Result<()> {
    std::fs::create_dir_all(home())?;
    std::fs::write(sync_file(), p.map_or(String::new(), |p| p.display().to_string()))
}
const SHARED: &str = "Farbtreu Charts";
// Unterordner der Sicherung
const PHOTOS: &str = "Eichfotos";
const PROFILES: &str = "Kameraprofile";
const STATE: &str = "Einstellungen";
fn entries(dir: &Path) -> impl Iterator<Item = PathBuf> {
    std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path())
}
fn folders(dir: &Path) -> Vec<PathBuf> {
    entries(dir).filter(|p| p.is_dir()).collect()
}
fn files_below(dir: &Path, depth: usize) -> Vec<PathBuf> {
    entries(dir).flat_map(|p| if !p.is_dir() { vec![p] } else if depth > 0 { files_below(&p, depth - 1) } else { vec![] }).collect()
}
/// Kopiert `a` nach `b`, wenn `b` fehlt oder älter ist. Vergleicht nur Größe und Datum, damit Dateien,
/// die nur in der Cloud liegen, nicht geladen werden müssen.
fn copy_newer(a: &Path, b: &Path) -> std::io::Result<bool> {
    let m = std::fs::metadata(a)?;
    if let Ok(n) = std::fs::metadata(b) {
        if m.modified()? <= n.modified()? + std::time::Duration::from_secs(2) {
            return Ok(false);
        }
    }
    b.parent().map_or(Ok(()), std::fs::create_dir_all)?;
    copy_dated(a, b).map(|()| true)
}
/// Sichert Eichfotos, Kameraprofile und Einstellungen neben den Charts und holt, was hier fehlt.
/// Am Sicherungsort wird nichts gelöscht.
fn backup(there: &Path) -> std::io::Result<(usize, usize)> {
    let (mut got, mut put) = (0, 0);
    let name = |p: &Path| p.file_name().unwrap_or_default().to_os_string();
    let is = |p: &Path, x: &str| p.extension().is_some_and(|e| e == x);
    // Eichfotos: je Chart gilt das hiesige, fehlt es, das jüngste aus der Sicherung
    for p in entries(&home().join("eichfotos")).filter(|p| !is(p, "teil") && !is(p, "neu")) {
        put += usize::from(copy_newer(&p, &there.join(PHOTOS).join(name(&p)))?);
    }
    for n in (1..=MAX_SERIAL).filter(|n| Chart::path(*n).exists() && gauge_photo(*n).is_none()) {
        let pre = format!("{} ", label(n));
        let best = entries(&there.join(PHOTOS)).filter(|p| !is(p, "neu") && name(p).to_string_lossy().starts_with(&pre)).max_by_key(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok());
        if let Some(p) = best {
            got += usize::from(copy_newer(&p, &home().join("eichfotos").join(name(&p)))?);
        }
    }
    // Kameraprofile in beide Richtungen; geholte gleich so ablegen, dass das Raw-Programm sie findet
    let own = home().join("profile");
    for p in entries(&own).filter(|p| is(p, "dcp")) {
        put += usize::from(copy_newer(&p, &there.join(PROFILES).join(name(&p)))?);
    }
    for p in entries(&there.join(PROFILES)).filter(|p| is(p, "dcp")) {
        if copy_newer(&p, &own.join(name(&p)))? {
            copy_newer(&p, &crate::scene::profile_dir().join(name(&p)))?;
            got += 1;
        }
    }
    // Einstellungen gehören zum Rechner: nur sichern, je Rechner ein Ordner
    let pc = std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_else(|_| if cfg!(target_os = "macos") { "Mac" } else { "Rechner" }.into());
    for f in ["einstellungen.json", "zuordnung.json", "protokoll.txt"] {
        let p = home().join(f);
        if p.exists() {
            copy_newer(&p, &there.join(STATE).join(&pc).join(f))?;
        }
    }
    Ok((got, put))
}
fn is_chart_file(p: &Path) -> bool {
    p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("FT-")) && (p.extension().is_some_and(|e| e == "json" || e == "bak"))
}
fn chart_files(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| is_chart_file(p)).collect()
}
/// Der Ordner mit den Chart-Dateien selbst: `dir`, falls er es schon ist, sonst der Unterordner darin.
pub fn shared_dir(dir: &Path) -> PathBuf {
    if dir.file_name().is_some_and(|n| n == SHARED) || !chart_files(dir).is_empty() { dir.into() } else { dir.join(SHARED) }
}
/// Verschiebt den Abgleich-Ordner nach `parent`. Der alte wird erst geleert, wenn am neuen Ort alles liegt.
pub fn move_shared(from: &Path, parent: &Path) -> Result<PathBuf, String> {
    let to = shared_dir(parent);
    let io = |e: std::io::Error| format!("Verschieben: {e}");
    if to == from || to.starts_with(from) {
        return Err("Der Ordner liegt schon dort".into());
    }
    sync(from)?;
    if !to.exists() && std::fs::rename(from, &to).is_ok() {
        return Ok(to);
    }
    std::fs::create_dir_all(&to).map_err(io)?;
    sync(&to)?;
    let old = files_below(from, 3);
    for p in &old {
        let q = to.join(p.strip_prefix(from).unwrap_or(p));
        if !q.exists() {
            q.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| copy_dated(p, &q)).map_err(io)?;
        }
    }
    // Was am Ziel anders ist, bleibt am alten Ort liegen
    for p in old {
        let q = to.join(p.strip_prefix(from).unwrap_or(&p));
        if std::fs::read(&p).ok().is_some_and(|b| std::fs::read(&q).ok() == Some(b)) {
            std::fs::remove_file(&p).map_err(io)?;
        }
    }
    // löscht nur leere Ordner
    for d in [PHOTOS, PROFILES, STATE].iter().flat_map(|n| folders(&from.join(n)).into_iter().chain([from.join(n)])) {
        let _ = std::fs::remove_dir(d);
    }
    let _ = std::fs::remove_dir(from);
    Ok(to)
}
/// Sucht einen außerhalb der App verschobenen Abgleich-Ordner in der Nähe des alten Orts.
pub fn find_shared(old: &Path) -> Option<PathBuf> {
    let near = old.ancestors().skip(1).find(|p| p.is_dir())?;
    let root = near.parent().filter(|p| p.parent().is_some()).unwrap_or(near);
    let mut next = std::collections::VecDeque::from([(near.to_path_buf(), 0), (root.to_path_buf(), 0)]);
    for _ in 0..3000 {
        let (d, depth) = next.pop_front()?;
        for p in std::fs::read_dir(&d).into_iter().flatten().flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path()) {
            if p.file_name().is_some_and(|n| n == SHARED) && !chart_files(&p).is_empty() {
                return Some(p);
            }
            if depth < 2 {
                next.push_back((p, depth + 1));
            }
        }
    }
    None
}
fn parse(p: &Path) -> Result<(Vec<u8>, Chart), String> {
    let b = std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?;
    let c: Chart = serde_json::from_slice(&b).map_err(|e| format!("{}: {e}", p.display()))?;
    if c.patches.len() != 24 || !(1..=MAX_SERIAL).contains(&c.serial) {
        return Err(format!("{}: keine gültige Chart-Datei", p.display()));
    }
    Ok((b, c))
}
fn copy_dated(a: &Path, b: &Path) -> std::io::Result<()> {
    // erst daneben schreiben: Ein abgebrochener Abgleich hinterlässt keine halbe Datei
    let t = b.with_extension("neu");
    std::fs::write(&t, std::fs::read(a)?)?;
    std::fs::File::options().write(true).open(&t)?.set_modified(std::fs::metadata(a)?.modified()?)?;
    std::fs::rename(t, b)
}
/// Gleicht die Chart-Dateien in beide Richtungen ab. Die neuere gilt, die ältere bleibt als .bak liegen, gelöscht wird nichts.
/// Liefert (geholt, abgelegt).
pub fn sync(dir: &Path) -> Result<(usize, usize), String> {
    // Start, Eichung und Übertragen können sich überschneiden
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    // `dir` darf der Ordner selbst sein oder der, in dem er liegen soll
    let there = shared_dir(dir);
    if !dir.is_dir() {
        return Err(format!("Abgleich-Ordner nicht erreichbar: {}", dir.display()));
    }
    let here = home().join("charts");
    let io = |e: std::io::Error| format!("Abgleich: {e}");
    std::fs::create_dir_all(&there).and_then(|()| std::fs::create_dir_all(&here)).map_err(io)?;
    let (mut got, mut put) = (0, 0);
    for n in 1..=MAX_SERIAL {
        let name = format!("{}.json", label(n));
        let (a, b) = (here.join(&name), there.join(&name));
        let (from, to, count) = match (a.exists(), b.exists()) {
            (false, false) => continue,
            (true, false) => (&a, &b, &mut put),
            (false, true) => (&b, &a, &mut got),
            (true, true) => {
                if parse(&a)?.0 == parse(&b)?.0 {
                    continue;
                }
                let t = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified());
                if t(&a).map_err(io)? >= t(&b).map_err(io)? { (&a, &b, &mut put) } else { (&b, &a, &mut got) }
            }
        };
        if parse(from)?.1.serial != n {
            return Err(format!("{}: Nummer passt nicht zum Dateinamen", from.display()));
        }
        if to.exists() {
            std::fs::copy(to, to.with_extension("json.bak")).map_err(io)?;
        }
        copy_dated(from, to).map_err(io)?;
        *count += 1;
    }
    let (g, p) = backup(&there).map_err(io)?;
    Ok((got + g, put + p))
}
/// Übernimmt eine einzelne Chart-Datei. Eine vorhandene andere Eichung wird nicht ersetzt.
pub fn import(p: &Path) -> Result<Chart, String> {
    let (b, c) = parse(p)?;
    let to = Chart::path(c.serial);
    if to.exists() && std::fs::read(&to).ok().as_deref() != Some(&b[..]) {
        return Err(format!("{} gibt es schon mit anderen Werten, nicht importiert", label(c.serial)));
    }
    c.save()?;
    Ok(c)
}

pub struct Rendered {
    pub rgb: image::RgbImage,
    /// `None` bei der Graukarte
    pub chart: Option<Chart>,
    /// Name, Soll, erwarteter Druck
    pub expect: Vec<(String, V3, V3)>,
}
/// Sucht die Geraetefarbe, deren Druck `target` am naechsten kommt.
/// `err`: am letzten Druck gemessener Fehler des Profils (gemessen minus Vorhersage).
fn search(predict: &dyn Fn([u8; 3]) -> Result<V3, String>, start: [u8; 3], target: V3, err: V3) -> Result<([u8; 3], V3), String> {
    let cost = |l: V3| (0..3).map(|k| (l[k] + err[k] - target[k]).powi(2) * if k == 0 { 1.0 } else { 2.25 }).sum::<f64>();
    let (mut c, mut best) = (start, predict(start)?);
    let mut step = 16;
    while step > 0 {
        let from = c;
        let mut moved = false;
        for n in 0..27 {
            let d = [n % 3 - 1, n / 3 % 3 - 1, n / 9 - 1];
            let q: [u8; 3] = std::array::from_fn(|k| (i32::from(from[k]) + d[k] * step).clamp(0, 255) as u8);
            let l = predict(q)?;
            if cost(l) < cost(best) - 1e-9 {
                (c, best, moved) = (q, l, true);
            }
        }
        if !moved {
            step /= 2;
        }
    }
    Ok((c, std::array::from_fn(|k| best[k] + err[k])))
}
/// Zeichnet das Chart in Geraetefarben (Profil eingerechnet) und sagt die Druckfarben voraus.
/// `base`: geeichter frueherer Druck, dessen gemessene Fehler vorab ausgeglichen werden.
/// `card`: statt des Charts eine einfarbige, neutrale Graukarte.
pub fn render(serial: u32, name: &str, printer: &str, icc: &Path, base: Option<&Chart>, card: bool) -> Result<Rendered, String> {
    if !(1..=MAX_SERIAL).contains(&serial) {
        return Err(format!("Seriennummer muss 1 bis {MAX_SERIAL} sein"));
    }
    let err = |e: craft_cms::CmsError| format!("ICC-Profil: {e}");
    let prof = Profile::parse(&std::fs::read(icc).map_err(|e| format!("{}: {e}", icc.display()))?).map_err(err)?;
    if prof.color_space != craft_cms::ColorSpace::Rgb {
        return Err("Das ICC-Profil muss ein RGB-Druckerprofil sein".into());
    }
    let lab = Builtin::LabD50.profile();
    let out = Transform::new(lab, &prof, Intent::RelativeColorimetric, false).map_err(err)?;
    let back = Transform::new(&prof, lab, Intent::RelativeColorimetric, false).map_err(err)?;
    let dev = |l: V3| -> Result<[u8; 3], String> {
        let mut o = [0f32; 3];
        out.eval(&[(l[0] / 100.0) as f32, ((l[1] + 128.0) / 255.0) as f32, ((l[2] + 128.0) / 255.0) as f32], &mut o).map_err(err)?;
        Ok(o.map(|v| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8))
    };
    let white = prof.media_white();
    // Vorhersage absolut farbmetrisch: Papierfarbe gehoert zur Druckfarbe
    let predict = |c: [u8; 3]| -> Result<V3, String> {
        let mut l = [0f32; 3];
        back.eval(&c.map(|v| f32::from(v) / 255.0), &mut l).map_err(err)?;
        let x = lab_xyz([f64::from(l[0]) * 100.0, f64::from(l[1]) * 255.0 - 128.0, f64::from(l[2]) * 255.0 - 128.0]);
        Ok(xyz_lab(std::array::from_fn(|k| x[k] * white[k] / D50[k])))
    };
    let mut errs: Vec<V3> = vec![];
    if let Some(b) = base {
        for (i, (_, soll)) in COLORS.iter().enumerate() {
            let p = predict(match b.device.get(i) { Some(d) => *d, None => dev(*soll)? })?;
            errs.push(std::array::from_fn(|k| b.patches[i].lab[k] - p[k]));
        }
    }
    // Fehler bei Grau: zwischen den sechs Graufeldern nach Helligkeit interpoliert
    let gray_err = |l: f64| -> V3 {
        let Some(b) = base else { return [0.0; 3] };
        let mut g: Vec<(f64, V3)> = (18..24).map(|i| (b.patches[i].lab[0], errs[i])).collect();
        g.sort_by(|a, b| a.0.total_cmp(&b.0));
        let i = g.iter().position(|v| v.0 >= l).unwrap_or(5).clamp(1, 5);
        let t = ((l - g[i - 1].0) / (g[i].0 - g[i - 1].0).max(1e-6)).clamp(0.0, 1.0);
        std::array::from_fn(|k| g[i - 1].1[k] * (1.0 - t) + g[i].1[k] * t)
    };
    // ohne Eichung: unveraendert ueber das Profil (relativ farbmetrisch)
    let solve = |soll: V3, e: V3| -> Result<([u8; 3], V3), String> {
        let c = dev(soll)?;
        if base.is_some() { search(&predict, c, soll, e) } else { Ok((c, predict(c)?)) }
    };
    if card {
        const L: V3 = [65.0, 0.0, 0.0];
        let (c, lab) = solve(L, gray_err(L[0]))?;
        let mut im = image::RgbImage::from_pixel(B as u32, H as u32, image::Rgb([255; 3]));
        for y in E..H - E {
            for x in E..B - E {
                im.put_pixel(x as u32, y as u32, image::Rgb(c));
            }
        }
        text(&mut im, "Graukarte neutral  L 65", (E + 20) as f64, (H - E - 40) as f64, 26.0, false);
        return Ok(Rendered { rgb: im, chart: None, expect: vec![("Graukarte".into(), L, lab)] });
    }
    let mut im = image::RgbImage::from_pixel(B as u32, H as u32, image::Rgb([255; 3]));
    let mut rect = |x: usize, y: usize, w: usize, h: usize, c: [u8; 3]| {
        for j in y..y + h {
            for i in x..x + w {
                im.put_pixel(i as u32, j as u32, image::Rgb(c));
            }
        }
    };
    let gray = solve([42.4, 0.0, 0.0], gray_err(42.4))?.0;
    for s in 0..2 {
        rect(s * HB + E, E, HB - 2 * E, H - 2 * E, gray);
        for (k, (x, y)) in [(E, E), (HB - E - M, E), (HB - E - M, H - E - M), (E, H - E - M)].into_iter().enumerate() {
            let x = x + s * HB;
            let (l, t) = (if k == 1 || k == 2 { Q } else { 0 }, if k > 1 { Q } else { 0 });
            rect(x - l, y - t, M + Q, M + Q, [255; 3]);
            rect(x, y, M, M, [0; 3]);
            let code = MARKER[(serial as usize - 1) * 8 + s * 4 + k];
            for b in 0..16 {
                if code >> (15 - b) & 1 == 1 {
                    rect(x + (b % 4 + 1) * Q, y + (b / 4 + 1) * Q, Q, Q, [255; 3]);
                }
            }
        }
    }
    for y in [E, H - E - 60] {
        rect(HB - 1, y, 2, 60, [0; 3]);
    }
    let (mut patches, mut device, mut expect) = (vec![], vec![], vec![]);
    for (i, (p, (n, soll))) in positions().iter().zip(COLORS).enumerate() {
        let (c, abs) = solve(soll, if i >= 18 { gray_err(soll[0]) } else { errs.get(i).copied().unwrap_or_default() })?;
        device.push(c);
        expect.push((format!("{}{} {n}", ["A", "B", "C", "D"][i / 6], i % 6 + 1), soll, abs));
        rect(p[0] as usize - 83, p[1] as usize - 83, PATCH, PATCH, c);
        patches.push(Patch { id: format!("{}{}", ["A", "B", "C", "D"][i / 6], i % 6 + 1), name: n.into(), lab: abs.map(|v| (v * 100.0).round() / 100.0) });
    }
    for (p, q) in positions().iter().zip(&patches) {
        text(&mut im, &format!("{} {}", q.id, q.name), p[0] - 83.0, p[1] + 86.0, 28.0, false);
    }
    for (s, t) in ["LINKS", "RECHTS"].into_iter().enumerate() {
        text(&mut im, t, (s * HB + HB / 2) as f64, (E + M / 2 - 17) as f64, 34.0, true);
        text(&mut im, &label(serial), (s * HB + HB / 2) as f64, (H - E - M / 2 - 21) as f64, 42.0, true);
    }
    let created = today();
    let chart = Chart { serial, name: name.into(), printer: printer.into(), profile: icc.file_name().unwrap_or_default().to_string_lossy().into(), created, reference: base.map_or("Vorhersage aus dem ICC-Profil (absolut farbmetrisch)".into(), |b| format!("Berechnet aus ICC-Profil und Eichung von {}, noch nicht nachgemessen", label(b.serial))), patches, gray: BTreeMap::new(), device };
    Ok(Rendered { rgb: sharpen(&im), chart: Some(chart), expect })
}
fn text(im: &mut image::RgbImage, s: &str, x: f64, y: f64, size: f32, center: bool) {
    let s = &nice(s);
    use ab_glyph::{Font, FontRef, ScaleFont};
    let Ok(f) = FontRef::try_from_slice(epaint_default_fonts::UBUNTU_LIGHT) else { return };
    let f = f.as_scaled(size);
    let w: f32 = s.chars().map(|c| f.h_advance(f.scaled_glyph(c).id)).sum();
    let mut px = x as f32 - if center { w / 2.0 } else { 0.0 };
    for c in s.chars() {
        let mut g = f.scaled_glyph(c);
        g.position = ab_glyph::point(px, y as f32 + f.ascent());
        px += f.h_advance(g.id);
        if let Some(o) = f.font.outline_glyph(g) {
            let b = o.px_bounds();
            o.draw(|i, j, a| {
                let (u, v) = (b.min.x as i32 + i as i32, b.min.y as i32 + j as i32);
                if u >= 0 && v >= 0 && (u as usize) < B && (v as usize) < H {
                    // duenne Schrift etwas kraeftigen
                    let a = (a * 1.6).min(1.0);
                    let p = im.get_pixel_mut(u as u32, v as u32);
                    p.0 = p.0.map(|q| (f32::from(q) * (1.0 - a) + 255.0 * a) as u8);
                }
            });
        }
    }
}
/// Kanten vorschaerfen, weil der Thermosublimationsdruck weich zeichnet. Flaechen bleiben unveraendert.
fn sharpen(im: &image::RgbImage) -> image::RgbImage {
    let blur = image::imageops::blur(im, 1.5);
    let mut out = im.clone();
    for (o, b) in out.pixels_mut().zip(blur.pixels()) {
        for k in 0..3 {
            let d = f32::from(o.0[k]) - f32::from(b.0[k]);
            if d.abs() > 1.0 {
                o.0[k] = (f32::from(o.0[k]) + 1.3 * d).clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}
pub fn save_png(im: &image::RgbImage, p: &Path) -> Result<(), String> {
    im.save_with_format(p, image::ImageFormat::Png).map_err(|e| e.to_string())
}
/// Heutiges Datum (UTC) als JJJJ-MM-TT.
pub fn today() -> String {
    let d = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() / 86400) as i64;
    date(d)
}
/// Tage seit 1970 -> JJJJ-MM-TT
/// 2026-12-25 -> 25.12.2026
pub fn date_de(s: &str) -> String {
    match s.split('-').collect::<Vec<_>>()[..] {
        [y, m, d] => format!("{d}.{m}.{y}"),
        _ => s.into(),
    }
}
pub fn date(days: i64) -> String {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:04}-{m:02}-{:02}", yoe + era * 400 + i64::from(m <= 2), doy - (153 * mp + 2) / 5 + 1)
}

// ---------- Druck: 1:1, ohne weiteres Farbmanagement ----------
#[cfg(windows)]
pub mod printing {
    use craft_winprint_gdi as gdi;
    pub use gdi::DevMode as Settings;
    pub fn printers() -> Vec<String> {
        gdi::printers().map(|v| v.into_iter().map(|p| p.name).collect()).unwrap_or_default()
    }
    pub fn dialog(printer: &str, cur: Option<&Settings>) -> Result<Option<Settings>, String> {
        let base = match cur {
            Some(c) => c.clone(),
            None => defaults(printer)?,
        };
        gdi::settings_dialog(printer, Some(&base), None).map_err(|e| e.to_string())
    }
    fn defaults(printer: &str) -> Result<Settings, String> {
        let d = gdi::user_settings(printer).or_else(|_| gdi::default_settings(printer)).map_err(|e| e.to_string())?;
        if !printer.to_uppercase().contains("SELPHY") {
            return Ok(d);
        }
        // Selphy: Postkarte (Formular 43), Hochformat
        let mut b = d.as_bytes().to_vec();
        let f = u32::from_le_bytes([b[72], b[73], b[74], b[75]]) | 3;
        b[72..76].copy_from_slice(&f.to_le_bytes());
        b[76..78].copy_from_slice(&1i16.to_le_bytes());
        b[78..80].copy_from_slice(&43i16.to_le_bytes());
        Settings::from_bytes(b).map_err(|e| e.to_string())
    }
    pub fn print(printer: &str, cur: Option<&Settings>, im: &image::RgbImage, title: &str) -> Result<String, String> {
        let set = match cur {
            Some(c) => c.clone(),
            None => defaults(printer)?,
        };
        let page = gdi::page(printer, Some(&set)).map_err(|e| e.to_string())?;
        let up = image::imageops::rotate270(im);
        let (w, h) = (f64::from(up.width()) * 0.24, f64::from(up.height()) * 0.24);
        // 3 mm Toleranz: die Postkarte ist 100 x 148 mm, der aeussere Rand des Charts ist weiss
        if page.paper.0 < w - 8.5 || page.paper.1 < h - 8.5 {
            return Err(format!("Papier zu klein: {:.0} x {:.0} mm eingestellt, 100 x 148 mm hochkant nötig", page.paper.0 * 0.3528, page.paper.1 * 0.3528));
        }
        let at = |p: f64, s: f64| if p > s + 15.0 { (p - s) / 2.0 } else { 0.0 };
        let job = gdi::Job { printer, settings: Some(&set), title, output_file: None, copies: 1, color_policy: gdi::ColorPolicy::ApplicationManaged, primitives: &[] };
        let img = gdi::RgbImage { width: up.width(), height: up.height(), data: up.as_raw() };
        let r = gdi::print(&job, &img, (at(page.paper.0, w), at(page.paper.1, h), w, h)).map_err(|e| e.to_string())?;
        Ok(format!("Gesendet mit {} dpi", r.dpi.0))
    }
}
#[cfg(not(windows))]
pub mod printing {
    use std::process::Command;
    #[derive(Clone)]
    pub struct Settings;
    pub fn printers() -> Vec<String> {
        Command::new("lpstat").arg("-e").output().map(|o| String::from_utf8_lossy(&o.stdout).lines().map(str::to_owned).collect()).unwrap_or_default()
    }
    pub fn dialog(_: &str, _: Option<&Settings>) -> Result<Option<Settings>, String> {
        Err("Papier und Ränder in den Systemeinstellungen des Druckers wählen".into())
    }
    pub fn print(printer: &str, _: Option<&Settings>, im: &image::RgbImage, title: &str) -> Result<String, String> {
        let p = std::env::temp_dir().join(format!("{title}.png"));
        super::save_png(&image::imageops::rotate270(im), &p)?;
        let o = Command::new("lp").args(["-d", printer, "-t", title, "-o", "ppi=300"]).arg(&p).output().map_err(|e| e.to_string())?;
        if o.status.success() { Ok(String::from_utf8_lossy(&o.stdout).trim().into()) } else { Err(String::from_utf8_lossy(&o.stderr).trim().into()) }
    }
}
