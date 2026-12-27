//! Test charts: layout, calibration data (JSON), print file with the ICC profile applied, printing.
use crate::core::{D50, V3, lab_xyz, xyz_lab};
use crate::marker::MARKER;
use craft_cms::{Builtin, Intent, Profile, Transform};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

// dimensions in px at 300 dpi
pub const B: usize = 1748;
pub const H: usize = 1181;
pub const HB: usize = B / 2;
/// marker edge, margin, quiet zone, patch edge
pub const M: usize = 96;
pub const E: usize = 47;
const Q: usize = 16;
pub const PATCH: usize = 166;
pub const MAX_SERIAL: u32 = 125;

/// Name and target Lab, in patch order A1..D6.
const COLORS: [(&str, V3); 24] = [
    ("Red", [45., 48., 28.]), ("Yellow", [80., 3., 62.]), ("Cyan", [55., -24., -22.]), ("Orange", [63., 30., 52.]), ("Green", [52., -36., 28.]), ("Blue", [35., 8., -38.]),
    ("Magenta", [48., 46., -12.]), ("Yellow-green", [70., -22., 48.]), ("Pink", [72., 24., 6.]), ("Violet", [35., 24., -28.]), ("Turquoise", [68., -28., 0.]), ("Light blue", [72., -6., -20.]),
    ("Light skin", [78., 12., 17.]), ("Dark skin", [38., 13., 15.]), ("Sky", [52., -4., -22.]), ("Medium skin", [64., 15., 20.]), ("Foliage", [42., -14., 22.]), ("Brown", [34., 16., 24.]),
    ("White 95", [95., 0., 0.]), ("Gray 65", [65., 0., 0.]), ("Gray 35", [35., 0., 0.]), ("Gray 80", [80., 0., 0.]), ("Gray 50", [50., 0., 0.]), ("Gray 20", [20., 0., 0.]),
];
/// Patch centers in chart px.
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
    /// Actual printed color, Lab D50/2°
    pub lab: V3,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Chart {
    pub serial: u32,
    pub name: String,
    pub printer: String,
    pub profile: String,
    pub created: String,
    /// Where the Lab values come from
    pub reference: String,
    pub patches: Vec<Patch>,
    /// Gray patches relative to the neutral reference: [R/G, B/G]
    #[serde(default)]
    pub gray: BTreeMap<String, [f64; 2]>,
    /// Printed device colors per patch. Empty: target colors through the profile, uncorrected.
    #[serde(default)]
    pub device: Vec<[u8; 3]>,
}
/// Serial number 0 is the 24-patch ColorChecker (Passport Photo 2, Classic, Mini).
pub const PASSPORT: u32 = 0;
/// Manufacturer values from November 2014, Lab D50/2° (X-Rite, via colour-science).
const CLASSIC: [(&str, V3); 24] = [
    ("Dark skin", [37.54, 14.37, 14.92]), ("Light skin", [64.66, 19.27, 17.5]), ("Blue sky", [49.32, -3.82, -22.54]), ("Foliage", [43.46, -12.74, 22.72]), ("Blue flower", [54.94, 9.61, -24.79]), ("Bluish green", [70.48, -32.26, -0.37]),
    ("Orange", [62.73, 35.83, 56.5]), ("Purplish blue", [39.43, 10.75, -45.17]), ("Moderate red", [50.57, 48.64, 16.67]), ("Purple", [30.1, 22.54, -20.87]), ("Yellow green", [71.77, -24.13, 58.19]), ("Orange yellow", [71.51, 18.24, 67.37]),
    ("Blue", [28.37, 15.42, -49.8]), ("Green", [54.38, -39.72, 32.27]), ("Red", [42.43, 51.05, 28.62]), ("Yellow", [81.8, 2.67, 80.41]), ("Magenta", [50.63, 51.28, -14.12]), ("Cyan", [49.57, -29.71, -28.32]),
    ("White 9.5", [95.19, -1.03, 2.93]), ("Neutral 8", [81.29, -0.57, 0.44]), ("Neutral 6.5", [66.89, -0.75, -0.06]), ("Neutral 5", [50.76, -0.13, 0.14]), ("Neutral 3.5", [35.63, -0.46, -0.48]), ("Black 2", [20.64, 0.07, -0.46]),
];
pub fn passport() -> Chart {
    let patches: Vec<Patch> = CLASSIC.iter().enumerate().map(|(i, (n, lab))| Patch { id: format!("{}{}", ["A", "B", "C", "D"][i / 6], i % 6 + 1), name: (*n).into(), lab: *lab }).collect();
    // Neutral 8 / 6.5 / 5 are spectrally flat; their small residual color is divided out
    let gray = residual(&patches[19..22]);
    Chart { serial: PASSPORT, name: "ColorChecker Passport Photo 2 / Classic 24".into(), printer: "Calibrite / X-Rite".into(), profile: "no printer profile".into(), created: "made since November 2014".into(), reference: "Manufacturer values".into(), patches, gray, device: vec![] }
}
/// The 24 standard colors of a Datacolor SpyderCheckr. The SpyderCheckr 24 and the right half of the SpyderCheckr and
/// SpyderCheckr Photo carry the same patches in the same places.
pub const SPYDER: u32 = 1000;
/// Manufacturer values "SpyderCheckr Color Data V2" (2018). The card stands upright with columns E to H and rows 1 to 6;
/// here it lies on its side, so that the grays are the last row as on the ColorChecker.
const CHECKR: [(&str, V3); 24] = [
    ("Aqua", [70.19, -31.85, 1.98]), ("Lavender", [54.38, 8.84, -25.71]), ("Evergreen", [42.03, -15.78, 22.93]), ("Steel blue", [48.82, -5.11, -23.08]), ("Light skin", [65.1, 18.14, 18.68]), ("Dark skin", [36.13, 14.15, 15.78]),
    ("Orange", [60.94, 38.21, 61.31]), ("Blueprint", [37.8, 7.3, -43.04]), ("Pink", [49.81, 48.5, 15.76]), ("Violet", [28.88, 19.36, -24.48]), ("Apple green", [72.45, -23.57, 60.47]), ("Sunflower", [71.65, 23.74, 72.28]),
    ("Cyan", [47.12, -32.52, -28.75]), ("Magenta", [50.49, 53.45, -13.55]), ("Yellow", [83.61, 3.36, 87.02]), ("Red", [41.05, 60.75, 31.17]), ("Green", [54.14, -40.76, 34.75]), ("Blue", [24.75, 13.78, -49.48]),
    ("Card white", [96.04, 2.16, 2.6]), ("20 % gray", [80.44, 1.17, 2.05]), ("40 % gray", [65.52, 0.69, 1.86]), ("60 % gray", [49.62, 0.58, 1.56]), ("80 % gray", [33.55, 0.35, 1.4]), ("Card black", [16.91, 1.43, -0.81]),
];
pub fn spyder() -> Chart {
    let patches: Vec<Patch> = CHECKR.iter().enumerate().map(|(i, (n, lab))| Patch { id: format!("{}{}", ["H", "G", "F", "E"][i / 6], i % 6 + 1), name: (*n).into(), lab: *lab }).collect();
    let gray = residual(&patches[19..22]);
    Chart { serial: SPYDER, name: "SpyderCheckr, SpyderCheckr 24 / Photo".into(), printer: "Datacolor".into(), profile: "no printer profile".into(), created: "columns E to H".into(), reference: "Manufacturer values, version 2".into(), patches, gray, device: vec![] }
}
/// Small color cast of gray patches according to their reference values: [R/G, B/G]
fn residual(p: &[Patch]) -> BTreeMap<String, [f64; 2]> {
    p.iter().map(|p| { let c = crate::core::lab_rgb(p.lab); (p.id.clone(), [c[0] / c[1], c[2] / c[1]]) }).collect()
}
/// Purchased charts: known colors, no number, no markers
pub fn factory() -> [Chart; 2] {
    [passport(), spyder()]
}
pub fn is_factory(serial: u32) -> bool {
    serial == PASSPORT || serial == SPYDER
}
/// Purchased charts first, then the prints by number
pub fn rank(serial: u32) -> (bool, u32) {
    (!is_factory(serial), serial)
}
/// Texts and file names of versions before 1.0, which were German.
const OLD_TEXT: &[(&str, &str)] = &[
    ("geschaetzt (Pantone-Faecher + PTFE)", "Estimated with a color fan and neutral gray"), ("Aus Pantone-Fächer, über", "From a color fan, transferred via"), (" übertragen (", " ("),
    ("Neutralgrau als Weißbezug", "neutral gray as white reference"), ("Berechnet aus ICC-Profil und Eichung von", "Computed from the ICC profile and the calibration of"),
    ("Vorhersage aus dem ICC-Profil (absolut farbmetrisch)", "Predicted from the ICC profile (absolute colorimetric)"), (", noch nicht nachgemessen", ", not yet measured"),
    ("Am ColorChecker Passport gemessen", "Measured against a ColorChecker Passport"), ("Graufelder am PTFE gemessen", "gray patches measured against neutral gray"), ("Graufelder am Neutralgrau gemessen", "gray patches measured against neutral gray"),
    ("Gelbgruen", "Yellow-green"), ("Hellblau", "Light blue"), ("Haut hell", "Light skin"), ("Haut dunkel", "Dark skin"), ("Haut mittel", "Medium skin"), ("Tuerkis", "Turquoise"), ("Violett", "Violet"), ("Himmel", "Sky"),
    ("Laub", "Foliage"), ("Braun", "Brown"), ("Rosa", "Pink"), ("Rot", "Red"), ("Gelb", "Yellow"), ("Gruen", "Green"), ("Blau", "Blue"), ("Weiss 95", "White 95"), ("Grau ", "Gray "),
    ("kein Druckprofil", "no printer profile"), ("Testwerte", "Test values"), ("PTFE", "neutral gray"),
];
// kept apart because Windows ignores upper and lower case
const OLD_LIBRARY: &[(&str, &str)] = &[("eichfotos", "calibration-photos"), ("profile", "profiles"), ("einstellungen.json", "settings.json"), ("zuordnung.json", "scenes.json"), ("protokoll.txt", "log.txt"), ("abgleich-ordner.txt", "backup-folder.txt")];
const OLD_BACKUP: &[(&str, &str)] = &[("Eichfotos", PHOTOS), ("Kameraprofile", PROFILES), ("Einstellungen", STATE)];
impl Chart {
    fn english(mut self) -> Chart {
        let t = |s: &str| OLD_TEXT.iter().fold(s.to_string(), |s, (a, b)| s.replace(a, b));
        self.reference = t(&self.reference);
        self.patches.iter_mut().for_each(|p| p.name = t(&p.name));
        self
    }
}
/// Gives files and folders from versions before 1.0 their current names. Nothing is overwritten.
fn rename_old(dir: &Path, names: &[(&str, &str)]) {
    for (a, b) in names {
        let (a, b) = (dir.join(a), dir.join(b));
        if a.exists() && !b.exists() {
            let _ = std::fs::rename(a, b);
        }
    }
}
/// Brings the library and the texts of its charts up to date.
pub fn upgrade_library() {
    if home().exists() {
        rename_old(&home(), OLD_LIBRARY);
    }
}
pub fn label(serial: u32) -> String {
    if serial == PASSPORT {
        return "Passport".into();
    }
    if serial == SPYDER {
        return "SpyderCheckr".into();
    }
    format!("FT-{serial:04}")
}

/// Copy of the photo a chart was calibrated with: "calibration-photos/FT-0002 IMG_0001.NEF".
pub fn gauge_photo(serial: u32) -> Option<PathBuf> {
    let pre = format!("{} ", label(serial));
    std::fs::read_dir(home().join("calibration-photos")).ok()?.flatten().map(|e| e.path()).find(|p| {
        let raw = p.extension().is_some_and(|x| crate::scene::RAW_EXT.iter().any(|r| x.eq_ignore_ascii_case(r)));
        raw && p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(&pre))
    })
}
/// File name of the photo without the chart number in front of the copy.
pub fn photo_name(p: &Path) -> String {
    let n = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
    match n.split_once(' ') {
        Some((a, b)) if p.parent() == Some(&home().join("calibration-photos")) && a.starts_with("FT-") => b.into(),
        _ => n,
    }
}
/// Is `p` the calibration photo of this chart, or the original it was copied from?
pub fn is_gauge(p: &Path, gauge: &Path) -> bool {
    let size = |f: &Path| std::fs::metadata(f).map(|m| m.len()).ok();
    p == gauge || (photo_name(p) == photo_name(gauge) && size(p).is_some() && size(p) == size(gauge))
}
/// Keeps the calibration photo on this computer. The copy from this chart's previous calibration is replaced.
pub fn keep_photo(serial: u32, from: &Path) -> Result<(), String> {
    let (dir, old) = (home().join("calibration-photos"), gauge_photo(serial));
    let to = dir.join(format!("{} {}", label(serial), photo_name(from)));
    if to == from {
        return Ok(());
    }
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let tmp = to.with_extension("part");
    std::fs::copy(from, &tmp).and_then(|_| std::fs::rename(&tmp, &to)).map_err(|e| e.to_string())?;
    if let Some(o) = old.filter(|o| *o != to) {
        let _ = std::fs::remove_file(o);
    }
    Ok(())
}
/// The library folder: FARBTREU_HOME, else the location chosen at first start, else Documents/Farbtreu.
pub fn home() -> PathBuf {
    let chosen = || std::fs::read_to_string(location_file()?).ok().map(|s| PathBuf::from(s.trim())).filter(|p| p.is_absolute());
    std::env::var_os("FARBTREU_HOME").map(PathBuf::from).or_else(chosen).unwrap_or_else(|| dirs::document_dir().or_else(dirs::home_dir).unwrap_or_default().join("Farbtreu"))
}
/// Remembers the location chosen at first start, outside the library itself.
fn location_file() -> Option<PathBuf> {
    Some(dirs::config_dir()?.join("Farbtreu").join("library.txt"))
}
/// The library folder for a folder picked by the user: the folder itself if it is empty or already a library, else a subfolder.
pub fn library_in(dir: &Path) -> PathBuf {
    let own = dir.file_name().is_some_and(|n| n == "Farbtreu") || dir.join("charts").is_dir() || entries(dir).next().is_none();
    if own { dir.into() } else { dir.join("Farbtreu") }
}
/// Creates the library in `dir` and remembers the location.
pub fn set_home(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir.join("charts"))?;
    if std::env::var_os("FARBTREU_HOME").is_none() {
        let f = location_file().ok_or_else(|| std::io::Error::other("no settings folder"))?;
        f.parent().map_or(Ok(()), std::fs::create_dir_all)?;
        std::fs::write(f, dir.display().to_string())?;
    }
    Ok(())
}
impl Chart {
    /// Best patch for the white balance eyedropper: smallest maximum deviation among the middle gray patches.
    /// White 95 clips too easily, gray 20 is too dark. Returns the patch index and the deviation in percent.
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
        std::fs::write(&p, serde_json::to_string_pretty(self).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        // always newer than the last deletion of this number
        let pre = format!("{} ", label(self.serial));
        let last = entries(&deleted()).filter(|f| f.extension().is_some_and(|e| e == "json") && f.file_name().is_some_and(|n| n.to_string_lossy().starts_with(&pre))).filter_map(|f| std::fs::metadata(f).and_then(|m| m.modified()).ok()).max();
        if let Some(t) = last.filter(|t| *t >= std::time::SystemTime::now()) {
            std::fs::File::options().write(true).open(&p).and_then(|f| f.set_modified(t + std::time::Duration::from_secs(1))).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
    /// Keeps the stored version as .json.bak before a new calibration replaces it
    pub fn keep_old(&self) {
        let p = Self::path(self.serial);
        let _ = std::fs::copy(&p, p.with_extension("json.bak"));
    }
}
pub fn load_all() -> Result<Vec<Chart>, String> {
    std::fs::create_dir_all(home().join("charts")).map_err(|e| e.to_string())?;
    let mut v = factory().to_vec();
    for e in std::fs::read_dir(home().join("charts")).map_err(|e| e.to_string())?.flatten() {
        let p = e.path();
        if p.extension().is_some_and(|x| x == "json") {
            let c: Chart = std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|s| serde_json::from_str(&s).map_err(|e| e.to_string())).map_err(|e| format!("{}: {e}", p.display()))?;
            if c.patches.len() != 24 {
                return Err(format!("{}: expected 24 patches", p.display()));
            }
            if !is_factory(c.serial) {
                v.push(c.english());
            }
        }
    }
    v.sort_by_key(|c| rank(c.serial));
    Ok(v)
}

// ---------- backup ----------
fn sync_file() -> PathBuf {
    home().join("backup-folder.txt")
}
pub fn sync_dir() -> Option<PathBuf> {
    std::fs::read_to_string(sync_file()).ok().map(|s| PathBuf::from(s.trim())).filter(|p| !p.as_os_str().is_empty())
}
pub fn set_sync_dir(p: Option<&Path>) -> std::io::Result<()> {
    std::fs::create_dir_all(home())?;
    std::fs::write(sync_file(), p.map_or(String::new(), |p| p.display().to_string()))
}
const SHARED: &str = "Farbtreu Charts";
// subfolders of the backup
const PHOTOS: &str = "Calibration photos";
const PROFILES: &str = "Camera profiles";
const STATE: &str = "Settings";
const DELETED: &str = "Deleted charts";
/// Deleted charts of this library. Each file `FT-0004 <time>.json` also tells the backup and other computers
/// that everything with this number that is older than the file is gone.
fn deleted() -> PathBuf {
    home().join("deleted")
}
/// Moves chart file, its predecessor and calibration photo with number `n` from a library or backup to `to`, if they are older than `t`.
fn bury(n: u32, charts: &Path, photos: &Path, to: &Path, t: std::time::SystemTime, stamp: &str) -> std::io::Result<bool> {
    let p = charts.join(format!("{}.json", label(n)));
    if !p.exists() || std::fs::metadata(&p)?.modified()? > t {
        return Ok(false);
    }
    std::fs::create_dir_all(to)?;
    let free = |name: String| (0..).map(|i| to.join(if i == 0 { name.clone() } else { format!("{i} {name}") })).find(|q| !q.exists()).unwrap_or_default();
    // photos first: if one is in use, the chart stays and the next attempt continues
    let pre = format!("{} ", label(n));
    for f in entries(photos).filter(|f| f.file_name().is_some_and(|x| x.to_string_lossy().starts_with(&pre))) {
        let name = f.file_name().unwrap_or_default().to_string_lossy().replacen(&pre, &format!("{pre}{stamp} "), 1);
        std::fs::rename(&f, free(name))?;
    }
    let bak = p.with_extension("json.bak");
    if bak.exists() {
        std::fs::rename(&bak, free(format!("{pre}{stamp}.json.bak")))?;
    }
    let q = to.join(format!("{pre}{stamp}.json"));
    if !q.exists() {
        std::fs::rename(&p, &q)?;
    } else if std::fs::read(&q)? == std::fs::read(&p)? {
        std::fs::remove_file(&p)?;
    } else {
        // another state of the chart, no mark of its own
        std::fs::rename(&p, free(format!("{pre}{stamp} other.json.bak")))?;
    }
    Ok(true)
}
/// Deletes a chart from the library. Its files stay in the folder "deleted", the number stays reserved.
pub fn delete(serial: u32) -> Result<(), String> {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let io = |e: std::io::Error| format!("Delete: {e}");
    if is_factory(serial) {
        return Err("Purchased charts are built in".into());
    }
    // a chart from a computer whose clock is ahead must not outlive its deletion
    let now = std::fs::metadata(Chart::path(serial)).and_then(|m| m.modified()).map_or(std::time::SystemTime::now(), |t| t.max(std::time::SystemTime::now()));
    let s = now.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let stamp = format!("{} {:02}{:02}{:02}", date((s / 86400) as i64), s / 3600 % 24, s / 60 % 60, s % 60);
    if bury(serial, &home().join("charts"), &home().join("calibration-photos"), &deleted(), now, &stamp).map_err(io)? {
        // the date of the file is the time of the deletion
        std::fs::File::options().write(true).open(deleted().join(format!("{} {stamp}.json", label(serial)))).and_then(|f| f.set_modified(now)).map_err(io)?;
    }
    Ok(())
}
/// Numbers of deleted charts. Their prints and photos may still be around.
pub fn retired() -> Vec<u32> {
    let mut v: Vec<u32> = entries(&deleted()).filter(|p| p.extension().is_some_and(|e| e == "json")).filter_map(|p| p.file_stem()?.to_str()?.split_once(' ')?.0.strip_prefix("FT-")?.parse().ok()).collect();
    v.sort_unstable();
    v.dedup();
    v
}
/// Number for the next print: the lowest one never used. Only when all are used up, that of a deleted chart.
pub fn next_serial(used: &[u32], retired: &[u32]) -> u32 {
    let free = |also: &[u32]| (1..=MAX_SERIAL).find(|s| !used.contains(s) && !also.contains(s));
    free(retired).or_else(|| free(&[])).unwrap_or(MAX_SERIAL)
}
/// Exchanges the deletions with the backup and carries them out on both sides.
fn sync_deleted(there: &Path) -> std::io::Result<()> {
    let marks = |d: &Path| entries(d).filter(|p| p.extension().is_some_and(|e| e == "json")).collect::<Vec<_>>();
    let far = there.join(DELETED);
    for (a, b) in [(deleted(), far.clone()), (far.clone(), deleted())] {
        for p in marks(&a) {
            let q = b.join(p.file_name().unwrap_or_default());
            if !q.exists() {
                std::fs::create_dir_all(&b)?;
                copy_dated(&p, &q)?;
            }
        }
    }
    for p in marks(&deleted()) {
        let name = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let Some((ft, stamp)) = name.split_once(' ') else { continue };
        let Some(n) = ft.strip_prefix("FT-").and_then(|n| n.parse().ok()).filter(|n| (1..=MAX_SERIAL).contains(n)) else { continue };
        let t = std::fs::metadata(&p)?.modified()?;
        bury(n, &home().join("charts"), &home().join("calibration-photos"), &deleted(), t, stamp)?;
        bury(n, there, &there.join(PHOTOS), &far, t, stamp)?;
    }
    Ok(())
}
/// Start-up, calibration, deletion and transfer may overlap.
static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
fn entries(dir: &Path) -> impl Iterator<Item = PathBuf> {
    std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path())
}
fn folders(dir: &Path) -> Vec<PathBuf> {
    entries(dir).filter(|p| p.is_dir()).collect()
}
fn files_below(dir: &Path, depth: usize) -> Vec<PathBuf> {
    entries(dir).flat_map(|p| if !p.is_dir() { vec![p] } else if depth > 0 { files_below(&p, depth - 1) } else { vec![] }).collect()
}
/// Copies `a` to `b` if `b` is missing or older. Compares only the dates, so that files which
/// exist only in the cloud do not have to be downloaded.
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
/// Backs up calibration photos, camera profiles and settings next to the charts and fetches what is missing here.
fn backup(there: &Path) -> std::io::Result<(usize, usize)> {
    let (mut got, mut put) = (0, 0);
    let name = |p: &Path| p.file_name().unwrap_or_default().to_os_string();
    let is = |p: &Path, x: &str| p.extension().is_some_and(|e| e == x);
    rename_old(there, OLD_BACKUP);
    folders(&there.join(STATE)).iter().for_each(|d| rename_old(d, OLD_LIBRARY));
    // calibration photos: the local one wins; if there is none, the most recent one from the backup
    for p in entries(&home().join("calibration-photos")).filter(|p| !is(p, "part") && !is(p, "new")) {
        put += usize::from(copy_newer(&p, &there.join(PHOTOS).join(name(&p)))?);
    }
    for n in (1..=MAX_SERIAL).filter(|n| Chart::path(*n).exists() && gauge_photo(*n).is_none()) {
        let pre = format!("{} ", label(n));
        let best = entries(&there.join(PHOTOS)).filter(|p| !is(p, "new") && name(p).to_string_lossy().starts_with(&pre)).max_by_key(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok());
        if let Some(p) = best {
            got += usize::from(copy_newer(&p, &home().join("calibration-photos").join(name(&p)))?);
        }
    }
    // camera profiles in both directions; fetched ones are also installed where the raw editor finds them
    let own = home().join("profiles");
    for p in entries(&own).filter(|p| is(p, "dcp")) {
        put += usize::from(copy_newer(&p, &there.join(PROFILES).join(name(&p)))?);
    }
    for p in entries(&there.join(PROFILES)).filter(|p| is(p, "dcp")) {
        if copy_newer(&p, &own.join(name(&p)))? {
            copy_newer(&p, &crate::scene::profile_dir().join(name(&p)))?;
            got += 1;
        }
    }
    // settings belong to the computer: backup only, one folder per computer
    let pc = std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_else(|_| if cfg!(target_os = "macos") { "Mac" } else { "Computer" }.into());
    for f in ["settings.json", "scenes.json", "log.txt"] {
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
/// The folder that holds the chart files: `dir` if it already is that folder, otherwise the subfolder in it.
pub fn shared_dir(dir: &Path) -> PathBuf {
    if dir.file_name().is_some_and(|n| n == SHARED) || !chart_files(dir).is_empty() { dir.into() } else { dir.join(SHARED) }
}
/// Moves the backup folder to `parent`. The old one is only emptied once everything is at the new place.
pub fn move_shared(from: &Path, parent: &Path) -> Result<PathBuf, String> {
    let to = shared_dir(parent);
    let io = |e: std::io::Error| format!("Move: {e}");
    if to == from || to.starts_with(from) {
        return Err("The folder is already there".into());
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
    // whatever differs at the destination stays at the old place
    for p in old {
        let q = to.join(p.strip_prefix(from).unwrap_or(&p));
        if std::fs::read(&p).ok().is_some_and(|b| std::fs::read(&q).ok() == Some(b)) {
            std::fs::remove_file(&p).map_err(io)?;
        }
    }
    // removes empty folders only
    for d in [PHOTOS, PROFILES, STATE, DELETED].iter().flat_map(|n| folders(&from.join(n)).into_iter().chain([from.join(n)])) {
        let _ = std::fs::remove_dir(d);
    }
    let _ = std::fs::remove_dir(from);
    Ok(to)
}
/// Looks near the old place for a backup folder that was moved outside the app.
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
        return Err(format!("{}: not a valid chart file", p.display()));
    }
    Ok((b, c))
}
fn copy_dated(a: &Path, b: &Path) -> std::io::Result<()> {
    // write next to it first: an interrupted copy leaves no partial file behind
    let t = b.with_extension("new");
    std::fs::write(&t, std::fs::read(a)?)?;
    std::fs::File::options().write(true).open(&t)?.set_modified(std::fs::metadata(a)?.modified()?)?;
    std::fs::rename(t, b)
}
/// Syncs the chart files in both directions. The newer one wins, the older one stays as .bak. Charts deleted in the app are moved to a folder for deleted charts on both sides.
/// Returns (fetched, stored).
pub fn sync(dir: &Path) -> Result<(usize, usize), String> {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    // `dir` may be the folder itself or the one that should contain it
    let there = shared_dir(dir);
    if !dir.is_dir() {
        return Err(format!("Backup folder not reachable: {}", dir.display()));
    }
    let here = home().join("charts");
    let io = |e: std::io::Error| format!("Backup: {e}");
    std::fs::create_dir_all(&there).and_then(|()| std::fs::create_dir_all(&here)).map_err(io)?;
    sync_deleted(&there).map_err(io)?;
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
            return Err(format!("{}: the serial number does not match the file name", from.display()));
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
/// Imports a single chart file. An existing, different calibration is not replaced.
pub fn import(p: &Path) -> Result<Chart, String> {
    let (b, c) = parse(p)?;
    let c = c.english();
    let to = Chart::path(c.serial);
    if to.exists() && std::fs::read(&to).ok().as_deref() != Some(&b[..]) {
        return Err(format!("{} already exists with different values, not imported", label(c.serial)));
    }
    c.save()?;
    Ok(c)
}

pub struct Rendered {
    pub rgb: image::RgbImage,
    /// `None` for the gray card
    pub chart: Option<Chart>,
    /// Name, target, expected print
    pub expect: Vec<(String, V3, V3)>,
    /// For a photo lab: the file is in Adobe RGB and carries this profile. `None`: device colors for your own printer.
    pub embed: Option<Vec<u8>>,
}
impl Rendered {
    pub fn save_png(&self, p: &Path) -> Result<(), String> {
        use image::{ImageEncoder, codecs::png::PngEncoder};
        let mut out = std::io::BufWriter::new(std::fs::File::create(p).map_err(|e| format!("{}: {e}", p.display()))?);
        let mut e = PngEncoder::new(&mut out);
        if let Some(icc) = &self.embed {
            e.set_icc_profile(icc.clone()).map_err(|e| e.to_string())?;
        }
        e.write_image(self.rgb.as_raw(), self.rgb.width(), self.rgb.height(), image::ExtendedColorType::Rgb8).map_err(|e| e.to_string())?;
        std::io::Write::flush(&mut out).map_err(|e| e.to_string())
    }
}
/// CMYK profiles belong to a photo lab or print shop, a printer on the desk is addressed in RGB.
pub fn is_cmyk(icc: &Path) -> bool {
    std::fs::read(icc).is_ok_and(|b| b.get(16..20) == Some(b"CMYK"))
}
/// Name of the profile as stored in the chart. A calibration only fits prints made the same way.
pub fn profile_name(icc: &Path, lab: bool) -> String {
    format!("{}{}", icc.file_name().unwrap_or_default().to_string_lossy(), if lab { " (photo lab)" } else { "" })
}
/// Finds the device color whose print comes closest to `target`.
/// `err`: error of the profile measured on the last print (measured minus predicted).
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
/// Draws the chart in device colors (profile applied) and predicts the printed colors.
/// `base`: an earlier, calibrated print whose measured errors are compensated in advance.
/// `card`: a plain neutral gray card instead of the chart.
/// `lab`: a photo lab prints the file. It converts to its printer itself, so the file is in Adobe RGB and the profile only predicts the result.
pub fn render(serial: u32, name: &str, printer: &str, icc: &Path, base: Option<&Chart>, card: bool, lab: bool) -> Result<Rendered, String> {
    if !(1..=MAX_SERIAL).contains(&serial) {
        return Err(format!("The serial number must be between 1 and {MAX_SERIAL}"));
    }
    let err = |e: craft_cms::CmsError| format!("ICC profile: {e}");
    let prof = Profile::parse(&std::fs::read(icc).map_err(|e| format!("{}: {e}", icc.display()))?).map_err(err)?;
    match prof.color_space {
        craft_cms::ColorSpace::Rgb => {}
        craft_cms::ColorSpace::Cmyk if lab => {}
        craft_cms::ColorSpace::Cmyk => return Err("This is a CMYK profile. Choose “Photo lab”".into()),
        _ => return Err("The ICC profile must be an RGB or CMYK printer profile".into()),
    }
    let pcs = Builtin::LabD50.profile();
    // colors of the file: Adobe RGB for a lab, otherwise directly those of the printer
    let file = if lab { Builtin::AdobeRgbCompat.profile() } else { &prof };
    let out = Transform::new(pcs, file, Intent::RelativeColorimetric, false).map_err(err)?;
    let to_lab = if lab { Some(Transform::new(file, &prof, Intent::RelativeColorimetric, true).map_err(err)?) } else { None };
    let back = Transform::new(&prof, pcs, Intent::RelativeColorimetric, false).map_err(err)?;
    let embed = lab.then(|| file.to_bytes().to_vec());
    let dev = |l: V3| -> Result<[u8; 3], String> {
        let mut o = [0f32; 3];
        out.eval(&[(l[0] / 100.0) as f32, ((l[1] + 128.0) / 255.0) as f32, ((l[2] + 128.0) / 255.0) as f32], &mut o).map_err(err)?;
        Ok(o.map(|v| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8))
    };
    let white = prof.media_white();
    // absolute colorimetric prediction: the paper color is part of the printed color
    let predict = |c: [u8; 3]| -> Result<V3, String> {
        let mut l = [0f32; 3];
        let c = c.map(|v| f32::from(v) / 255.0);
        if let Some(t) = &to_lab {
            let mut d = vec![0f32; prof.channels()];
            t.eval(&c, &mut d).map_err(err)?;
            back.eval(&d, &mut l).map_err(err)?;
        } else {
            back.eval(&c, &mut l).map_err(err)?;
        }
        let x = lab_xyz([f64::from(l[0]) * 100.0, f64::from(l[1]) * 255.0 - 128.0, f64::from(l[2]) * 255.0 - 128.0]);
        Ok(xyz_lab(std::array::from_fn(|k| x[k] * white[k] / D50[k])))
    };
    let mut errs: Vec<V3> = vec![];
    if let Some(b) = base {
        for (i, (_, want)) in COLORS.iter().enumerate() {
            let p = predict(match b.device.get(i) { Some(d) => *d, None => dev(*want)? })?;
            errs.push(std::array::from_fn(|k| b.patches[i].lab[k] - p[k]));
        }
    }
    // error for gray: interpolated by lightness between the six gray patches
    let gray_err = |l: f64| -> V3 {
        let Some(b) = base else { return [0.0; 3] };
        let mut g: Vec<(f64, V3)> = (18..24).map(|i| (b.patches[i].lab[0], errs[i])).collect();
        g.sort_by(|a, b| a.0.total_cmp(&b.0));
        let i = g.iter().position(|v| v.0 >= l).unwrap_or(5).clamp(1, 5);
        let t = ((l - g[i - 1].0) / (g[i].0 - g[i - 1].0).max(1e-6)).clamp(0.0, 1.0);
        std::array::from_fn(|k| g[i - 1].1[k] * (1.0 - t) + g[i].1[k] * t)
    };
    // without calibration: straight through the profile (relative colorimetric)
    let solve = |want: V3, e: V3| -> Result<([u8; 3], V3), String> {
        let c = dev(want)?;
        if base.is_some() { search(&predict, c, want, e) } else { Ok((c, predict(c)?)) }
    };
    if card {
        const L: V3 = [65.0, 0.0, 0.0];
        let (c, seen) = solve(L, gray_err(L[0]))?;
        let mut im = image::RgbImage::from_pixel(B as u32, H as u32, image::Rgb([255; 3]));
        for y in E..H - E {
            for x in E..B - E {
                im.put_pixel(x as u32, y as u32, image::Rgb(c));
            }
        }
        text(&mut im, "Gray card, neutral  L 65", (E + 20) as f64, (H - E - 40) as f64, 26.0, false);
        return Ok(Rendered { rgb: im, chart: None, expect: vec![("Gray card".into(), L, seen)], embed });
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
    for (i, (p, (n, want))) in positions().iter().zip(COLORS).enumerate() {
        let (c, abs) = solve(want, if i >= 18 { gray_err(want[0]) } else { errs.get(i).copied().unwrap_or_default() })?;
        device.push(c);
        expect.push((format!("{}{} {n}", ["A", "B", "C", "D"][i / 6], i % 6 + 1), want, abs));
        rect(p[0] as usize - 83, p[1] as usize - 83, PATCH, PATCH, c);
        patches.push(Patch { id: format!("{}{}", ["A", "B", "C", "D"][i / 6], i % 6 + 1), name: n.into(), lab: abs.map(|v| (v * 100.0).round() / 100.0) });
    }
    for (p, q) in positions().iter().zip(&patches) {
        text(&mut im, &format!("{} {}", q.id, q.name), p[0] - 83.0, p[1] + 86.0, 28.0, false);
    }
    for (s, t) in ["LEFT", "RIGHT"].into_iter().enumerate() {
        text(&mut im, t, (s * HB + HB / 2) as f64, (E + M / 2 - 17) as f64, 34.0, true);
        text(&mut im, &label(serial), (s * HB + HB / 2) as f64, (H - E - M / 2 - 21) as f64, 42.0, true);
    }
    let created = today();
    let chart = Chart { serial, name: name.into(), printer: printer.into(), profile: profile_name(icc, lab), created, reference: base.map_or("Predicted from the ICC profile (absolute colorimetric)".into(), |b| format!("Computed from the ICC profile and the calibration of {}, not yet measured", label(b.serial))), patches, gray: BTreeMap::new(), device };
    // only dye-sublimation printers need the sharpening
    Ok(Rendered { rgb: if lab { im } else { sharpen(&im) }, chart: Some(chart), expect, embed })
}
fn text(im: &mut image::RgbImage, s: &str, x: f64, y: f64, size: f32, center: bool) {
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
                    // thicken the thin font slightly
                    let a = (a * 1.6).min(1.0);
                    let p = im.get_pixel_mut(u as u32, v as u32);
                    p.0 = p.0.map(|q| (f32::from(q) * (1.0 - a) + 255.0 * a) as u8);
                }
            });
        }
    }
}
/// Pre-sharpens edges because dye-sublimation printing is soft. Plain areas stay unchanged.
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
#[cfg(not(windows))]
pub fn save_png(im: &image::RgbImage, p: &Path) -> Result<(), String> {
    im.save_with_format(p, image::ImageFormat::Png).map_err(|e| e.to_string())
}
/// For printing from a memory card. Full quality without color subsampling, otherwise the patches bleed into each other.
pub fn save_jpeg(im: &image::RgbImage, p: &Path) -> Result<(), String> {
    use image::codecs::jpeg::{JpegEncoder, PixelDensity};
    let mut out = std::io::BufWriter::new(std::fs::File::create(p).map_err(|e| format!("{}: {e}", p.display()))?);
    let mut e = JpegEncoder::new_with_quality(&mut out, 100);
    e.set_pixel_density(PixelDensity::dpi(300));
    e.encode_image(im).map_err(|e| e.to_string())?;
    std::io::Write::flush(&mut out).map_err(|e| e.to_string())
}
/// Today's date (UTC) as YYYY-MM-DD.
pub fn today() -> String {
    let d = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() / 86400) as i64;
    date(d)
}
/// Days since 1970 -> YYYY-MM-DD
/// Days since 1970 -> "25 Dec"
pub fn day(days: i64) -> String {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let d = date(days);
    format!("{} {}", d[8..].trim_start_matches('0'), MONTHS[d[5..7].parse::<usize>().map_or(0, |m| m - 1)])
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

// ---------- printing: 1:1, no further color management ----------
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
        // Selphy: postcard (form 43), portrait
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
        // 3 mm tolerance: the postcard is 100 x 148 mm and the outer margin of the chart is white
        if page.paper.0 < w - 8.5 || page.paper.1 < h - 8.5 {
            return Err(format!("Paper too small: {:.0} x {:.0} mm is set, 100 x 148 mm portrait is needed", page.paper.0 * 0.3528, page.paper.1 * 0.3528));
        }
        let at = |p: f64, s: f64| if p > s + 15.0 { (p - s) / 2.0 } else { 0.0 };
        let job = gdi::Job { printer, settings: Some(&set), title, output_file: None, copies: 1, color_policy: gdi::ColorPolicy::ApplicationManaged, primitives: &[] };
        let img = gdi::RgbImage { width: up.width(), height: up.height(), data: up.as_raw() };
        let r = gdi::print(&job, &img, (at(page.paper.0, w), at(page.paper.1, h), w, h)).map_err(|e| e.to_string())?;
        Ok(format!("Sent at {} dpi", r.dpi.0))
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
        Err("Choose paper and margins in the printer's system settings".into())
    }
    pub fn print(printer: &str, _: Option<&Settings>, im: &image::RgbImage, title: &str) -> Result<String, String> {
        let p = std::env::temp_dir().join(format!("{title}.png"));
        super::save_png(&image::imageops::rotate270(im), &p)?;
        let o = Command::new("lp").args(["-d", printer, "-t", title, "-o", "ppi=300"]).arg(&p).output().map_err(|e| e.to_string())?;
        if o.status.success() { Ok(String::from_utf8_lossy(&o.stdout).trim().into()) } else { Err(String::from_utf8_lossy(&o.stderr).trim().into()) }
    }
}
