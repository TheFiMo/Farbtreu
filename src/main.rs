#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Farbtreu: Testchart drucken, Szenen erkennen, Farbkorrektur für den Raw-Entwickler ablegen, Fotos übertragen.
mod chart;
mod guide;
mod core;
mod marker;
mod scene;

use chart::{Chart, Rendered, label, printing};
use core::Correction;
use eframe::egui::{self, Color32, RichText, Ui};
use rayon::prelude::*;
use scene::{Img, Item, Mode, Photo};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};

const ACCENT: Color32 = Color32::from_rgb(92, 160, 255);
const WARN: Color32 = Color32::from_rgb(240, 190, 90);

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "--check") {
        check(&args[1..]);
        return Ok(());
    }
    // farbtreu --light DATEI …: Lichtwert und Lichtfarbe, wie sie für den Hinweis „anderes Licht“ verwendet werden
    if args.first().is_some_and(|a| a == "--light") {
        args[1..].par_iter().map(|f| scene::scan(Path::new(f))).collect::<Vec<_>>().iter().for_each(|p| println!("{} {:?} EV {:.1?} warm {:.2?} {:?}", p.path.file_name().unwrap_or_default().to_string_lossy(), p.time, p.ev, p.warm, p.chart));
        return Ok(());
    }
    // farbtreu --gauge DATEI.NEF U V NUMMER zeigen|speichern: Graufelder eichen (Lage des Neutralgraus im aufrechten Bild, 0..1)
    if let [a, f, u, v, n, save] = args.as_slice() {
        if a == "--gauge" {
            match scene::calibrate(Path::new(f), u.parse().unwrap_or(0.0), v.parse().unwrap_or(0.0), &chart::load_all().unwrap_or_default(), n.parse().unwrap_or(0)) {
                Ok(c) => {
                    println!("{} {:.4?}", label(c.serial), c.gray);
                    c.patches[18..].iter().for_each(|p| println!("  {} {:<8} {:.2?}", p.id, p.name, p.lab));
                    if save == "speichern" {
                        println!("gespeichert: {:?}", c.save());
                    }
                }
                Err(e) => println!("{e}"),
            }
            return Ok(());
        }
    }
    // farbtreu --render DATEI.png PROFIL.icc BASIS(0=keine) chart|karte: Druckdatei schreiben, nichts drucken
    if let [a, out, icc, base, kind] = args.as_slice() {
        if a == "--render" {
            let all = chart::load_all().unwrap_or_default();
            let b = base.parse::<u32>().ok().filter(|b| *b > 0).and_then(|b| all.iter().find(|c| c.serial == b));
            match chart::render(2, "Korrigiert", "", Path::new(icc), b, kind == "karte").and_then(|r| chart::save_png(&r.rgb, Path::new(out)).map(|()| r.expect)) {
                Ok(e) => e.iter().for_each(|(n, s, l)| println!("{n:<14} Soll {s:?} erwartet {l:.1?}")),
                Err(e) => println!("{e}"),
            }
            return Ok(());
        }
    }
    // farbtreu --new NUMMER BASIS(0=keine) PROFIL.icc DRUCKER NAME DATEI.png: Chart anlegen und Druckdatei schreiben
    if let [a, serial, base, icc, printer, name, out] = args.as_slice() {
        if a == "--new" {
            let all = chart::load_all().unwrap_or_default();
            let (serial, base) = (serial.parse().unwrap_or(0), base.parse::<u32>().unwrap_or(0));
            if !(1..=chart::MAX_SERIAL).contains(&serial) || all.iter().any(|c| c.serial == serial) {
                println!("Nummer ungültig oder schon vergeben");
                std::process::exit(1);
            }
            let b = all.iter().find(|c| base > 0 && c.serial == base);
            match chart::render(serial, name, printer, Path::new(icc), b, false).and_then(|r| chart::save_png(&r.rgb, Path::new(out)).and_then(|()| r.chart.map_or(Ok(()), |c| c.save())).map(|()| r.expect)) {
                Ok(e) => e.iter().for_each(|(n, s, l)| println!("{n:<14} Soll {s:?} erwartet {l:.1?}")),
                Err(e) => println!("{e}"),
            }
            return Ok(());
        }
    }
    let opt = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1320.0, 840.0]).with_min_inner_size([1040.0, 640.0]).with_icon(icon()).with_drag_and_drop(true),
        ..Default::default()
    };
    eframe::run_native("Farbtreu", opt, Box::new(move |cc| Ok(Box::new(App::new(cc, args.first().map(PathBuf::from))))))
}

/// Auswertung ohne Oberfläche: farbtreu --check DATEI.NEF ...
fn check(files: &[String]) {
    let charts = chart::load_all().unwrap_or_default();
    for f in files {
        let t = std::time::Instant::now();
        let p = scene::scan(Path::new(f));
        let t1 = t.elapsed();
        match scene::solve_chart(Path::new(f), &charts, None) {
            Ok(c) => println!(
                "{f}\n  Weissabgleich {:?} Pipette {:?}\n  {} {} Vorschau-Chart {:?} | dE {:.2} max {:.2} LOO {:.2} Licht {:.0} % Graustreuung {:?}\n  neutral {:.4?}\n  Matrix {:.4?}\n  Profilname {} / {}\n  Scan {t1:.0?}, gesamt {:.0?}",
                c.wb, c.pick, label(c.serial), c.camera, p.chart, c.mean(), c.max(), c.loo, c.light.unwrap_or(0.0) * 100.0, c.gray_spread, c.neutral, c.matrix, scene::profile_name(&p, c.serial, scene::Steps::default()), scene::adobe_model(&c.camera), t.elapsed()
            ),
            Err(e) => println!("{f}: {e}"),
        }
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Settings {
    source: Option<PathBuf>,
    /// Eingelegte Speicherkarte von selbst öffnen
    auto_card: bool,
    target: Option<PathBuf>,
    mode: Mode,
    by_day: bool,
    steps: scene::Steps,
    gap: i64,
    icc: Option<PathBuf>,
    printer: String,
    /// Breite der Bilder in der Zeitleiste
    thumb: f32,
    /// Letztes Foto je Chart, damit „Prüfen“ die Auswertung wieder zeigt
    shots: std::collections::BTreeMap<u32, PathBuf>,
}
impl Default for Settings {
    fn default() -> Self {
        Settings { source: None, auto_card: true, target: None, mode: Mode::Copy, by_day: true, steps: scene::Steps::default(), gap: 60, icc: None, printer: String::new(), thumb: 150.0, shots: Default::default() }
    }
}
fn log_path() -> PathBuf {
    chart::home().join("protokoll.txt")
}
/// Hängt an, überschreibt nie.
fn write_log(lines: &[String]) -> std::io::Result<()> {
    use std::io::Write;
    std::fs::create_dir_all(chart::home())?;
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(log_path())?;
    writeln!(f, "{} {:02}:{:02} UTC  {}\n", chart::date(t.div_euclid(86400)), t / 3600 % 24, t / 60 % 60, lines.join("\n"))
}
fn settings_path() -> PathBuf {
    chart::home().join("einstellungen.json")
}

enum Msg {
    Photo(u64, usize, Box<Photo>),
    Solved(u64, PathBuf, Result<Correction, String>),
    Preview(u64, Result<(Option<Img>, Option<Img>, Option<scene::Tone>), String>),
    Moved(Result<(PathBuf, bool), String>),
    MoveEnd,
    Printers(Vec<String>),
    Rendered(u64, Result<Box<Rendered>, String>),
    Printed(Result<String, String>),
    Calibrated(Result<Box<Chart>, String>),
    Synced(Result<(usize, usize), String>),
    /// Speicherkarte eingelegt (Laufwerk und seine RAW-Dateien) oder entfernt
    Card(Option<(PathBuf, Vec<PathBuf>)>),
    /// Foto in der Chart-Werkstatt: Bild und Auswertung
    Stored(Result<(), String>),
    Found(Option<PathBuf>),
    Shop(PathBuf, Option<Img>, Box<Result<Correction, String>>),
}
#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Photos,
    Charts,
    Help,
}
/// Schritte der Chart-Werkstatt
#[derive(PartialEq, Clone, Copy)]
enum Step {
    Print,
    Shoot,
    Calibrate,
    Check,
}
#[derive(PartialEq, Clone, Copy)]
enum View {
    /// Auswertung des zugehörigen Chartfotos
    Fit,
    /// Vorher und nachher in einem Bild mit Schieber
    Split,
    Both,
    Before,
    After,
}
struct Hist {
    bins: [[f32; 64]; 3],
    mean: [f64; 3],
    /// Anteil reines Schwarz und reines Weiß in Prozent
    ends: [f64; 2],
}
fn histogram(im: &Img) -> Hist {
    let mut h = Hist { bins: [[0.0; 64]; 3], mean: [0.0; 3], ends: [0.0; 2] };
    for p in im.rgb.chunks_exact(3) {
        h.ends[0] += f64::from(u8::from(p.iter().all(|v| *v <= 2)));
        h.ends[1] += f64::from(u8::from(p.iter().all(|v| *v >= 250)));
        for c in 0..3 {
            h.bins[c][usize::from(p[c]) / 4] += 1.0;
            h.mean[c] += f64::from(p[c]);
        }
    }
    let n = (im.rgb.len() / 3).max(1) as f64;
    h.mean = h.mean.map(|v| v / n);
    h.ends = h.ends.map(|v| v / n * 100.0);
    h
}
#[derive(Default)]
struct Job {
    total: usize,
    done: usize,
    corrected: usize,
    errors: Vec<String>,
    running: bool,
}

/// Von Hand geänderte Zuordnungen: Foto → Chartfoto oder keines, je als Kennung aus Name und Aufnahmezeit
type Manual = HashMap<String, Option<String>>;
fn manual_path() -> PathBuf {
    chart::home().join("zuordnung.json")
}
/// Markierte Fotos werden gezogen
struct Dragged;
/// Kennfarbe einer Szene. Die Nummer steht immer dabei.
fn scene_color(n: usize) -> Color32 {
    const C: [(u8, u8, u8); 8] = [(92, 160, 255), (240, 160, 70), (90, 195, 130), (215, 120, 200), (225, 205, 85), (110, 205, 215), (235, 115, 105), (165, 140, 240)];
    let (r, g, b) = C[n % C.len()];
    Color32::from_rgb(r, g, b)
}
struct App {
    ctx: egui::Context,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    tab: Tab,
    set: Settings,
    charts: Vec<Chart>,
    status: String,
    // Fotos
    /// Eingelegte Speicherkarte
    sd: Option<PathBuf>,
    /// Ordner, aus dem die gezeigten Fotos stammen
    folder: Option<PathBuf>,
    epoch: u64,
    paths: Vec<PathBuf>,
    photos: Vec<Option<Photo>>,
    thumbs: HashMap<usize, egui::TextureHandle>,
    solved: HashMap<PathBuf, Option<Result<Correction, String>>>,
    manual: Manual,
    /// Frühere Stände für „Rückgängig“
    undo: Vec<Manual>,
    /// Chartfotos nach Aufnahmezeit: Szene 1, 2, 3 …
    scenes: Vec<PathBuf>,
    /// je Foto: Verdacht auf anderes Licht als am zugeordneten Chart
    hints: Vec<Option<&'static str>>,
    /// Foto, das in der Liste sichtbar werden soll
    reveal: Option<usize>,
    /// Fotos mit erkanntem Chart
    charted: HashSet<PathBuf>,
    /// Rückfrage, bevor alle Zuordnungen von Hand verfallen
    ask_auto: bool,
    /// Eine Szenengrenze wird gerade gezogen
    pulling: bool,
    /// Zuletzt in die Leiste gerollte Szene
    chip_at: Option<(usize, PathBuf)>,
    /// Zweiter Schritt „Korrektur“ statt „Zuordnen“
    correct: bool,
    /// Lage des Schiebers zwischen vorher und nachher, 0 bis 1
    wipe: f32,
    /// je Foto: Pfad des Chartfotos
    link: Vec<Option<PathBuf>>,
    sel: HashSet<usize>,
    cur: Option<usize>,
    only_sel: bool,
    preview_id: u64,
    preview_key: Option<(PathBuf, Option<PathBuf>, bool)>,
    /// Histogramm R, G, B und Mittelwerte für vorher und nachher
    hist: [Option<Hist>; 2],
    xmp_view: Option<(String, String)>,
    /// Vorschau in voller Größe, und was davon gerade in Anzeigegröße gezeigt wird
    source: [Option<Img>; 2],
    /// Tonwerte des gezeigten Fotos
    tone: Option<scene::Tone>,
    unsaved: bool,
    shown: [Option<((u64, usize, usize, Option<(scene::Steps, Option<scene::Tone>)>), egui::TextureHandle)>; 2],
    preview_err: Option<String>,
    loading: bool,
    // Chart-Werkstatt, unabhängig vom Foto-Bereich
    step: Step,
    sync: Option<PathBuf>,
    sync_state: String,
    /// Some: Ordner fehlt am gemerkten Ort, darin der Fund in der Nähe
    sync_found: Option<Option<PathBuf>>,
    shop_chart: u32,
    shop_photo: Option<PathBuf>,
    shop_tex: Option<egui::TextureHandle>,
    shop_corr: Option<Result<Correction, String>>,
    /// Foto unter „Prüfen“ groß statt der Auswertung
    shop_big: bool,
    shop_busy: bool,
    job: Job,
    // Druck
    printers: Vec<String>,
    serial: u32,
    name: String,
    rendered: Option<Box<Rendered>>,
    sheet: Option<egui::TextureHandle>,
    dev: Option<printing::Settings>,
    confirm: bool,
    confirm_move: bool,
    /// Seriennummer des geeichten Drucks, dessen Fehler ausgeglichen werden
    base: Option<u32>,
    card: bool,
    render_id: u64,
    /// Vorschau für die aktuellen Druckangaben ist angefordert oder fertig
    render_asked: bool,
    view: View,
    /// Foto, für das die Ansicht zuletzt gewählt wurde
    viewed: Option<PathBuf>,
    /// Kapitel der Hilfe, zu dem gesprungen wird
    jump: Option<usize>,
    sheets: HashMap<(PathBuf, u32), egui::TextureHandle>,
    shot: Option<(PathBuf, u32)>,
    shot_sent: bool,
    /// Nur für Prüfläufe: Eingaben, je Bild ein Bündel
    script: std::collections::VecDeque<Vec<egui::Event>>,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, open: Option<PathBuf>) -> App {
        style(&cc.egui_ctx);
        let (tx, rx) = channel();
        let set: Settings = std::fs::read_to_string(settings_path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        let (charts, status) = match chart::load_all() {
            Ok(c) => (c, String::new()),
            Err(e) => (vec![], e),
        };
        let mut a = App {
            ctx: cc.egui_ctx.clone(), tx, rx, tab: Tab::Photos, set, status, sd: None, folder: None, epoch: 0, paths: vec![], photos: vec![], thumbs: HashMap::new(), solved: HashMap::new(),
            manual: std::fs::read_to_string(manual_path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default(), undo: vec![], scenes: vec![], hints: vec![], reveal: None, charted: HashSet::new(), ask_auto: false, pulling: false, chip_at: None, correct: false, wipe: 0.5, link: vec![], sel: HashSet::new(), cur: None, only_sel: false, preview_id: 0, preview_key: None, hist: [None, None], xmp_view: None, source: [None, None], tone: None, unsaved: false, shown: [None, None],
            preview_err: None, loading: false, step: Step::Shoot, sync: chart::sync_dir(), sync_state: String::new(), sync_found: None, shop_chart: 1, shop_photo: None, shop_tex: None, shop_corr: None, shop_big: false, shop_busy: false, job: Job::default(), printers: vec![], serial: 1, name: "Mein Testchart".into(), rendered: None, sheet: None,
            dev: None, confirm: false, confirm_move: false, base: None, card: false, render_id: 0, render_asked: false, view: View::Split, viewed: None, jump: None, sheets: HashMap::new(), shot: std::env::var_os("FARBTREU_SHOT").map(|p| (p.into(), 0)), shot_sent: false, script: script(), charts,
        };
        a.serial = a.next_serial();
        a.shop_chart = a.charts.iter().rev().find(|c| c.serial > 0).map_or(1, |c| c.serial);
        a.set.icc = a.set.icc.take().filter(|p| p.exists());
        if a.charts.iter().all(|c| c.serial == chart::PASSPORT) {
            a.step = Step::Print;
        }
        a.base = a.charts.iter().rev().find(|c| c.serial > 0 && !c.gray.is_empty()).map(|c| c.serial);
        a.spawn(|tx| {
            let _ = tx.send(Msg::Printers(printing::printers()));
        });
        // früher wurde der Ordner darüber gemerkt
        if let Some(p) = a.sync.as_ref().map(|d| chart::shared_dir(d)).filter(|p| p.is_dir() && Some(p) != a.sync.as_ref()) {
            let _ = chart::set_sync_dir(Some(&p));
            a.sync = Some(p);
        }
        let n = scene::renew_profiles();
        if n > 0 {
            a.status = "Kameraprofile auf neuen Aufbau umgestellt, Farbwerte unverändert. Raw-Programm neu starten, dann „Metadaten aus Dateien lesen“.".into();
        }
        a.start_sync();
        if let Some(p) = open {
            if p.is_dir() { a.open_folder(p) } else { a.open(vec![p]) }
        }
        a.watch_card();
        a
    }
    fn next_serial(&self) -> u32 {
        (1..=chart::MAX_SERIAL).find(|s| self.charts.iter().all(|c| c.serial != *s)).unwrap_or(chart::MAX_SERIAL)
    }
    fn spawn(&self, f: impl FnOnce(&Sender<Msg>) + Send + 'static) {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            f(&tx);
            ctx.request_repaint();
        });
    }
    fn save_settings(&self) {
        if let Ok(s) = serde_json::to_string_pretty(&self.set) {
            let _ = std::fs::create_dir_all(chart::home()).and_then(|()| std::fs::write(settings_path(), s));
        }
    }

    /// Meldet alle zwei Sekunden, ob eine Speicherkarte dazugekommen oder verschwunden ist.
    fn watch_card(&self) {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let mut last = None;
            loop {
                let now = scene::memory_card();
                if now != last {
                    if tx.send(Msg::Card(now.clone().map(|p| (p.clone(), scene::list(&p))))).is_err() {
                        return;
                    }
                    ctx.request_repaint();
                    last = now;
                }
                std::thread::sleep(std::time::Duration::from_secs(2));
            }
        });
    }
    fn open_folder(&mut self, dir: PathBuf) {
        self.open(scene::list(&dir));
        self.folder = Some(dir);
    }
    fn open(&mut self, paths: Vec<PathBuf>) {
        self.folder = None;
        self.epoch += 1;
        self.photos = vec![None; paths.len()];
        self.link = vec![None; paths.len()];
        self.thumbs.clear();
        self.solved.clear();
        self.sheets.clear();
        self.hints = vec![None; paths.len()];
        self.correct = false;
        self.scenes.clear();
        self.undo.clear();
        self.sel.clear();
        (self.cur, self.preview_key, self.source) = (None, None, [None, None]);
        (self.hist, self.xmp_view) = ([None, None], None);
        self.status = if paths.is_empty() { "Keine RAW-Dateien gefunden".into() } else { String::new() };
        self.paths = paths.clone();
        let (tx, ctx, ep) = (self.tx.clone(), self.ctx.clone(), self.epoch);
        std::thread::spawn(move || {
            // höchstens 8 Dateien gleichzeitig: Karte und Speicher schonen
            let Ok(pool) = rayon::ThreadPoolBuilder::new().num_threads(rayon::current_num_threads().min(8)).build() else { return };
            pool.install(|| {
                paths.par_iter().enumerate().for_each(|(i, p)| {
                    let _ = tx.send(Msg::Photo(ep, i, Box::new(scene::scan(p))));
                    ctx.request_repaint();
                });
            });
        });
    }
    fn solve(&mut self, p: PathBuf) {
        self.solved.insert(p.clone(), None);
        self.sheets.retain(|k, _| k.0 != p);
        let (ep, charts) = (self.epoch, self.charts.clone());
        self.spawn(move |tx| {
            let r = scene::solve_chart(&p, &charts, None);
            let _ = tx.send(Msg::Solved(ep, p, r));
        });
    }
    fn relink(&mut self) {
        let known: Vec<usize> = (0..self.photos.len()).filter(|&i| self.photos[i].is_some()).collect();
        let ph: Vec<Photo> = known.iter().filter_map(|&i| self.photos[i].as_ref().map(|p| Photo { thumb: None, ..p.clone() })).collect();
        let auto = scene::anchors(&ph, self.set.gap);
        self.charted = ph.iter().filter(|p| p.chart.is_some()).map(|p| p.path.clone()).collect();
        let by_key: HashMap<String, usize> = ph.iter().enumerate().map(|(j, p)| (scene::key(p), j)).collect();
        // Chart erst nachträglich in einer Szene von Hand gefunden: Es gilt für die ganze Szene
        let mut found: HashMap<usize, usize> = HashMap::new();
        for (k, p) in ph.iter().enumerate().filter(|(_, p)| p.chart.is_some()) {
            if let Some(&j) = self.manual.get(&scene::key(p)).and_then(|m| by_key.get(m.as_ref()?)).filter(|&&j| ph[j].chart.is_none()) {
                let f = found.entry(j).or_insert(k);
                if ph[k].time < ph[*f].time {
                    *f = k;
                }
            }
        }
        // früheste Mitglieder je Szene
        let mut first: HashMap<usize, usize> = HashMap::new();
        for (k, &i) in known.iter().enumerate() {
            let hand = self.manual.get(&scene::key(&ph[k]));
            let mut j = match hand {
                // Szene aus einem anderen Ordner oder gelöschtes Foto: wie ohne Eintrag
                Some(Some(m)) => Some(by_key.get(m).copied().unwrap_or(auto[k])),
                Some(None) => None,
                None => Some(auto[k]),
            };
            j = j.map(|j| found.get(&j).copied().unwrap_or(j));
            // ein Chartfoto ist immer korrigiert, notfalls durch sich selbst
            if ph[k].chart.is_some() && j.is_none_or(|j| ph[j].chart.is_none()) {
                j = Some(k);
            }
            self.link[i] = j.map(|j| ph[j].path.clone());
            // von Hand zugeordnet heißt geprüft
            self.hints[i] = j.filter(|&j| hand.is_none() && ph[k].chart.is_none() && ph[j].chart.is_some()).and_then(|j| scene::other_light(&ph[k], &ph[j]));
            if let Some(j) = j {
                let f = first.entry(j).or_insert(k);
                if k == j || (*f != j && (ph[k].time, &ph[k].path) < (ph[*f].time, &ph[*f].path)) {
                    *f = k;
                }
            }
        }
        // Nummern nach Uhrzeit: Es zählt das namensgebende Foto, sonst das früheste der Szene
        let mut s: Vec<(usize, usize)> = first.into_iter().collect();
        s.sort_by(|a, b| (ph[a.1].time, &ph[a.1].path).cmp(&(ph[b.1].time, &ph[b.1].path)));
        self.scenes = s.iter().map(|&(j, _)| ph[j].path.clone()).collect();
    }
    fn has_chart(&self, link: Option<&PathBuf>) -> bool {
        link.is_some_and(|l| self.charted.contains(l))
    }
    /// Fotos in der Reihenfolge der Liste, ungelesene am Ende
    fn order(&self) -> Vec<usize> {
        let mut o: Vec<usize> = (0..self.paths.len()).collect();
        o.sort_by(|&a, &b| {
            let k = |i: usize| (self.photos[i].is_none(), self.photos[i].as_ref().and_then(|p| p.time), &self.paths[i]);
            k(a).cmp(&k(b))
        });
        o
    }
    fn scene_no(&self, shot: &Path) -> Option<usize> {
        self.scenes.iter().position(|s| s == shot)
    }
    fn stem(p: &Path) -> String {
        p.file_stem().unwrap_or_default().to_string_lossy().into_owned()
    }
    fn save_manual(&mut self) {
        let r = serde_json::to_string_pretty(&self.manual).map_err(std::io::Error::other).and_then(|s| std::fs::create_dir_all(chart::home()).and_then(|()| std::fs::write(manual_path(), s)));
        if let Err(e) = r {
            self.status = format!("Zuordnung nicht gespeichert: {e}");
        }
    }
    /// Markierte Fotos zuordnen. `None`: wieder automatisch, `Some(None)`: ohne Chart.
    fn put(&mut self, to: Option<Option<PathBuf>>) {
        let many = self.sel.len() > 1;
        // in einer Mehrfachauswahl bleiben Chartfotos bei ihrer eigenen Szene
        let who: Vec<usize> = self.sel.iter().copied().filter(|&i| self.photos[i].as_ref().is_some_and(|p| !many || p.chart.is_none())).collect();
        let target = to.as_ref().map(|t| t.as_ref().and_then(|t| self.photos.iter().flatten().find(|p| p.path == *t)).map(scene::key));
        if let (Some(t), [i]) = (&to, who.as_slice()) {
            if self.charted.contains(&self.paths[*i]) && !self.has_chart(t.as_ref()) {
                self.status = "Ein Chartfoto wird immer korrigiert und behält deshalb seine Szene".into();
                return;
            }
        }
        let old = self.manual.clone();
        for &i in &who {
            let Some(k) = self.photos[i].as_ref().map(scene::key) else { continue };
            match &target {
                None => { self.manual.remove(&k); }
                Some(t) => { self.manual.insert(k, t.clone()); }
            }
        }
        if self.manual == old {
            return;
        }
        self.undo.push(old);
        self.relink();
        let n = if who.len() == 1 { "1 Foto".into() } else { format!("{} Fotos", who.len()) };
        self.status = match &to {
            None => format!("{n} wieder automatisch zugeordnet"),
            Some(None) => format!("{n} ohne Korrektur"),
            Some(Some(t)) => format!("{n} zu Szene {}", self.scene_no(t).map_or(0, |n| n + 1)),
        };
        self.save_manual();
    }
    /// Trenner vor diesem Foto: Der Abschnitt rechts davon wird eine eigene Szene.
    fn split(&mut self, i: usize) {
        let o = self.order();
        let at = o.iter().position(|&k| k == i).unwrap_or(0);
        let same = |k: &usize| self.photos[*k].is_some() && self.link[*k] == self.link[i];
        let left: Vec<usize> = o[..at].iter().rev().copied().take_while(same).collect();
        let right: Vec<usize> = o[at..].iter().copied().take_while(same).collect();
        if left.is_empty() || right.is_empty() {
            self.status = "Hier beginnt schon eine Szene".into();
            return;
        }
        let chart = |v: &[usize]| v.iter().copied().find(|&k| self.charted.contains(&self.paths[k]));
        // Name der neuen Szene: ein Foto daraus, das noch keiner anderen Szene den Namen gibt
        let fresh = |v: &[usize]| v.iter().copied().find(|&k| !self.scenes.contains(&self.paths[k])).unwrap_or(v[0]);
        let own = right.iter().any(|&k| self.link[k].as_ref() == Some(&self.paths[k]) && self.charted.contains(&self.paths[k]));
        // Liegt das Chart der Szene rechts, ist der linke Teil der neue
        let mut part = if own { left } else { right };
        part.sort_by_key(|k| o.iter().position(|x| x == k));
        let c = chart(&part);
        let name = self.paths[c.unwrap_or_else(|| fresh(&part))].clone();
        self.join(&part, Some(name.clone()));
        let n = self.scene_no(&name).map_or(0, |n| n + 1);
        self.status = if c.is_some() { format!("Szene {n} mit eigenem Chart") } else { format!("Szene {n} ist neu und hat noch kein Chart. Rechts das Chart einer anderen Szene übernehmen oder deren Nummer drücken.") };
    }
    /// Alle Zuordnungen und Trenner von Hand in den geöffneten Fotos aufheben
    fn hand_made(&self) -> Vec<String> {
        self.photos.iter().flatten().map(scene::key).filter(|k| self.manual.contains_key(k)).collect()
    }
    fn all_auto(&mut self) {
        let old = self.manual.clone();
        for k in self.hand_made() {
            self.manual.remove(&k);
        }
        self.relink();
        if self.manual != old {
            self.undo.push(old);
            self.save_manual();
        }
        self.status = "Alle Szenen wieder automatisch, Trenner von Hand sind aufgehoben. Strg+Z holt sie zurück.".into();
    }
    fn want_auto(&mut self) {
        match self.hand_made().len() {
            0 => self.status = "Alles ist schon automatisch zugeordnet".into(),
            1 => self.all_auto(),
            _ => self.ask_auto = true,
        }
    }
    /// Ganzen Abschnitt samt Chartfotos einer Szene geben. Was dort auch automatisch läge, gilt wieder als automatisch.
    fn join(&mut self, who: &[usize], to: Option<PathBuf>) {
        let keys: Vec<String> = who.iter().filter_map(|&i| self.photos[i].as_ref().map(scene::key)).collect();
        let target = to.as_ref().and_then(|t| self.photos.iter().flatten().find(|p| p.path == *t)).map(scene::key);
        let old = self.manual.clone();
        for k in &keys {
            self.manual.remove(k);
        }
        self.relink();
        for (&i, k) in who.iter().zip(&keys) {
            if self.link[i] != to {
                self.manual.insert(k.clone(), target.clone());
            }
        }
        self.relink();
        if self.manual != old {
            self.undo.push(old);
            self.save_manual();
        }
        (self.sel, self.cur) = (who.iter().copied().collect(), who.first().copied());
        let n = if who.len() == 1 { "1 Foto".into() } else { format!("{} Fotos", who.len()) };
        self.status = format!("{n} jetzt in {}", self.scene_title(to.as_ref()).0);
    }
    fn take_back(&mut self) {
        if let Some(m) = self.undo.pop() {
            self.manual = m;
            self.relink();
            self.status = "Letzte Zuordnung rückgängig gemacht".into();
            self.save_manual();
        }
    }
    fn corr(&self, i: usize) -> Option<&Correction> {
        self.solved.get(self.link[i].as_ref()?)?.as_ref()?.as_ref().ok()
    }
    fn busy(&self) -> usize {
        self.photos.iter().filter(|p| p.is_none()).count() + self.solved.values().filter(|s| s.is_none()).count()
    }
    fn tex(&self, name: &str, im: &Img) -> egui::TextureHandle {
        self.ctx.load_texture(name, egui::ColorImage::from_rgb([im.w, im.h], &im.rgb), egui::TextureOptions::LINEAR)
    }

    fn receive(&mut self) {
        let mut relink = false;
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Card(None) => {
                    if self.folder.is_some() && self.folder == self.sd {
                        self.status = "Speicherkarte entfernt".into();
                    }
                    self.sd = None;
                }
                Msg::Card(Some((dir, paths))) => {
                    self.sd = Some(dir.clone());
                    // nie etwas ersetzen, das gerade aus einem anderen Ordner offen ist
                    if self.set.auto_card && !self.job.running && !paths.is_empty() && (self.paths.is_empty() || self.folder.as_ref() == Some(&dir)) {
                        self.open(paths);
                        self.folder = Some(dir);
                    }
                }
                Msg::Photo(ep, i, mut p) if ep == self.epoch => {
                    if let Some(t) = p.thumb.take() {
                        let t = self.tex(&format!("t{ep}-{i}"), &t);
                        self.thumbs.insert(i, t);
                    }
                    if p.chart.is_some() {
                        self.solve(p.path.clone());
                    }
                    self.photos[i] = Some(*p);
                    relink = true;
                }
                Msg::Solved(ep, p, r) if ep == self.epoch => {
                    // von Hand ausgelöste Suche: Foto gilt ab jetzt als Chartfoto
                    if let Ok(c) = &r {
                        if let Some(f) = self.photos.iter_mut().flatten().find(|f| f.path == p && f.chart != Some(c.serial)) {
                            f.chart = Some(c.serial);
                            relink = true;
                        }
                    }
                    self.sheets.retain(|k, _| k.0 != p);
                    self.solved.insert(p, Some(r));
                    self.preview_key = None;
                }
                Msg::Preview(id, r) if id == self.preview_id => {
                    self.loading = false;
                    match r {
                        Ok((b, a, t)) => {
                            self.tone = t;
                            self.hist = [b.as_ref().map(histogram), a.as_ref().map(histogram)];
                            self.source = [b, a];
                            self.shown = [None, None];
                            self.preview_err = None;
                        }
                        Err(e) => self.preview_err = Some(e),
                    }
                }
                Msg::Moved(r) => {
                    self.job.done += 1;
                    match r {
                        Ok((_, c)) => self.job.corrected += usize::from(c),
                        Err(e) => self.job.errors.push(e),
                    }
                }
                Msg::MoveEnd => {
                    self.job.running = false;
                    self.start_sync();
                    let j = &self.job;
                    self.status = format!("{} von {} Fotos übertragen, {} mit Korrektur, {} Fehler. Raw-Programm vor dem Import neu starten.", j.done - j.errors.len(), j.total, j.corrected, j.errors.len());
                    if self.set.mode == Mode::Move {
                        // verschobene Dateien liegen nicht mehr in der Quelle
                        let left: Vec<PathBuf> = self.paths.iter().filter(|p| p.exists()).cloned().collect();
                        let s = std::mem::take(&mut self.status);
                        self.open(left);
                        self.status = s;
                    }
                }
                Msg::Printers(p) => {
                    if !p.contains(&self.set.printer) {
                        self.set.printer = p.iter().find(|n| n.to_uppercase().contains("SELPHY")).or(p.first()).cloned().unwrap_or_default();
                    }
                    self.printers = p;
                }
                Msg::Rendered(id, Ok(r)) if id == self.render_id => {
                    let im = Img { w: r.rgb.width() as usize, h: r.rgb.height() as usize, rgb: r.rgb.as_raw().clone() };
                    self.sheet = Some(self.tex("chart", &im));
                    self.rendered = Some(r);
                }
                Msg::Rendered(id, Err(e)) if id == self.render_id => self.status = e,
                Msg::Printed(r) => {
                    self.status = match r {
                        Ok(s) => match self.rendered.as_ref().and_then(|r| r.chart.clone()) {
                            Some(c) => self.printed_chart(c, &format!("{s}. ")),
                            None => s,
                        },
                        Err(e) => format!("Druck fehlgeschlagen: {e}"),
                    }
                }
                Msg::Calibrated(r) => {
                    self.shop_busy = false;
                    self.status = match r {
                        Ok(c) => {
                            let n = c.serial;
                            let s = self.keep_chart(*c, "Eichung übernommen. ");
                            self.step = Step::Check;
                            if let Some(p) = self.shop_photo.clone() {
                                let from = p.clone();
                                self.spawn(move |tx| {
                                    let _ = tx.send(Msg::Stored(chart::keep_photo(n, &from)));
                                });
                                self.shop_open(p);
                            }
                            let again: Vec<PathBuf> = self.solved.keys().cloned().collect();
                            again.into_iter().for_each(|p| self.solve(p));
                            s
                        }
                        Err(e) => e,
                    }
                }
                Msg::Stored(Err(e)) => self.status = format!("Eichung übernommen, aber das Eichfoto ließ sich nicht ablegen: {e}"),
                Msg::Found(p) => self.sync_found = Some(p),
                Msg::Synced(Err(e)) => {
                    self.sync_state = "Fehler bei der Sicherung".into();
                    self.status = e;
                }
                Msg::Synced(Ok((got, put))) => {
                    self.sync_state = if got + put == 0 { "Alles gesichert".into() } else { format!("{put} gesichert, {got} geholt") };
                    if got > 0 {
                        match chart::load_all() {
                            Ok(c) => {
                                self.charts = c;
                                self.serial = self.next_serial();
                                self.render_asked = false;
                                let again: Vec<PathBuf> = self.solved.keys().cloned().collect();
                                again.into_iter().for_each(|p| self.solve(p));
                            }
                            Err(e) => self.status = e,
                        }
                    }
                }
                Msg::Shop(p, im, r) if self.shop_photo.as_ref() == Some(&p) => {
                    self.shop_busy = false;
                    self.shop_tex = im.map(|i| self.tex("werkstatt", &i));
                    self.sheets.retain(|k, _| k.0 != p);
                    if let Ok(c) = &*r {
                        self.shop_chart = c.serial;
                        self.set.shots.insert(c.serial, p.clone());
                    }
                    self.shop_corr = Some(*r);
                }
                _ => {}
            }
        }
        if relink {
            self.relink();
        }
    }
    /// Frisch gedrucktes Chart anlegen und zum nächsten Schritt gehen.
    fn printed_chart(&mut self, c: Chart, pre: &str) -> String {
        (self.shop_chart, self.step) = (c.serial, Step::Shoot);
        let s = self.keep_chart(c, pre);
        self.serial = self.next_serial();
        s
    }
    fn shop_open(&mut self, p: PathBuf) {
        if self.shop_photo.as_ref() != Some(&p) {
            self.shop_tex = None;
        }
        (self.shop_photo, self.shop_busy, self.shop_corr, self.shop_big) = (Some(p.clone()), true, None, false);
        let (charts, want) = (self.charts.clone(), Some(self.shop_chart));
        self.spawn(move |tx| {
            let im = scene::preview(&p, None, true).ok().and_then(|v| v.0);
            let r = if p.exists() { scene::solve_chart(&p, &charts, want) } else { Err("Foto nicht erreichbar. Speicherkarte einstecken oder ein anderes Foto öffnen.".into()) };
            let _ = tx.send(Msg::Shop(p, im, Box::new(r)));
        });
    }
    fn shop_pick(&mut self) {
        let mut d = rfd::FileDialog::new().add_filter("RAW", &scene::RAW_EXT);
        if let Some(s) = self.shop_photo.as_ref().and_then(|p| p.parent()).or(self.set.source.as_deref()) {
            d = d.set_directory(s);
        }
        if let Some(p) = d.pick_file() {
            self.step = Step::Calibrate;
            self.shop_open(p);
        }
    }
    fn start_sync(&mut self) {
        let Some(d) = self.sync.clone() else { return };
        self.sync_state = "Sicherung läuft …".into();
        self.sync_found = None;
        self.spawn(move |tx| {
            let lost = !d.is_dir();
            let _ = tx.send(Msg::Synced(chart::sync(&d)));
            if lost {
                let _ = tx.send(Msg::Found(chart::find_shared(&d)));
            }
        });
    }
    /// Merkt sich den Ordner mit den Chart-Dateien selbst, nicht den darüber.
    fn use_sync(&mut self, p: &Path) {
        let p = chart::shared_dir(p);
        match std::fs::create_dir_all(&p).and_then(|()| chart::set_sync_dir(Some(&p))) {
            Ok(()) => {
                self.sync = Some(p);
                self.start_sync();
            }
            Err(e) => self.status = e.to_string(),
        }
    }
    fn sync_card(&mut self, ui: &mut Ui) {
        head(ui, "Sicherung", HELP_SYNC);
        let pick = |d: Option<&Path>| {
            let mut f = rfd::FileDialog::new();
            if let Some(d) = d.and_then(|d| d.ancestors().skip(1).find(|p| p.is_dir())) {
                f = f.set_directory(d);
            }
            f.pick_folder()
        };
        if let Some(d) = self.sync.clone() {
            let name = |p: Option<&Path>| p.and_then(|p| p.file_name()).map_or(String::new(), |n| n.to_string_lossy().into_owned());
            ui.add(egui::Label::new(RichText::new(format!("{} / {}", name(d.parent()), name(Some(&d)))).size(13.0)).truncate()).on_hover_text(d.display().to_string());
            let lost = self.sync_found.is_some();
            if lost {
                ui.colored_label(WARN, "Ordner nicht mehr dort");
            } else {
                note(ui, &self.sync_state);
            }
            if let Some(Some(p)) = self.sync_found.clone() {
                note(ui, format!("Gefunden in „{}“", name(p.parent())));
                if ui.button("Diesen verwenden").on_hover_text(p.display().to_string()).clicked() {
                    self.use_sync(&p);
                }
            }
            ui.horizontal(|ui| {
                if !lost && ui.button("Verschieben …").on_hover_text("Zielordner wählen. Farbtreu zieht den Ordner samt Charts um.").clicked() {
                    if let Some(p) = pick(Some(&d)) {
                        match chart::move_shared(&d, &p) {
                            Ok(to) => {
                                self.use_sync(&to);
                                self.status = format!("Sicherung verschoben nach {}", to.display());
                            }
                            Err(e) => self.status = e,
                        }
                    }
                }
                if ui.button(if lost { "Erneut prüfen" } else { "Sichern" }).clicked() {
                    self.start_sync();
                }
            });
            if ui.link("Anderen Ordner verwenden …").on_hover_text("Wechselt den Ordner, der bisherige bleibt unverändert liegen").clicked() {
                if let Some(p) = pick(Some(&d)) {
                    self.use_sync(&p);
                }
            }
        } else {
            note(ui, "Kein Ordner gewählt");
            if ui.button("Ordner wählen …").clicked() {
                if let Some(p) = pick(None) {
                    self.use_sync(&p);
                }
            }
        }
        ui.horizontal(|ui| {
            if self.shop_chart != chart::PASSPORT && ui.link("Exportieren …").on_hover_text("Ausgewähltes Chart als einzelne Datei speichern").clicked() {
                let p = Chart::path(self.shop_chart);
                if let Some(to) = rfd::FileDialog::new().set_file_name(format!("{}.json", label(self.shop_chart))).save_file() {
                    self.status = std::fs::copy(&p, &to).map_or_else(|e| e.to_string(), |_| format!("{} exportiert", label(self.shop_chart)));
                }
            }
            if ui.link("Importieren …").clicked() {
                if let Some(p) = rfd::FileDialog::new().add_filter("Chart-Datei", &["json"]).pick_file() {
                    self.status = match chart::import(&p) {
                        Ok(c) => {
                            self.shop_chart = c.serial;
                            self.keep_chart(c, "Importiert. ")
                        }
                        Err(e) => e,
                    };
                }
            }
        });
    }
    fn keep_chart(&mut self, c: Chart, pre: &str) -> String {
        let s = match c.save() {
            Ok(()) => format!("{pre}{} gespeichert", label(c.serial)),
            Err(e) => return format!("{pre}Speichern fehlgeschlagen: {e}"),
        };
        self.charts.retain(|x| x.serial != c.serial);
        self.charts.push(c);
        self.charts.sort_by_key(|c| c.serial);
        self.render_asked = false;
        self.start_sync();
        s
    }

    fn start_transfer(&mut self) {
        let idx: Vec<usize> = (0..self.paths.len()).filter(|i| !self.only_sel || self.sel.contains(i)).collect();
        // je benutztem Chartfoto ein Kameraprofil
        let mut names: HashMap<PathBuf, (String, (u32, i32), core::V3)> = HashMap::new();
        let s = self.set.steps;
        let on = |b: bool| if b { "ein" } else { "aus" };
        let mut log = vec![
            format!("{} Fotos, {}", idx.len(), match self.set.mode { Mode::Copy => "kopieren", Mode::Move => "verschieben", Mode::InPlace => "am Ort lassen" }),
            format!("  Schritte: Weißabgleich ein, Farbmatrix {}, lineare Tonkurve {}, Objektivkorrektur {}, Farbsäume {}, Feinschliff {}", on(s.matrix), on(s.linear), on(s.lens), on(s.ca), if s.finish { format!("Weiß- und Schwarzpunkt {}, Kontrast {}, Schärfe {}", on(s.auto), s.contrast, s.sharp) } else { "aus".into() }),
        ];
        for &i in &idx {
            let (Some(shot), Some(c)) = (self.link[i].clone(), self.corr(i)) else { continue };
            if names.contains_key(&shot) {
                continue;
            }
            let Some(p) = self.photos.iter().flatten().find(|p| p.path == shot) else { continue };
            let n = scene::profile_name(p, c.serial, self.set.steps);
            match scene::install_profile(c, &n, self.set.steps) {
                Ok(p) => log.push(format!("  {}: {} K / {:+}, {}", label(c.serial), wb(c).0, wb(c).1, p.map_or("Standardprofil der Kamera".into(), |p| format!("Kameraprofil geschrieben: {}", p.display())))),
                Err(e) => {
                    self.status = format!("Kameraprofil nicht gespeichert: {e}");
                    return;
                }
            }
            names.insert(shot, (n, wb(c), c.neutral));
        }
        let items: Vec<Item> = idx
            .iter()
            .map(|&i| Item { path: self.paths[i].clone(), time: self.photos[i].as_ref().and_then(|p| p.time), profile: self.link[i].as_ref().and_then(|s| names.get(s)).cloned(), steps: s })
            .collect();
        self.job = Job { total: items.len(), running: true, ..Default::default() };
        self.save_settings();
        let (mode, target, by_day, ctx) = (self.set.mode, self.set.target.clone().unwrap_or_default(), self.set.by_day, self.ctx.clone());
        self.spawn(move |tx| {
            if let Ok(pool) = rayon::ThreadPoolBuilder::new().num_threads(4).build() {
                pool.install(|| {
                    let lines: Vec<String> = items.par_iter().map(|it| {
                        let r = scene::transfer(it, mode, &target, by_day);
                        let line = match &r {
                            Ok(p) => format!("  {} -> {}{}", it.path.display(), if *p == it.path { "RAW nicht angefasst".into() } else { p.display().to_string() }, if it.profile.is_some() { format!(" | XMP geschrieben: {}", p.with_extension("xmp").display()) } else { " | keine Korrektur".into() }),
                            Err(e) => format!("  FEHLER {e}"),
                        };
                        let _ = tx.send(Msg::Moved(r.map(|p| (p, it.profile.is_some()))));
                        ctx.request_repaint();
                        line
                    }).collect();
                    log.extend(lines);
                });
            }
            if let Err(e) = write_log(&log) {
                let _ = tx.send(Msg::Moved(Err(format!("Protokoll nicht geschrieben: {e}"))));
            }
            let _ = tx.send(Msg::MoveEnd);
        });
    }

    // ---------- Oberfläche ----------
    /// Zeile unter der Kopfleiste: die zwei Schritte und die Quelle der Fotos
    fn flow_bar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            for (v, n, t) in [(false, "1  Zuordnen", "Welches Foto gehört zu welchem Chart?"), (true, "2  Korrektur", "Ergebnis prüfen, Schritte einstellen, übertragen")] {
                if ui.selectable_label(self.correct == v, RichText::new(n).size(15.0).strong()).on_hover_text(t).clicked() {
                    self.correct = v;
                    self.reveal = self.cur;
                }
            }
            ui.separator();
            if ui.button("Ordner öffnen …").clicked() {
                let mut d = rfd::FileDialog::new();
                if let Some(s) = self.sd.as_ref().or(self.set.source.as_ref()) {
                    d = d.set_directory(s);
                }
                if let Some(p) = d.pick_folder() {
                    self.set.source = Some(p.clone());
                    self.save_settings();
                    self.open_folder(p);
                }
            }
            if ui.button("Fotos wählen …").clicked() {
                if let Some(p) = rfd::FileDialog::new().add_filter("RAW", &scene::RAW_EXT).pick_files() {
                    self.open(p);
                }
            }
            if ui.add_enabled(self.sd.is_some(), egui::Button::new("Speicherkarte")).on_hover_text("Alle RAW-Fotos der eingelegten Karte neu einlesen, samt Unterordnern").on_disabled_hover_text("Keine Speicherkarte eingelegt").clicked() {
                if let Some(p) = self.sd.clone() {
                    self.open_folder(p);
                }
            }
            if ui.checkbox(&mut self.set.auto_card, "automatisch öffnen").on_hover_text("Speicherkarte beim Start und beim Einlegen öffnen, solange kein anderer Ordner offen ist").changed() {
                self.save_settings();
            }
            if let Some(d) = &self.folder {
                let t = format!("{}  ·  {} Fotos samt Unterordnern", d.display(), self.paths.len());
                ui.add(egui::Label::new(RichText::new(&t).size(12.0).color(DIM)).truncate()).on_hover_text(&t);
            }
        });
    }
    /// Überschrift einer Szene
    fn scene_title(&self, link: Option<&PathBuf>) -> (String, Color32) {
        match link.and_then(|s| Some((s, self.scene_no(s)?))) {
            Some((s, n)) => (format!("Szene {}  ·  {}", n + 1, if self.has_chart(Some(s)) { Self::stem(s) } else { "ohne Chart".into() }), scene_color(n)),
            None => ("Ohne Korrektur".into(), Color32::from_gray(150)),
        }
    }
    fn scene_state(&self, link: Option<&PathBuf>) -> String {
        match link.filter(|l| self.has_chart(Some(*l))).map(|s| self.solved.get(s)) {
            None => "bleibt unkorrigiert".into(),
            Some(Some(Some(Ok(c)))) => format!("{}  ·  ΔE {}", label(c.serial), de(c.mean(), 1)),
            Some(Some(Some(Err(e)))) => e.clone(),
            _ => "Chart wird ausgewertet …".into(),
        }
    }
    fn mark_block(&mut self, order: &[usize], i: usize, more: bool) {
        let at = order.iter().position(|&k| k == i).unwrap_or(0);
        let all: HashSet<usize> = order[at..].iter().copied().take_while(|&k| self.photos[k].is_some() && self.link[k] == self.link[i]).collect();
        if more { self.sel.extend(all) } else { self.sel = all }
        self.cur = Some(i);
    }
    fn mark(&mut self, order: &[usize], i: usize, mods: egui::Modifiers) {
        if mods.shift && self.cur.is_some() {
            let pos = |k: usize| order.iter().position(|&o| o == k).unwrap_or(0);
            let (a, b) = (pos(self.cur.unwrap_or(i)), pos(i));
            self.sel.extend(order[a.min(b)..=a.max(b)].iter());
        } else if mods.command {
            if !self.sel.remove(&i) {
                self.sel.insert(i);
            }
        } else {
            self.sel = HashSet::from([i]);
        }
        self.cur = Some(i);
    }

    /// Liste im Schritt „Korrektur“: nur auswählen
    fn photo_list(&mut self, ui: &mut Ui) {
        let order = self.order();
        self.list_keys(ui, &order, false);
        // Überschrift bei jedem Wechsel des Charts: (Foto oder keins, erstes Foto des Blocks, Anzahl im Block)
        let mut rows: Vec<(Option<usize>, usize, usize)> = vec![];
        let mut head = None;
        for &i in &order {
            if self.photos[i].is_some() && head.is_none_or(|h: usize| self.link[rows[h].1] != self.link[i]) {
                head = Some(rows.len());
                rows.push((None, i, 0));
            }
            if let Some(h) = head.filter(|_| self.photos[i].is_some()) {
                rows[h].2 += 1;
            }
            rows.push((Some(i), i, 1));
        }
        let mods = ui.input(|x| x.modifiers);
        let (mut click, mut block) = (None, None);
        let reveal = self.reveal.take().and_then(|i| rows.iter().position(|r| r.0 == Some(i)));
        egui::ScrollArea::vertical().auto_shrink(false).show_rows(ui, 58.0, rows.len(), |ui, r| {
            if let Some(k) = reveal {
                let y = ui.max_rect().top() + (k as f32 - r.start as f32) * (58.0 + ui.spacing().item_spacing.y);
                ui.scroll_to_rect(egui::Rect::from_min_size(egui::pos2(ui.max_rect().left(), y), egui::vec2(10.0, 58.0)), None);
            }
            for &(ph, i, count) in &rows[r] {
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 58.0), egui::Sense::click());
                let p = ui.painter_at(rect);
                let at = |x: f32, y: f32| rect.min + egui::vec2(x, y);
                let (title, col) = self.scene_title(self.link[i].as_ref());
                let col = if self.photos[i].is_some() { col } else { Color32::from_gray(70) };
                if ph.is_none() {
                    p.rect_filled(egui::Rect::from_min_max(at(0.0, 16.0), at(5.0, 58.0)), 2.0, col);
                    p.text(at(12.0, 18.0), egui::Align2::LEFT_TOP, title, font(15.0), if resp.hovered() { ACCENT } else { Color32::WHITE });
                    p.text(at(12.0, 38.0), egui::Align2::LEFT_TOP, format!("{count} {}  ·  {}", if count == 1 { "Foto" } else { "Fotos" }, self.scene_state(self.link[i].as_ref())), font(12.0), Color32::GRAY);
                    if resp.on_hover_text("Klick markiert alle Fotos dieses Abschnitts").clicked() {
                        block = Some(i);
                    }
                    continue;
                }
                if self.sel.contains(&i) {
                    p.rect_filled(rect.shrink(1.0), 6.0, Color32::from_rgb(52, 66, 88));
                } else if resp.hovered() {
                    p.rect_filled(rect.shrink(1.0), 6.0, Color32::from_gray(48));
                }
                p.rect_filled(egui::Rect::from_min_size(at(0.0, 0.0), egui::vec2(5.0, 58.0)), 0.0, col);
                if let Some(t) = self.thumbs.get(&i) {
                    p.image(t.id(), fitted(t.size_vec2(), egui::Rect::from_center_size(at(50.0, 29.0), egui::vec2(72.0, 50.0))), UV, Color32::WHITE);
                }
                p.text(at(94.0, 10.0), egui::Align2::LEFT_TOP, self.paths[i].file_name().unwrap_or_default().to_string_lossy(), font(14.0), Color32::from_gray(230));
                let (s, c) = match &self.photos[i] {
                    None => ("wird gelesen …".into(), Color32::GRAY),
                    Some(Photo { error: Some(e), .. }) => (e.clone(), WARN),
                    Some(Photo { chart: Some(n), .. }) => (format!("Chart {}", label(*n)), ACCENT),
                    Some(q) => (format!("{}  ·  {}", clock(q.time), q.info), Color32::GRAY),
                };
                p.text(at(94.0, 31.0), egui::Align2::LEFT_TOP, s, font(12.0), c);
                if resp.clicked() {
                    click = Some(i);
                }
            }
        });
        if let Some(i) = block {
            self.mark_block(&order, i, mods.command);
        }
        if let Some(i) = click {
            self.mark(&order, i, mods);
        }
    }

    // ---------- Schritt 1: Zuordnen ----------
    fn assign_view(&mut self, ctx: &egui::Context) {
        let ih = (self.set.thumb * 2.0 / 3.0).round();
        egui::TopBottomPanel::bottom("zeitleiste").exact_height(ih + 160.0).show(ctx, |ui| {
            ui.add_space(6.0);
            self.scene_bar(ui);
            self.timeline(ui, ih);
        });
        egui::SidePanel::right("licht").exact_width(300.0).show(ctx, |ui| self.light_card(ui));
        egui::CentralPanel::default().show(ctx, |ui| {
            if self.cur.is_none() && self.busy() == 0 {
                if let Some(&i) = self.order().first() {
                    (self.cur, self.sel) = (Some(i), HashSet::from([i]));
                }
            }
            let Some(i) = self.cur.filter(|&i| i < self.paths.len()) else {
                ui.centered_and_justified(|ui| ui.label(RichText::new(if self.paths.is_empty() { "RAW-Fotos oder Ordner hierher ziehen\n\nZuerst das Chart fotografieren, danach die Motive.\nFarbtreu ordnet die Korrektur automatisch zu." } else { "Fotos werden gelesen …" }).size(16.0).color(DIM)));
                return;
            };
            self.load_preview(i, false);
            ui.horizontal(|ui| {
                ui.heading(self.paths[i].file_name().unwrap_or_default().to_string_lossy());
                if let Some(p) = &self.photos[i] {
                    note(ui, format!("{}   {}", clock(p.time), p.info));
                }
                if self.loading {
                    ui.spinner();
                }
            });
            // bis die große Vorschau da ist, das kleine Bild zeigen
            let area = ui.available_rect_before_wrap();
            let size = self.source[0].as_ref().filter(|_| !self.loading).map(|m| egui::vec2(m.w as f32, m.h as f32)).or(self.thumbs.get(&i).map(|t| t.size_vec2()));
            let Some(size) = size else { return };
            let r = fitted(size, area);
            if !self.loading {
                self.refresh(0, (r.size() * ui.ctx().pixels_per_point()).round());
            }
            if let Some(id) = self.shown[0].as_ref().filter(|_| !self.loading).map(|x| x.1.id()).or(self.thumbs.get(&i).map(|t| t.id())) {
                ui.painter().image(id, r, UV, Color32::WHITE);
            }
        });
    }
    fn auto_dialog(&mut self, ctx: &egui::Context) {
        if !self.ask_auto {
            return;
        }
        let n = self.hand_made().len();
        let r = egui::Modal::new(egui::Id::new("automatik")).show(ctx, |ui| {
            ui.set_width(360.0);
            ui.heading("Alles wieder automatisch?");
            ui.add_space(4.0);
            ui.label(format!("{n} Fotos sind von Hand zugeordnet. Deine Trenner und Zuordnungen in diesen Fotos werden aufgehoben. Strg+Z holt sie zurück."));
            ui.add_space(8.0);
            ui.horizontal(|ui| (ui.button("Aufheben").clicked(), ui.button("Abbrechen").clicked())).inner
        });
        if r.inner.0 || ctx.input(|k| k.key_pressed(egui::Key::Enter)) {
            self.all_auto();
            self.ask_auto = false;
        } else if r.inner.1 || r.should_close() {
            self.ask_auto = false;
        }
    }
    /// Markiertes Foto und sein Chartfoto im Vergleich: Ist es dasselbe Licht?
    fn light_card(&mut self, ui: &mut Ui) {
        ui.add_space(8.0);
        egui::TopBottomPanel::bottom("weiter").frame(egui::Frame::NONE).show_separator_line(false).show_inside(ui, |ui| {
            let without = (0..self.paths.len()).filter(|&i| self.photos[i].is_some() && !self.has_chart(self.link[i].as_ref())).count();
            if without > 0 {
                note(ui, format!("{without} Fotos ohne Chart, sie bleiben unkorrigiert"));
            }
            if primary(ui, !self.paths.is_empty() && self.busy() == 0, "Weiter zur Korrektur") {
                (self.correct, self.reveal) = (true, self.cur);
            }
            ui.add_space(8.0);
        });
        let Some(i) = self.cur.filter(|&i| i < self.paths.len()) else { return };
        let Some(p) = self.photos[i].clone() else { return };
        let link = self.link[i].clone();
        let mut take: Option<PathBuf> = None;
        card(ui, |ui| {
            let (t, col) = self.scene_title(link.as_ref());
            head(ui, "Dasselbe Licht?", HELP_LIGHT);
            ui.label(RichText::new(t).strong().color(col));
            let j = link.as_ref().and_then(|l| self.paths.iter().position(|x| x == l));
            if j.is_some() && !self.has_chart(link.as_ref()) {
                note(ui, "Diese Szene hat kein Chart und bleibt unkorrigiert.");
                // Chart davor oder erst danach fotografiert: mit einem Klick übernehmen
                let at = link.as_ref().and_then(|l| self.scene_no(l)).unwrap_or(0);
                let near = [self.scenes[..at].iter().rposition(|s| self.charted.contains(s)), self.scenes[at..].iter().position(|s| self.charted.contains(s)).map(|k| k + at)];
                if near.iter().any(Option::is_some) {
                    ui.add_space(4.0);
                    ui.label("Chart für die ganze Szene übernehmen:");
                }
                for (k, t) in near.into_iter().zip(["davor", "danach"]) {
                    let Some(k) = k else { continue };
                    let s = self.scenes[k].clone();
                    let t0 = self.photos.iter().flatten().find(|p| p.path == s).and_then(|p| p.time);
                    // von einem anderen Tag: Datum dazu, das ist selten dasselbe Licht
                    let day = |t: Option<i64>| t.map(|t| t.div_euclid(86400));
                    let time = match day(t0).filter(|d| Some(*d) != day(p.time)) {
                        Some(d) => format!("{} {}", &chart::date_de(&chart::date(d))[..6], &clock(t0)[..5]),
                        None => clock(t0),
                    };
                    let b = egui::Button::new(RichText::new(format!("Szene {}, Chart {t} ({time})", k + 1)).color(scene_color(k))).min_size(egui::vec2(ui.available_width(), 0.0));
                    if ui.add(b).on_hover_text("Nur sinnvoll, wenn es dasselbe Licht war").clicked() {
                        take = Some(s);
                    }
                }
                ui.add_space(4.0);
            } else if j == Some(i) {
                note(ui, "Das ist das Chartfoto dieser Szene");
            } else if j.is_none() {
                note(ui, "Dieses Foto bekommt keine Korrektur");
            } else if let Some(j) = j {
                if let Some(t) = self.thumbs.get(&j) {
                    let w = ui.available_width();
                    let (r, _) = ui.allocate_exact_size(egui::vec2(w, w * 2.0 / 3.0), egui::Sense::hover());
                    ui.painter().image(t.id(), fitted(t.size_vec2(), r), UV, Color32::WHITE);
                }
            }
            let c = j.filter(|&j| j != i && self.photos[j].as_ref().is_some_and(|p| p.chart.is_some())).and_then(|j| self.photos[j].clone());
            egui::Grid::new("licht").num_columns(3).spacing([14.0, 5.0]).show(ui, |ui| {
                ui.weak("");
                ui.weak("Foto");
                ui.weak(if c.is_some() { "Chartfoto" } else { "" });
                ui.end_row();
                let mut row = |n: &str, f: &dyn Fn(&Photo) -> String| {
                    ui.weak(n);
                    ui.label(f(&p));
                    ui.label(c.as_ref().map(f).unwrap_or_default());
                    ui.end_row();
                };
                row("Uhrzeit", &|p| clock(p.time));
                row("Kamera-WB", &|p| p.kelvin.map_or("–".into(), |k| format!("{} K", k.0)));
                row("Tönung", &|p| p.kelvin.map_or("–".into(), |k| format!("{:+}", k.1)));
                row("Lichtwert", &|p| p.ev.map_or("–".into(), |e| de(e, 1)));
            });
            if let Some(h) = self.hints[i] {
                ui.colored_label(WARN, format!("Anderes Licht? {h}"));
            }
            if p.chart.is_none() {
                match self.solved.get(&self.paths[i]) {
                    None => {
                        if ui.link("Auf diesem Foto nach einem Chart suchen").on_hover_text("Falls ein kleines oder dunkles Chart übersehen wurde").clicked() {
                            self.solve(self.paths[i].clone());
                        }
                    }
                    Some(Some(Err(e))) => { ui.colored_label(WARN, e); }
                    Some(_) => { note(ui, "Suche läuft …"); }
                }
            }
        });
        if let Some(t) = take {
            let all: Vec<usize> = self.order().into_iter().filter(|&k| self.link[k] == link).collect();
            self.join(&all, Some(t));
            self.cur = Some(i);
        }
    }
    /// Fotos nach Uhrzeit nebeneinander. Farbige Bänder sind die Szenen, ihre Grenzen lassen sich ziehen.
    fn timeline(&mut self, ui: &mut Ui, ih: f32) {
        const BAND: f32 = 24.0;
        let w = self.set.thumb;
        let order = self.order();
        self.list_keys(ui, &order, true);
        // Lage jedes Fotos, Abschnitte (von, bis) und Pausen
        let (mut xs, mut segs, mut gaps, mut x) = (vec![], Vec::<(usize, usize)>::new(), vec![], 4.0f32);
        for (n, &i) in order.iter().enumerate() {
            let t = |i: usize| self.photos[i].as_ref().and_then(|p| p.time);
            let before = n.checked_sub(1).map(|k| order[k]);
            let new = before.is_none_or(|b| self.link[b] != self.link[i] || self.photos[b].is_some() != self.photos[i].is_some());
            if let (Some(a), Some(b)) = (before.and_then(t), t(i)) {
                if b - a > 300 {
                    let day = a.div_euclid(86400) != b.div_euclid(86400);
                    gaps.push((n, new, x + 32.0, pause(b - a), day.then(|| chart::date_de(&chart::date(b.div_euclid(86400)))[..6].to_string())));
                    x += 64.0;
                } else if new {
                    x += 12.0;
                }
            }
            if new { segs.push((n, n + 1)) } else if let Some(s) = segs.last_mut() { s.1 = n + 1 }
            xs.push(x);
            x += w + 6.0;
        }
        let total = x + 40.0;
        let mods = ui.input(|k| k.modifiers);
        let dragging = egui::DragAndDrop::has_payload_of_type::<Dragged>(ui.ctx());
        let area = ui.available_rect_before_wrap();
        // Mausrad blättert waagrecht
        if ui.rect_contains_pointer(area) {
            ui.input_mut(|k| {
                k.smooth_scroll_delta.x += k.smooth_scroll_delta.y;
                k.smooth_scroll_delta.y = 0.0;
            });
        }
        let reveal = self.reveal.take().and_then(|i| order.iter().position(|&o| o == i));
        let (mut click, mut block, mut cut, mut drop, mut moved) = (None, None, None, None, None);
        let (mut insert, mut hint_at, mut remove, mut look) = (None, None, None, None);
        let (mut stop, mut pull) = (false, false);
        let mut goal: Option<String> = None;
        let pulling = std::mem::take(&mut self.pulling);
        egui::ScrollArea::horizontal().id_salt("zeit").auto_shrink(false).scroll_source(egui::scroll_area::ScrollSource { drag: false, ..Default::default() }).show_viewport(ui, |ui, vp| {
            let o = ui.max_rect().min;
            ui.set_width(total.max(vp.width()));
            ui.set_height(BAND + ih + 58.0);
            let cell = |n: usize| egui::Rect::from_min_size(o + egui::vec2(xs[n], BAND + 4.0), egui::vec2(w, ih));
            if let Some(n) = reveal {
                ui.scroll_to_rect_animation(cell(n).expand2(egui::vec2(w * 0.6, 0.0)), None, egui::style::ScrollAnimation::none());
            }
            let mouse = ui.input(|k| k.pointer.hover_pos());
            // beim Ziehen am Rand weiterblättern
            let mut busy_edge = false;
            let seen = |a: f32, b: f32| b >= vp.left() - w && a <= vp.right() + w;
            let p = ui.painter().clone();
            for (n, new, x, t, day) in gaps.iter().filter(|g| seen(g.2, g.2)) {
                let c = o + egui::vec2(*x, BAND + 4.0 + ih / 2.0);
                // auch die Pause selbst ist eine Stelle für einen Trenner
                if !new && !dragging && self.photos[order[*n]].is_some() {
                    let r = ui.interact(egui::Rect::from_center_size(c, egui::vec2(60.0, ih)), ui.id().with(("pause", order[*n])), egui::Sense::click());
                    if r.hovered() {
                        hint_at = Some(*n);
                    }
                    if r.on_hover_text("Klick setzt hier einen Trenner").clicked() {
                        insert = Some(*n);
                    }
                }
                p.text(c - egui::vec2(0.0, 8.0), egui::Align2::CENTER_CENTER, "Pause", font(11.0), Color32::from_gray(120));
                p.text(c + egui::vec2(0.0, 7.0), egui::Align2::CENTER_CENTER, t, font(12.0), DIM);
                if let Some(d) = day {
                    p.text(c + egui::vec2(0.0, 24.0), egui::Align2::CENTER_CENTER, d, font(12.0), ACCENT);
                }
            }
            for &(a, b) in segs.iter().filter(|s| seen(xs[s.0], xs[s.1 - 1] + w)) {
                let i = order[a];
                if self.photos[i].is_none() {
                    continue;
                }
                let (title, col) = self.scene_title(self.link[i].as_ref());
                let r = egui::Rect::from_min_max(o + egui::vec2(xs[a], 0.0), o + egui::vec2(xs[b - 1] + w, BAND));
                let resp = ui.interact(r, ui.id().with(("band", i)), egui::Sense::click());
                let over = resp.dnd_hover_payload::<Dragged>().is_some();
                p.rect_filled(r, 5.0, if over || resp.hovered() { col } else { col.gamma_multiply(0.75) });
                // Text bleibt sichtbar, auch wenn der Anfang des Bandes herausgeblättert ist
                let left = r.left().max(ui.clip_rect().left()) + 8.0;
                let n = b - a;
                p.with_clip_rect(r.intersect(ui.clip_rect())).text(egui::pos2(left, r.center().y), egui::Align2::LEFT_CENTER, format!("{title}   {n} {}   {}", if n == 1 { "Foto" } else { "Fotos" }, self.scene_state(self.link[i].as_ref())), font(13.0), Color32::from_gray(16));
                if over {
                    goal = Some(title.clone());
                }
                if resp.dnd_release_payload::<Dragged>().is_some() {
                    drop = Some(self.link[i].clone());
                }
                // Lücke, die der Maus am nächsten liegt
                let all = mods.shift || mods.command;
                let gap = mouse.filter(|_| resp.hovered() && !all && !dragging).and_then(|m| {
                    let d = |n: usize| (o.x + f32::midpoint(xs[n - 1] + w, xs[n]) - m.x).abs();
                    (a + 1..b).min_by(|&u, &v| d(u).total_cmp(&d(v)))
                });
                hint_at = hint_at.or(gap);
                let click = resp.clicked();
                resp.on_hover_text("Klick fügt an der weißen Linie einen Trenner ein. Umschalt+Klick markiert den ganzen Abschnitt.");
                if click && (all || b - a == 1) {
                    block = Some((a, b));
                } else if let Some(n) = gap.filter(|_| click) {
                    insert = Some(n);
                }
            }
            for (n, &i) in order.iter().enumerate().filter(|(n, _)| seen(xs[*n], xs[*n] + w)) {
                let r = cell(n);
                let full = egui::Rect::from_min_max(r.min, r.max + egui::vec2(0.0, 52.0));
                let resp = ui.interact(full, ui.id().with(("bild", i)), if self.photos[i].is_some() { egui::Sense::click_and_drag() } else { egui::Sense::click() });
                let sel = self.sel.contains(&i);
                p.rect_filled(full.expand(2.0), 5.0, if sel && !pulling { Color32::from_rgb(52, 76, 112) } else if resp.hovered() { Color32::from_gray(52) } else { Color32::from_gray(24) });
                if let Some(t) = self.thumbs.get(&i) {
                    p.image(t.id(), fitted(t.size_vec2(), r), UV, if dragging && sel { Color32::from_gray(110) } else { Color32::WHITE });
                }
                if self.cur == Some(i) {
                    p.rect_stroke(full.expand(2.0), 5.0, egui::Stroke::new(2.0_f32, ACCENT), egui::StrokeKind::Inside);
                }
                if resp.dnd_hover_payload::<Dragged>().is_some() {
                    goal = Some(self.scene_title(self.link[i].as_ref()).0);
                }
                let line = |k: f32| egui::pos2(r.left() + 6.0, r.bottom() + 3.0 + 16.0 * k);
                let Some(q) = &self.photos[i] else {
                    p.text(line(0.0), egui::Align2::LEFT_TOP, "wird gelesen …", font(12.0), DIM);
                    continue;
                };
                p.text(line(0.0), egui::Align2::LEFT_TOP, clock(q.time), font(13.0), Color32::from_gray(230));
                if let Some((k, _)) = q.kelvin {
                    p.circle_filled(line(1.0) + egui::vec2(5.0, 8.0), 5.0, light_color(f64::from(k)));
                    p.text(line(1.0) + egui::vec2(15.0, 0.0), egui::Align2::LEFT_TOP, format!("{k} K"), font(12.0), DIM);
                }
                if q.chart.is_some() {
                    let b = egui::Rect::from_min_size(r.min + egui::vec2(4.0, 4.0), egui::vec2(46.0, 18.0));
                    p.rect_filled(b, 4.0, ACCENT);
                    p.text(b.center(), egui::Align2::CENTER_CENTER, "Chart", font(12.0), Color32::from_gray(16));
                }
                let (t, c) = match (&q.error, self.hints[i]) {
                    (Some(_), _) => ("Fehler", WARN),
                    (_, Some(_)) => ("Anderes Licht?", WARN),
                    _ if self.manual.contains_key(&scene::key(q)) => ("von Hand", DIM),
                    _ => ("", DIM),
                };
                p.text(line(2.0), egui::Align2::LEFT_TOP, t, font(12.0), c);
                if resp.dnd_release_payload::<Dragged>().is_some() {
                    drop = Some(self.link[i].clone());
                }
                let can = !pulling && !segs.iter().any(|s| s.0 == n);
                if can && resp.contains_pointer() && !dragging {
                    let b = egui::Rect::from_min_size(egui::pos2(r.right() - 62.0, r.top() + 4.0), egui::vec2(58.0, 22.0));
                    let k = ui.interact(b, ui.id().with(("ab hier", i)), egui::Sense::click());
                    p.rect_filled(b, 6.0, if k.hovered() { ACCENT } else { Color32::from_gray(74) });
                    p.text(b.center(), egui::Align2::CENTER_CENTER, "ab hier", font(12.0), if k.hovered() { Color32::from_gray(16) } else { Color32::from_gray(230) });
                    if k.on_hover_text("Ab hier anderes Licht: nimmt dieses und die folgenden Fotos aus der Szene (Taste X)").clicked() {
                        cut = Some(i);
                    }
                }
                if resp.drag_started() && !self.sel.contains(&i) {
                    (self.sel, self.cur) = (HashSet::from([i]), Some(i));
                }
                resp.dnd_set_drag_payload(Dragged);
                let name = format!("{}\n{}{}", self.paths[i].file_name().unwrap_or_default().to_string_lossy(), q.info, q.error.as_ref().map_or(String::new(), |e| format!("\n{e}")));
                if resp.on_hover_text(name).clicked() {
                    click = Some(i);
                }
            }
            // hier käme der neue Trenner hin
            if let Some(n) = hint_at {
                let c = o + egui::vec2(f32::midpoint(xs[n - 1] + w, xs[n]), BAND / 2.0);
                p.vline(c.x, o.y..=(o.y + BAND + ih + 8.0), egui::Stroke::new(2.0_f32, Color32::WHITE));
                p.circle_filled(c, 9.0, Color32::WHITE);
                p.text(c, egui::Align2::CENTER_CENTER, "+", font(17.0), Color32::from_gray(16));
            }
            // Griffe an den Szenengrenzen
            for k in 1..segs.len() {
                let (l, s) = (segs[k - 1], segs[k]);
                let (li, ri) = (order[l.0], order[s.0]);
                let mid = f32::midpoint(xs[s.0 - 1] + w, xs[s.0]);
                if self.photos[li].is_none() || self.photos[ri].is_none() || self.link[li] == self.link[ri] {
                    continue;
                }
                let g = egui::Rect::from_center_size(o + egui::vec2(mid, BAND / 2.0), egui::vec2(16.0, BAND));
                let resp = ui.interact(g, ui.id().with(("grenze", ri)), egui::Sense::drag()).on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
                let hot = resp.hovered() || resp.dragged();
                let knob = |x: f32, c: Color32| { p.rect_filled(egui::Rect::from_center_size(egui::pos2(x, g.center().y), egui::vec2(8.0, BAND + 2.0)), 4.0, c); };
                if !resp.dragged() {
                    knob(g.center().x, if hot { Color32::WHITE } else { Color32::from_gray(150) });
                }
                // nur der Balken zeigt, was die Szene wechselt
                let strip = |a: usize, b: usize, link: Option<&PathBuf>| {
                    if a < b {
                        p.rect_filled(egui::Rect::from_min_max(o + egui::vec2(xs[a], 0.0), o + egui::vec2(xs[b - 1] + w, BAND)), 5.0, self.scene_title(link).1);
                    }
                };
                let Some(m) = mouse.filter(|_| resp.dragged() || resp.drag_stopped()) else {
                    resp.on_hover_text("Seitlich ziehen verschiebt die Grenze, nach oben ziehen entfernt sie");
                    continue;
                };
                pull = resp.dragged();
                // Hochziehen löst den Trenner. Er folgt der Maus, ab der Schwelle verschwindet er beim Loslassen.
                const PULL: f32 = 45.0;
                let up = o.y - m.y;
                if up > 8.0 {
                    let off = up > PULL;
                    let top = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("trenner")));
                    let c = if off { WARN } else { Color32::WHITE };
                    top.rect_filled(egui::Rect::from_center_size(egui::pos2(g.center().x, m.y), egui::vec2(8.0, BAND + 2.0)), 4.0, c);
                    if off {
                        let b = egui::Rect::from_min_size(egui::pos2(g.center().x + 14.0, m.y - 12.0), egui::vec2(134.0, 24.0));
                        top.rect_filled(b, 6.0, WARN);
                        top.text(b.center(), egui::Align2::CENTER_CENTER, "Trenner entfernen", font(13.0), Color32::from_gray(16));
                        // die linke Szene gewinnt, außer sie hat kein Chart
                        let (part, link) = if self.has_chart(self.link[li].as_ref()) || !self.has_chart(self.link[ri].as_ref()) { (s, &self.link[li]) } else { (l, &self.link[ri]) };
                        strip(part.0, part.1, link.as_ref());
                        if resp.drag_stopped() {
                            remove = Some((part, link.clone()));
                        }
                    }
                    continue;
                }
                busy_edge = resp.dragged();
                // neue Grenze: vor dem ersten Foto, dessen Mitte rechts der Maus liegt
                let n = (0..xs.len()).find(|&n| o.x + xs[n] + w / 2.0 > m.x).unwrap_or(xs.len());
                // ein Chartfoto behält seine Szene, der Trenner hält davor an
                let own = |k: usize| self.link[order[k]].as_ref() == Some(&self.paths[order[k]]) && self.charted.contains(&self.paths[order[k]]);
                let lo = (l.0..s.0).rev().find(|&k| own(k)).map_or(l.0, |k| k + 1);
                let hi = (s.0..s.1).find(|&k| own(k)).unwrap_or(s.1);
                if (n < lo && lo > l.0) || (n > hi && hi < s.1) {
                    stop = true;
                }
                let n = n.clamp(lo, hi);
                // nach dem Loslassen steht das erste Foto rechts vom Trenner groß im Bild
                if resp.drag_stopped() {
                    look = order.get(n).copied();
                }
                let (from, to, link) = if n < s.0 { (n, s.0, &self.link[ri]) } else { (s.0, n, &self.link[li]) };
                strip(from, to, link.as_ref());
                let x = if n < xs.len() { xs[n] - 3.0 } else { xs[n - 1] + w + 3.0 };
                p.vline(o.x + x, (o.y)..=(o.y + BAND + ih + 8.0), egui::Stroke::new(2.0_f32, Color32::WHITE));
                knob(o.x + x, Color32::WHITE);
                if resp.drag_stopped() && from < to {
                    moved = Some((from, to, link.clone()));
                }
            }
            if let Some(m) = mouse.filter(|_| dragging || busy_edge) {
                let c = ui.clip_rect();
                let d = if m.x > c.right() - 50.0 { -14.0 } else if m.x < c.left() + 50.0 { 14.0 } else { 0.0 };
                if d != 0.0 {
                    ui.scroll_with_delta(egui::vec2(d, 0.0));
                    ui.ctx().request_repaint();
                }
            }
        });
        self.pulling = pull;
        // Anzahl und Ziel am Mauszeiger, solange gezogen wird
        if let (true, Some(q)) = (dragging, ui.input(|x| x.pointer.hover_pos())) {
            let n = self.sel.len();
            let p = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("ziehen")));
            let t = format!("{n} {}{}", if n == 1 { "Foto" } else { "Fotos" }, goal.map_or(String::new(), |g| format!("  ›  {g}")));
            let g = p.layout_no_wrap(t, font(13.0), Color32::from_gray(16));
            let r = egui::Rect::from_min_size(q + egui::vec2(14.0, 6.0), g.size() + egui::vec2(16.0, 8.0));
            p.rect_filled(r, 6.0, ACCENT);
            p.galley(r.min + egui::vec2(8.0, 4.0), g, Color32::from_gray(16));
        }
        if let Some(t) = drop {
            self.put(Some(t));
        }
        if let Some((a, b, t)) = moved {
            self.join(&order[a..b], t);
        }
        if stop {
            self.status = "Ein Chartfoto behält seine Szene. Trenner nach oben ziehen verbindet beide Szenen.".into();
        }
        if let Some(i) = look.filter(|&i| self.photos[i].is_some()) {
            self.cur = Some(i);
            if !self.has_chart(self.link[i].as_ref()) {
                // rechts noch ohne Chart: ganzen Abschnitt markieren, damit eine Zahl genügt
                self.mark_block(&order, i, false);
            } else if !self.sel.contains(&i) {
                self.sel = HashSet::from([i]);
            }
        }
        if let Some(i) = cut {
            self.split(i);
        }
        if let Some(n) = insert {
            self.split(order[n]);
        }
        if let Some(((a, b), t)) = remove {
            self.join(&order[a..b], t);
        }
        if let Some((a, b)) = block {
            if !mods.command {
                self.sel.clear();
            }
            self.sel.extend(&order[a..b]);
            self.cur = Some(order[a]);
        }
        if let Some(i) = click {
            self.mark(&order, i, mods);
        }
    }
    /// Leiste über der Zeitleiste: markierte Fotos einer Szene zuordnen.
    fn scene_bar(&mut self, ui: &mut Ui) {
        let mut to: Option<Option<Option<PathBuf>>> = None;
        let n = self.sel.len();
        let here: HashSet<Option<PathBuf>> = self.sel.iter().map(|&i| self.link[i].clone()).collect();
        let on = |l: Option<&PathBuf>| here.len() == 1 && here.contains(&l.cloned());
        let odd: Vec<usize> = self.order().into_iter().filter(|&i| self.hints[i].is_some()).collect();
        let (mut back, mut cut, mut show_odd, mut auto) = (false, false, false, false);
        let mut at = None;
        ui.horizontal(|ui| {
            note(ui, match n { 0 => "Fotos markieren, dann zuordnen:".into(), 1 => "1 Foto zuordnen:".into(), _ => format!("{n} Fotos zuordnen:") });
            info(ui, "Szenen zuordnen", HELP_SCENES);
            egui::ScrollArea::horizontal().id_salt("szenen").scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).max_width(ui.available_width() * 0.35).show(ui, |ui| {
                for (k, s) in self.scenes.iter().enumerate() {
                    let on = on(Some(s));
                    let full = self.has_chart(Some(s));
                    let b = egui::Button::new(RichText::new(if full { format!("{}", k + 1) } else { format!("({})", k + 1) }).strong().color(if on { Color32::from_gray(16) } else { scene_color(k) })).fill(if on { scene_color(k) } else { Color32::from_gray(52) }).min_size(egui::vec2(32.0, 0.0));
                    let r = ui.add(b).on_hover_text(format!("Szene {}, {}{}", k + 1, if full { format!("Chartfoto {}", Self::stem(s)) } else { "noch ohne Chart".into() }, if k < 9 { format!(" (Taste {})", k + 1) } else { String::new() }));
                    if on && self.chip_at.as_ref().is_none_or(|c| c.0 != k || c.1 != *s) {
                        r.scroll_to_me_animation(None, egui::style::ScrollAnimation::none());
                        at = Some((k, s.clone()));
                    }
                    if r.clicked() || r.dnd_release_payload::<Dragged>().is_some() {
                        to = Some(Some(Some(s.clone())));
                    }
                }
            });
            let r = ui.add(egui::Button::new("Ohne").selected(n > 0 && on(None))).on_hover_text("Keine Korrektur (Taste 0)");
            if r.clicked() || r.dnd_release_payload::<Dragged>().is_some() {
                to = Some(Some(None));
            }
            auto = ui.button("Automatisch").on_hover_text("Alle Trenner und Zuordnungen von Hand aufheben (Taste A)").clicked();
            cut = ui.add_enabled(n > 0, egui::Button::new("Ab hier trennen")).on_hover_text("Ab dem ersten markierten Foto anderes Licht (Taste X)").clicked();
            back = ui.add_enabled(!self.undo.is_empty(), egui::Button::new("Rückgängig")).on_hover_text("Letzte Zuordnung zurücknehmen (Strg+Z)").clicked();
            if !odd.is_empty() {
                show_odd = ui.link(RichText::new(format!("{}× anderes Licht?", odd.len())).color(WARN)).on_hover_text("Markiert die Fotos, bei denen die Kamera deutlich anderes Licht gemessen hat als am Chart. Nur ein Verdacht, zugeordnet wird nichts von selbst.").clicked();
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().slider_width = 90.0;
                ui.add(egui::Slider::new(&mut self.set.thumb, 100.0..=260.0).show_value(false)).on_hover_text("Bildgröße in der Zeitleiste");
                note(ui, "Größe");
                if ui.add(egui::DragValue::new(&mut self.set.gap).range(1..=1440).suffix(" min")).on_hover_text("Nach einer Pause dieser Länge gilt das letzte Chart nicht mehr").changed() {
                    self.relink();
                }
                note(ui, "Neue Szene nach");
            });
        });
        ui.add_space(2.0);
        if at.is_some() {
            self.chip_at = at;
        }
        if auto {
            self.want_auto();
        }
        if let Some(t) = to {
            if n == 0 { self.status = "Zuerst Fotos markieren".into() } else { self.put(t) }
        }
        if back {
            self.take_back();
        }
        if cut {
            if let Some(i) = self.order().into_iter().find(|i| self.sel.contains(i)) {
                self.split(i);
            }
        }
        if show_odd {
            (self.sel, self.cur, self.reveal) = (odd.iter().copied().collect(), odd.first().copied(), odd.first().copied());
        }
    }
    /// Tasten der Fotoliste, solange kein Eingabefeld aktiv ist
    fn list_keys(&mut self, ui: &mut Ui, order: &[usize], assign: bool) {
        if self.ask_auto {
            return;
        }
        use egui::{Key, Modifiers};
        if order.is_empty() || ui.memory(|m| m.focused().is_some()) {
            return;
        }
        let hit = |m: Modifiers, k: Key| ui.input_mut(|x| x.consume_key(m, k));
        if assign && hit(Modifiers::COMMAND, Key::Z) {
            self.take_back();
        }
        if hit(Modifiers::COMMAND, Key::A) {
            self.sel = order.iter().copied().collect();
            self.cur = self.cur.or(order.first().copied());
        }
        for (k, d) in [(Key::ArrowDown, 1i64), (Key::ArrowUp, -1), (Key::ArrowRight, 1), (Key::ArrowLeft, -1)] {
            let more = hit(Modifiers::SHIFT, k);
            if more || hit(Modifiers::NONE, k) {
                let at = self.cur.and_then(|c| order.iter().position(|&o| o == c)).map_or(0, |p| (p as i64 + d).clamp(0, order.len() as i64 - 1) as usize);
                let i = order[at];
                if !more {
                    self.sel.clear();
                }
                self.sel.insert(i);
                (self.cur, self.reveal) = (Some(i), Some(i));
            }
        }
        if !assign || self.sel.is_empty() || ui.input(|x| x.modifiers.any()) {
            return;
        }
        const NUM: [Key; 9] = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9];
        if let Some(s) = (0..9).find(|&n| hit(Modifiers::NONE, NUM[n])).and_then(|n| self.scenes.get(n)).cloned() {
            self.put(Some(Some(s)));
        }
        if hit(Modifiers::NONE, Key::Num0) {
            self.put(Some(None));
        }
        if hit(Modifiers::NONE, Key::A) {
            self.want_auto();
        }
        if hit(Modifiers::NONE, Key::X) {
            // bei mehreren markierten Fotos ab dem frühesten
            if let Some(i) = order.iter().copied().find(|i| self.sel.contains(i)) {
                self.split(i);
            }
        }
    }

    /// Große Vorschau anfordern, nie zwei zugleich. Ohne Korrektur geht es schneller.
    fn load_preview(&mut self, i: usize, corrected: bool) {
        let key = (self.paths[i].clone(), self.link[i].clone().filter(|_| corrected), self.set.steps.matrix);
        if self.preview_key.as_ref() != Some(&key) && !self.loading {
            self.preview_key = Some(key.clone());
            self.preview_id += 1;
            self.tone = None;
            self.loading = true;
            let (id, c) = (self.preview_id, self.corr(i).filter(|_| corrected).cloned());
            self.spawn(move |tx| {
                let _ = tx.send(Msg::Preview(id, scene::preview(&key.0, c.as_ref(), key.2)));
            });
        }
    }
    /// Bild `j` (0 vorher, 1 nachher) in genau dieser Größe in Bildschirmpunkten bereitstellen.
    fn refresh(&mut self, j: usize, px: egui::Vec2) {
        let key = (self.preview_id, px.x as usize, px.y as usize, (j == 1).then_some((self.set.steps, self.tone)));
        if self.shown[j].as_ref().is_none_or(|x| x.0 != key) {
            if let Some(im) = &self.source[j] {
                let out = scene::display(im, key.1, key.2, key.3);
                if j == 1 {
                    self.hist[1] = Some(histogram(&out));
                }
                self.shown[j] = Some((key, self.tex(["vorher", "nachher"][j], &out)));
            }
        }
    }

    fn preview(&mut self, ui: &mut Ui) {
        let Some(i) = self.cur.filter(|&i| i < self.paths.len()) else {
            ui.centered_and_justified(|ui| ui.label(RichText::new(if self.paths.is_empty() { "RAW-Fotos oder Ordner hierher ziehen\n\nZuerst das Chart fotografieren, danach die Motive.\nFarbtreu ordnet die Korrektur automatisch zu." } else { "Foto aus der Liste wählen" }).size(16.0).color(DIM)));
            return;
        };
        // Chartfotos zeigen gleich ihre Auswertung, andere Fotos den Vergleich
        if self.photos[i].is_some() && self.viewed.as_ref() != Some(&self.paths[i]) {
            let chart = self.link[i].as_ref() == Some(&self.paths[i]) && self.has_chart(self.link[i].as_ref());
            if chart { self.view = View::Fit; } else if self.view == View::Fit { self.view = View::Split; }
            self.viewed = Some(self.paths[i].clone());
        }
        self.load_preview(i, true);
        ui.horizontal(|ui| {
            ui.heading(self.paths[i].file_name().unwrap_or_default().to_string_lossy());
            if self.loading {
                ui.spinner();
            }
        });
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.view, View::Fit, "Farbfit");
            ui.selectable_value(&mut self.view, View::Split, "Geteilt").on_hover_text("Vorher und nachher in einem Bild, Schieber mit der Maus ziehen");
            ui.selectable_value(&mut self.view, View::Both, "Beide");
            ui.selectable_value(&mut self.view, View::Before, "Vorher");
            ui.selectable_value(&mut self.view, View::After, "Nachher");
        });
        if self.view == View::Fit {
            match self.link[i].clone().filter(|l| self.has_chart(Some(l))) {
                None => { note(ui, "Kein Chart zugeordnet, daher keine Auswertung"); }
                Some(shot) => match self.solved.get(&shot).cloned() {
                    Some(Some(Ok(c))) => self.fit_view(ui, shot, &c),
                    Some(Some(Err(e))) => { ui.colored_label(WARN, e); }
                    _ => { note(ui, "Auswertung läuft …"); }
                },
            }
            return;
        }
        if let Some(e) = &self.preview_err {
            ui.colored_label(WARN, e);
        }
        let imgs: Vec<usize> = (0..2).filter(|&k| self.source[k].is_some() && match self.view { View::Both | View::Split | View::Fit => true, View::Before => k == 0, View::After => k == 1 }).collect();
        if imgs.is_empty() && !self.loading {
            ui.weak(if self.view == View::After { "Kein Chart zugeordnet, daher keine korrigierte Vorschau" } else { "Keine Vorschau vorhanden" });
        }
        let full = ui.available_size();
        let wipe = self.view == View::Split && imgs.len() == 2;
        let n = if wipe { 1.0 } else { imgs.len().max(1) as f32 };
        // Hochformat und schmale Fenster: nebeneinander, sonst untereinander, je nachdem was größer wird
        let fit = |s: egui::Vec2, w: f32, h: f32| (w / s.x).min(h / s.y);
        let s = imgs.first().and_then(|&k| self.source[k].as_ref()).map_or(egui::vec2(1.5, 1.0), |i| egui::vec2(i.w as f32, i.h as f32));
        let side = fit(s, full.x / n - 8.0, full.y - 24.0) >= fit(s, full.x, full.y / n - 26.0);
        let k = if side { fit(s, full.x / n - 8.0, full.y - 24.0) } else { fit(s, full.x, full.y / n - 26.0) };
        // auf die echten Bildschirmpunkte rechnen, sonst verschwimmt die Schärfe beim Verkleinern
        let px = (s * k * ui.ctx().pixels_per_point()).round();
        for &j in &imgs {
            self.refresh(j, px);
        }
        if let (true, [Some((_, a)), Some((_, b))]) = (wipe, &self.shown) {
            let (r, resp) = ui.allocate_exact_size(s * k, egui::Sense::click_and_drag());
            let p = ui.painter_at(r);
            if let Some(m) = resp.interact_pointer_pos() {
                self.wipe = ((m.x - r.left()) / r.width()).clamp(0.0, 1.0);
            }
            let x = r.left() + r.width() * self.wipe;
            p.image(b.id(), r, UV, Color32::WHITE);
            p.with_clip_rect(egui::Rect::from_min_max(r.min, egui::pos2(x, r.bottom()))).image(a.id(), r, UV, Color32::WHITE);
            p.vline(x, r.y_range(), egui::Stroke::new(4.0_f32, Color32::from_black_alpha(110)));
            p.vline(x, r.y_range(), egui::Stroke::new(2.0_f32, Color32::WHITE));
            let c = egui::pos2(x.clamp(r.left() + 18.0, r.right() - 18.0), r.center().y);
            p.circle(c, 17.0, if resp.hovered() || resp.dragged() { Color32::WHITE } else { Color32::from_gray(225) }, egui::Stroke::new(2.0_f32, Color32::from_black_alpha(140)));
            for d in [-1.0f32, 1.0] {
                p.add(egui::Shape::convex_polygon(vec![c + egui::vec2(11.0 * d, 0.0), c + egui::vec2(4.0 * d, -6.0), c + egui::vec2(4.0 * d, 6.0)], Color32::from_gray(30), egui::Stroke::NONE));
            }
            for (t, right, on) in [("Vorher", false, self.wipe > 0.12), ("Nachher", true, self.wipe < 0.88)] {
                if on {
                    let b = egui::Rect::from_min_size(if right { r.right_top() + egui::vec2(-82.0, 10.0) } else { r.min + egui::vec2(10.0, 10.0) }, egui::vec2(72.0, 24.0));
                    p.rect_filled(b, 5.0, Color32::from_black_alpha(150));
                    p.text(b.center(), egui::Align2::CENTER_CENTER, t, font(13.0), Color32::WHITE);
                }
            }
            resp.on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
            return;
        }
        let finish = self.set.steps.finish;
        let body = |ui: &mut Ui| {
            for &j in &imgs {
                let Some((_, t)) = &self.shown[j] else { continue };
                ui.vertical(|ui| {
                    ui.label(RichText::new(match j { 0 => "Vorher: Kamerabild", _ if finish => "Nachher: Farbe und Feinschliff", _ => "Nachher: Farbe" }).size(12.0).color(DIM)).on_hover_text("Beide Bilder stammen aus der Kameravorschau. Geändert sind nur die Farbe und, wenn eingeschaltet, der Feinschliff. Das Ergebnis im Raw-Programm kann leicht abweichen.");
                    ui.add(egui::Image::new((t.id(), s * k)));
                });
            }
        };
        if side { ui.horizontal_top(|ui| body(ui)); } else { body(ui); }
    }

    /// Alle Auswertungen eines Chartfotos: Chart, Farborte, Helligkeit, Abweichungen, Matrixfit, Licht und Belichtung.
    fn fit_view(&mut self, ui: &mut Ui, shot: PathBuf, c: &Correction) {
        let Some(im) = &c.sheet else { return };
        let key = (shot.clone(), c.serial);
        if !self.sheets.contains_key(&key) {
            let t = self.tex("fit", im);
            self.sheets.insert(key.clone(), t);
        }
        let Some(tex) = self.sheets.get(&key).cloned() else { return };
        let best = self.charts.iter().find(|x| x.serial == c.serial).and_then(Chart::neutral_field).map(|x| x.0);
        let visible = ui.available_height();
        let mut area = egui::ScrollArea::vertical().id_salt("fit").auto_shrink(false);
        // nur für die Entwicklung: Bild weiter unten aufnehmen
        if let Some(y) = std::env::var("FARBTREU_SCROLL").ok().and_then(|v| v.parse().ok()) {
            area = area.vertical_scroll_offset(y);
        }
        area.show(ui, |ui| plots(ui, &shot, c, &tex, best, visible));
    }

    /// Rechte Leiste: oben Korrektur, Histogramm und Schritte, unten fest das Übertragen.
    fn side(&mut self, ui: &mut Ui) {
        egui::TopBottomPanel::bottom("uebertragen").frame(egui::Frame::NONE).show_separator_line(false).show_inside(ui, |ui| {
            ui.add_space(8.0);
            card(ui, |ui| self.transfer_card(ui));
            ui.add_space(8.0);
        });
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.add_space(8.0);
            card(ui, |ui| self.correction_card(ui));
            ui.add_space(8.0);
            card(ui, |ui| self.steps_card(ui));
            if self.hist[0].is_some() {
                ui.add_space(8.0);
                card(ui, |ui| self.histogram_card(ui));
            }
        });
    }

    fn histogram_card(&self, ui: &mut Ui) {
        ui.heading("Histogramm");
        for (name, h) in [("Vorher", &self.hist[0]), ("Nachher", &self.hist[1])] {
            let Some(h) = h else { continue };
            note(ui, format!("{name}   R {:.0}   G {:.0}   B {:.0}", h.mean[0], h.mean[1], h.mean[2]));
            note(ui, format!("Reines Schwarz {} %, reines Weiß {} %", de(h.ends[0], 1), de(h.ends[1], 1)));
            let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 46.0), egui::Sense::hover());
            let p = ui.painter_at(r);
            p.rect_filled(r, 4.0, Color32::from_gray(20));
            // höchste Säule ohne die Ränder: ausgefressenes Weiß soll den Rest nicht plattdrücken
            let top = h.bins.iter().flat_map(|b| &b[1..63]).fold(1.0f32, |a, b| a.max(*b));
            for (k, col) in [Color32::from_rgb(240, 90, 80), Color32::from_rgb(90, 200, 100), Color32::from_rgb(100, 150, 255)].into_iter().enumerate() {
                let pts = (0..64).map(|i| egui::pos2(r.left() + r.width() * i as f32 / 63.0, r.bottom() - 1.0 - (h.bins[k][i] / top).min(1.0) * (r.height() - 4.0))).collect();
                p.add(egui::Shape::line(pts, egui::Stroke::new(1.3_f32, col)));
            }
        }
    }

    /// Alle Schritte mit ihren Werten und der genaue Dateiinhalt.
    fn steps_card(&mut self, ui: &mut Ui) {
        let cur = self.cur.filter(|&i| i < self.paths.len());
        let c = cur.and_then(|i| self.corr(i)).cloned();
        head(ui, "Bearbeitungsschritte", HELP_STEPS);
        let old = self.set.steps;
        let s = &mut self.set.steps;
        let standard = c.as_ref().is_none_or(|c| scene::adobe_profile(&c.camera).is_some());
        let mut yes = true;
        ui.add_enabled(false, egui::Checkbox::new(&mut yes, "Weißabgleich"));
        note(ui, c.as_ref().map_or("Kein Chart zugeordnet".into(), |c| format!("{} K, Tönung {:+}. Beim Entwickeln änderbar", wb(c).0, wb(c).1)));
        ui.add_enabled(standard || !s.matrix, egui::Checkbox::new(&mut s.matrix, "Farbmatrix")).on_disabled_hover_text("Ohne das Standardprofil dieser Kamera nicht abschaltbar");
        note(ui, if s.matrix { "Korrigiert jeden Farbton, ersetzt den Standard-Farblook" } else { "Aus: Standard-Farblook, nur ohne Farbstich" });
        ui.checkbox(&mut s.finish, "Feinschliff");
        if s.finish {
            ui.horizontal(|ui| {
                ui.add_space(18.0);
                ui.checkbox(&mut s.auto, "Weiß- und Schwarzpunkt").on_hover_text("Je Foto: Belichtung anheben, bis die hellsten 5 % hell sind. Was dabei ausfressen würde, senkt der Regler Lichter. Danach geht das dunkelste 1 % auf Schwarz. Höchstens 2,5 Blenden, dunkler wird nie gemacht.");
            });
            if let (true, Some(t)) = (s.auto, self.tone) {
                ui.horizontal(|ui| {
                    ui.add_space(18.0);
                    note(ui, format!("Belichtung {}, Lichter {}, Schwarz {}", if t.ev == 0.0 { "0".into() } else { format!("+{}", de(t.ev, 2)) }, t.lights, t.blacks));
                });
            }
            ui.spacing_mut().slider_width = 130.0;
            for (v, max, name) in [(&mut s.contrast, 60, "Kontrast"), (&mut s.sharp, 120, "Schärfe")] {
                ui.horizontal(|ui| {
                    ui.add_space(18.0);
                    ui.add_sized([62.0, 18.0], egui::Label::new(RichText::new(name).size(13.0)));
                    ui.add(egui::Slider::new(v, 0..=max));
                });
            }
            let d = scene::Steps::default();
            if (s.contrast, s.sharp) != (d.contrast, d.sharp) && ui.link("Standardwerte").clicked() {
                (s.contrast, s.sharp) = (d.contrast, d.sharp);
            }
        } else {
            note(ui, "Aus: keine Vorgabe");
        }
        ui.checkbox(&mut s.linear, "Lineare Tonkurve");
        note(ui, if s.linear { "Flacher und dunkler, nicht in der Vorschau sichtbar" } else { "Aus: übliche Kontrastkurve" });
        ui.checkbox(&mut s.lens, "Objektivkorrektur");
        note(ui, if s.lens { "Verzeichnung und Randabdunklung beim Entwickeln" } else { "Aus: keine Vorgabe" });
        ui.checkbox(&mut s.ca, "Farbsäume entfernen");
        note(ui, if s.ca { "Beim Entwickeln, nicht in der Vorschau sichtbar" } else { "Aus: keine Vorgabe" });
        let s = *s;
        // beim Ziehen eines Reglers erst nach dem Loslassen speichern
        self.unsaved |= s != old;
        if self.unsaved && !ui.ctx().input(|i| i.pointer.any_down()) {
            self.unsaved = false;
            self.save_settings();
        }
        ui.add_space(4.0);
        egui::CollapsingHeader::new("Dateiinhalt anzeigen").show(ui, |ui| {
            let (Some(i), Some(c)) = (cur, &c) else {
                note(ui, "Für dieses Foto wird nichts geschrieben");
                return;
            };
            let Some(shot) = self.link[i].as_ref().and_then(|l| self.photos.iter().flatten().find(|p| p.path == *l)) else { return };
            let name = scene::profile_name(shot, c.serial, s);
            let key = format!("{}|{name}|{:?}|{:?}{}", self.paths[i].display(), wb(c), s, format!("{:?}", self.tone));
            if self.xmp_view.as_ref().is_none_or(|v| v.0 != key) {
                let old = std::fs::read_to_string(self.paths[i].with_extension("xmp")).ok();
                self.xmp_view = Some((key, scene::xmp(old.as_deref(), &name, wb(c), s, self.tone).unwrap_or_else(|e| e)));
            }
            ui.strong(format!("{}.xmp", self.paths[i].file_stem().unwrap_or_default().to_string_lossy()));
            note(ui, "Neben dem RAW, vorhandene Angaben bleiben erhalten");
            ui.label(RichText::new(self.xmp_view.as_ref().map_or("", |v| &v.1)).monospace().size(10.5));
            if !s.matrix && !s.linear {
                note(ui, "Kein eigenes Kameraprofil, das Standardprofil genügt");
                return;
            }
            ui.strong(format!("{name}.dcp"));
            note(ui, scene::profile_dir().display().to_string());
            if s.matrix {
                note(ui, "Matrix Kamera nach sRGB");
                for r in c.matrix {
                    ui.label(RichText::new(format!("{:>7.3} {:>7.3} {:>7.3}", r[0], r[1], r[2])).monospace());
                }
            } else {
                note(ui, "Standardprofil der Kamera mit linearer Tonkurve");
            }
        });
        if log_path().exists() && ui.link("Protokoll öffnen").on_hover_text(log_path().display().to_string()).clicked() {
            let cmd = if cfg!(windows) { "notepad" } else { "open" };
            if let Err(e) = std::process::Command::new(cmd).arg(log_path()).spawn() {
                self.status = format!("Protokoll nicht geöffnet: {e}");
            }
        }
    }

    fn correction_card(&mut self, ui: &mut Ui) {
        head(ui, "Korrektur", HELP_FIT);
        if let Some(i) = self.cur.filter(|&i| i < self.paths.len()) {
            let named = |k: usize, s: &PathBuf| if self.has_chart(Some(s)) { format!("Szene {}, Chart {}", k + 1, Self::stem(s)) } else { format!("Szene {}, ohne Chart", k + 1) };
            let hand = self.photos[i].as_ref().is_some_and(|p| self.manual.contains_key(&scene::key(p)));
            let text = match self.link[i].as_ref() {
                Some(s) => format!("{}{}", self.scene_no(s).map_or_else(|| Self::stem(s), |k| named(k, s)), if hand { "" } else { " (automatisch)" }),
                None => "Ohne Korrektur".into(),
            };
            let mut pick: Option<Option<Option<PathBuf>>> = None;
            egui::ComboBox::from_id_salt("chart").width(ui.available_width() - 8.0).selected_text(text).show_ui(ui, |ui| {
                if ui.button("Automatisch (letztes Chart)").clicked() {
                    pick = Some(None);
                }
                for (k, s) in self.scenes.iter().enumerate() {
                    if ui.button(named(k, s)).clicked() {
                        pick = Some(Some(Some(s.clone())));
                    }
                }
                if ui.button("Ohne Korrektur").clicked() {
                    pick = Some(Some(None));
                }
            });
            if self.sel.len() > 1 {
                ui.weak(format!("gilt für {} markierte Fotos", self.sel.len()));
            }
            if let Some(h) = self.hints[i] {
                ui.colored_label(WARN, format!("Anderes Licht? {h}")).on_hover_text("Vergleich der Kameraautomatik mit dem Chartfoto. Nur ein Verdacht: Stimmt die Szene, einfach ihre Nummer drücken, dann verschwindet der Hinweis.");
            }
            if let Some(p) = pick {
                self.put(p);
            }
            let mut look = false;
            if let Some(c) = self.corr(i) {
                egui::Grid::new("werte").num_columns(2).spacing([14.0, 4.0]).show(ui, |ui| {
                    let mut row = |a: &str, b: String| {
                        ui.weak(a);
                        ui.label(b);
                        ui.end_row();
                    };
                    row("Chart", if c.serial == chart::PASSPORT { c.chart_name.clone() } else { label(c.serial) });
                    let m = c.mean();
                    row("Genauigkeit", format!("ΔE {}, {}", de(m, 2), if m < 1.5 { "sehr gut" } else if m < 3.0 { "gut" } else { "bitte prüfen" }));
                    row("Neutralpunkt", c.gray_spread.map_or("nicht geeicht".into(), |s| format!("Graufelder, ±{} %", de(s, 1))));
                }).response.on_hover_text(format!("Schlechtestes Feld: ΔE {}\nKreuzprüfung: ΔE {}\nLichtabfall über das Chart: {}", de(c.max(), 2), de(c.loo, 2), c.light.map_or("nicht messbar".into(), |l| format!("{:.0} %", l * 100.0))));
                if let Some(k) = self.photos[i].as_ref().filter(|p| p.model != c.camera) {
                    ui.colored_label(WARN, format!("Chart stammt von {}, Foto von {}", c.camera, k.model));
                }
                if let (Some((f, p)), Some(w)) = (&c.pick, c.wb) {
                    note(ui, format!("Pipette auf {f} ergibt {} K / {:+}. Danach Temperatur {:+} K, Tönung {:+}", p.0, p.1, i64::from(w.0) - i64::from(p.0), w.1 - p.1)).on_hover_text(HELP_PICK);
                }
                look = ui.button("Farbfit ansehen").clicked();
            }
            if self.photos[i].as_ref().is_some_and(|p| p.chart.is_none()) {
                match self.solved.get(&self.paths[i]) {
                    None => {
                        if ui.link("Auf diesem Foto nach einem Chart suchen").on_hover_text("Falls ein kleines oder dunkles Chart übersehen wurde").clicked() {
                            self.solve(self.paths[i].clone());
                        }
                    }
                    Some(Some(Err(e))) => { ui.colored_label(WARN, e); }
                    Some(_) => { note(ui, "Suche läuft …"); }
                }
            }
            if look {
                self.view = View::Fit;
            }
        } else {
            note(ui, "Kein Foto ausgewählt");
        }
    }

    fn transfer_card(&mut self, ui: &mut Ui) {
        head(ui, "Übertragen", HELP_MOVE);
        ui.horizontal(|ui| {
            for (m, n, t) in [(Mode::Copy, "Kopieren", "Originale bleiben, Kopien mit Korrektur im Zielordner"), (Mode::Move, "Verschieben", "Originale werden nach geprüfter Kopie gelöscht"), (Mode::InPlace, "Vor Ort", "Fotos bleiben liegen, nur die Korrektur wird daneben abgelegt")] {
                if ui.selectable_value(&mut self.set.mode, m, n).on_hover_text(t).changed() {
                    self.confirm_move = false;
                }
            }
        });
        if self.set.mode != Mode::InPlace {
            ui.horizontal(|ui| {
                if ui.button("Zielordner …").clicked() {
                    if let Some(p) = rfd::FileDialog::new().pick_folder() {
                        self.set.target = Some(p);
                        self.save_settings();
                    }
                }
                let t = self.set.target.as_ref().map_or("nicht gewählt".into(), |p| p.display().to_string());
                ui.add(egui::Label::new(RichText::new(&t).size(12.0).color(DIM)).truncate()).on_hover_text(&t);
            });
            ui.checkbox(&mut self.set.by_day, "Nach Jahr und Tag ordnen");
        }
        ui.checkbox(&mut self.only_sel, format!("Nur ausgewählte Fotos ({})", self.sel.len()));
        let n = if self.only_sel { self.sel.len() } else { self.paths.len() };
        let with = (0..self.paths.len()).filter(|i| (!self.only_sel || self.sel.contains(i)) && self.corr(*i).is_some()).count();
        note(ui, format!("{n} Fotos, {with} mit Korrektur"));
        let busy = self.busy();
        // nur für Prüfläufe: legt los, sobald alles gelesen ist
        if busy == 0 && self.job.total == 0 && self.set.mode == Mode::Copy && self.set.target.is_some() && std::env::var_os("FARBTREU_RUN").is_some() && self.paths.iter().enumerate().all(|(i, _)| self.corr(i).is_some()) {
            self.start_transfer();
        }
        let ready = n > 0 && busy == 0 && !self.job.running && (self.set.mode == Mode::InPlace || self.set.target.is_some());
        if self.confirm_move && self.set.mode == Mode::Move {
            ui.colored_label(WARN, format!("{n} Originale nach geprüfter Kopie löschen?"));
            ui.horizontal(|ui| {
                if ui.add_enabled(ready, egui::Button::new("Ja, verschieben")).clicked() {
                    self.confirm_move = false;
                    self.start_transfer();
                }
                if ui.button("Abbrechen").clicked() {
                    self.confirm_move = false;
                }
            });
        } else if primary(ui, ready, match self.set.mode { Mode::Copy => "Fotos kopieren", Mode::Move => "Fotos verschieben", Mode::InPlace => "Korrektur ablegen" }) {
            if self.set.mode == Mode::Move {
                self.confirm_move = true;
            } else {
                self.start_transfer();
            }
        }
        if busy > 0 {
            note(ui, format!("{busy} Dateien werden gelesen …"));
        }
        if self.job.total > 0 {
            ui.add(egui::ProgressBar::new(self.job.done as f32 / self.job.total as f32).text(format!("{} / {}", self.job.done, self.job.total)));
            egui::ScrollArea::vertical().max_height(120.0).show(ui, |ui| self.job.errors.iter().for_each(|e| { ui.colored_label(WARN, e); }));
        }
    }

    fn print_tab(&mut self, ui: &mut Ui) {
        egui::SidePanel::right("druck").exact_width(330.0).show_inside(ui, |ui| egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            head(ui, "Neuer Druck", HELP_PRINT);
            ui.add_space(6.0);
            let mut changed = false;
            ui.horizontal(|ui| {
                changed |= ui.radio_value(&mut self.card, false, "Testchart").changed();
                changed |= ui.radio_value(&mut self.card, true, "Graukarte").on_hover_text("Ganze Karte neutral grau, für die Weißabgleich-Pipette in jedem Programm").changed();
            });
            ui.label("Farbstich ausgleichen nach");
            egui::ComboBox::from_id_salt("basis").width(290.0).selected_text(self.base.map_or("ohne Ausgleich".into(), label)).show_ui(ui, |ui| {
                changed |= ui.selectable_value(&mut self.base, None, "ohne Ausgleich").changed();
                for c in self.charts.iter().filter(|c| c.serial > 0 && !c.gray.is_empty()) {
                    changed |= ui.selectable_value(&mut self.base, Some(c.serial), format!("{} · {} · {}", label(c.serial), c.printer, c.profile)).changed();
                }
            });
            let based = self.base.and_then(|b| self.charts.iter().find(|c| c.serial == b)).cloned();
            if let (Some(b), Some(i)) = (&based, &self.set.icc) {
                if i.file_name().is_some_and(|n| n.to_string_lossy() != b.profile.as_str()) {
                    ui.colored_label(WARN, "Diese Eichung gehört zu einem anderen ICC-Profil");
                }
            }
            ui.label("Name");
            changed |= ui.text_edit_singleline(&mut self.name).changed();
            ui.label("Seriennummer");
            ui.horizontal(|ui| {
                changed |= ui.add(egui::DragValue::new(&mut self.serial).range(1..=chart::MAX_SERIAL)).changed();
                ui.strong(label(self.serial));
            });
            let exists = self.charts.iter().any(|c| c.serial == self.serial);
            if exists && !self.card {
                ui.colored_label(WARN, "Nummer ist vergeben. Drucken ersetzt die vorhandene Eichung.");
            }
            ui.label("ICC-Profil (Drucker und Papier)");
            if ui.button("Profil wählen …").clicked() {
                if let Some(p) = rfd::FileDialog::new().add_filter("ICC-Profil", &["icc", "icm"]).pick_file() {
                    self.set.icc = Some(p);
                    self.save_settings();
                    changed = true;
                }
            }
            ui.weak(self.set.icc.as_ref().map_or("nicht gewählt".into(), |p| p.file_name().unwrap_or_default().to_string_lossy().into_owned()));
            ui.label("Drucker");
            let old = self.set.printer.clone();
            egui::ComboBox::from_id_salt("drucker").width(290.0).selected_text(&self.set.printer).show_ui(ui, |ui| {
                for p in &self.printers {
                    ui.selectable_value(&mut self.set.printer, p.clone(), p);
                }
            });
            if old != self.set.printer {
                self.dev = None;
                changed = true;
            }
            if ui.button("Druckereinstellungen …").clicked() {
                match printing::dialog(&self.set.printer, self.dev.as_ref()) {
                    Ok(Some(d)) => self.dev = Some(d),
                    Ok(None) => {}
                    Err(e) => self.status = e,
                }
            }
            if changed {
                self.rendered = None;
                self.confirm = false;
                self.render_asked = false;
            }
            ui.add_space(10.0);
            if self.set.icc.is_some() && !self.render_asked {
                self.render_asked = true;
                self.render_id += 1;
                let id = self.render_id;
                let (s, n, p, i, card) = (self.serial, self.name.clone(), self.set.printer.clone(), self.set.icc.clone().unwrap_or_default(), self.card);
                self.spawn(move |tx| {
                    let _ = tx.send(Msg::Rendered(id, chart::render(s, &n, &p, &i, based.as_ref(), card).map(Box::new)));
                });
            }
            if let Some(r) = &self.rendered {
                let de: Vec<f64> = r.expect.iter().map(|(_, s, l)| core::de2000(*s, *l)).collect();
                ui.label(format!("Erwartete Abweichung: ΔE {}", self::de(de.iter().sum::<f64>() / de.len() as f64, 1)));
                for ((n, _, l), d) in r.expect.iter().zip(&de).filter(|x| *x.1 > 2.0).take(if self.base.is_some() { 6 } else { 0 }) {
                    note(ui, format!("{}: außerhalb des Druckfarbraums, ΔE {}", chart::nice(n), self::de(*d, 1))).on_hover_text(format!("Gedruckt wird L {:.0}  a {:.0}  b {:.0}", l[0], l[1], l[2]));
                }
                if ui.button("Als PNG speichern …").clicked() {
                    if let Some(p) = rfd::FileDialog::new().set_file_name(format!("{}.png", label(self.serial))).save_file() {
                        self.status = match chart::save_png(&r.rgb, &p) {
                            Ok(()) => match r.chart.clone() { Some(c) => self.printed_chart(c, "PNG gespeichert. "), None => "PNG gespeichert".into() },
                            Err(e) => e,
                        };
                    }
                }
            }
            if self.rendered.is_some() && !self.confirm && primary(ui, !self.set.printer.is_empty(), "Drucken") {
                self.confirm = true;
            }
            if self.confirm {
                ui.colored_label(ACCENT, format!("1 Blatt auf „{}“ drucken?", self.set.printer));
                ui.horizontal(|ui| {
                    if ui.button("Ja, drucken").clicked() {
                        self.confirm = false;
                        self.status = "Druckauftrag wird gesendet …".into();
                        if let Some(r) = &self.rendered {
                            let (im, p, d, t) = (r.rgb.clone(), self.set.printer.clone(), self.dev.clone(), if self.card { "Graukarte".into() } else { label(self.serial) });
                            self.spawn(move |tx| {
                                let _ = tx.send(Msg::Printed(printing::print(&p, d.as_ref(), &im, &t)));
                            });
                        }
                    }
                    if ui.button("Abbrechen").clicked() {
                        self.confirm = false;
                    }
                });
            }
            ui.add_space(10.0);
note(ui, "Farbkorrekturen im Druckertreiber ausschalten, das Profil ist bereits eingerechnet.");
        }));
        egui::CentralPanel::default().show_inside(ui, |ui| match &self.sheet {
            Some(t) => {
                note(ui, "Druckdatei in Gerätefarben, am Bildschirm nicht farbrichtig");
                ui.add(egui::Image::new(t).shrink_to_fit());
            }
            None => {
                ui.centered_and_justified(|ui| ui.weak("ICC-Profil wählen, dann erscheint hier die Vorschau"));
            }
        });
    }

    fn chart_list(&mut self, ui: &mut Ui) {
        head(ui, "Meine Charts", HELP_LIST);
        if ui.add_sized([ui.available_width(), 34.0], egui::Button::new("Neues Chart")).clicked() {
            self.step = Step::Print;
        }
        ui.add_space(6.0);
        egui::TopBottomPanel::bottom("abgleich").frame(egui::Frame::NONE).show_separator_line(false).show_inside(ui, |ui| {
            card(ui, |ui| self.sync_card(ui));
            ui.add_space(8.0);
        });
        let mut again = false;
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for c in self.charts.iter().rev() {
                let pass = c.serial == chart::PASSPORT;
                let on = self.shop_chart == c.serial;
                let state = if pass { "Herstellerwerte, keine Eichung nötig".to_string() } else { match c.neutral_field() { None => "nicht geeicht".to_string(), Some((i, _)) => format!("geeicht  ·  Neutralgrau {}", c.patches[i].id) } };
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 58.0), egui::Sense::click());
                let p = ui.painter_at(rect);
                p.rect_filled(rect, 8.0, if on { Color32::from_rgb(52, 86, 136) } else if resp.hovered() { Color32::from_gray(52) } else { CARD });
                p.text(rect.min + egui::vec2(12.0, 10.0), egui::Align2::LEFT_TOP, if pass { "ColorChecker".into() } else { label(c.serial) }, egui::FontId::proportional(15.0), Color32::WHITE);
                p.text(egui::pos2(rect.right() - 12.0, rect.top() + 12.0), egui::Align2::RIGHT_TOP, if pass { "24 Felder".into() } else { chart::date_de(&c.created) }, egui::FontId::proportional(12.0), if on { Color32::from_gray(210) } else { DIM });
                p.text(rect.min + egui::vec2(12.0, 33.0), egui::Align2::LEFT_TOP, state, egui::FontId::proportional(12.0), if c.gray.is_empty() { WARN } else if on { Color32::from_gray(225) } else { DIM });
                if resp.on_hover_text(&c.name).clicked() && !on {
                    self.shop_chart = c.serial;
                    again = matches!(&self.shop_corr, Some(Ok(k)) if k.seen.contains(&c.serial));
                    if !again {
                        // Foto gehört zum vorher gewählten Chart
                        (self.shop_photo, self.shop_tex, self.shop_corr) = (None, None, None);
                    }
                    self.step = if !c.gray.is_empty() { Step::Check } else if again { Step::Calibrate } else { Step::Shoot };
                }
            }
        });
        if let (true, Some(p)) = (again, self.shop_photo.clone()) {
            self.shop_open(p);
        }
    }

    /// Drucken, fotografieren, eichen und prüfen in einem Bereich.
    fn workshop(&mut self, ui: &mut Ui) {
        let c = self.charts.iter().find(|c| c.serial == self.shop_chart).cloned();
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            for (s, n) in [(Step::Print, "1  Drucken"), (Step::Shoot, "2  Fotografieren"), (Step::Calibrate, "3  Eichen"), (Step::Check, "4  Prüfen")] {
                // der ColorChecker ist ab Werk vermessen
                let on = self.shop_chart != chart::PASSPORT || matches!(s, Step::Print | Step::Check);
                ui.add_enabled_ui(on, |ui| ui.selectable_value(&mut self.step, s, RichText::new(n).size(15.0)));
            }
            ui.add_space(12.0);
            if let (Some(c), true) = (&c, self.step != Step::Print) {
                note(ui, format!("{}   {}", label(c.serial), c.name));
            }
            if self.shop_busy {
                ui.spinner();
            }
        });
        ui.separator();
        if self.shop_chart == chart::PASSPORT && self.step != Step::Print {
            self.step = Step::Check;
        }
        match self.step {
            Step::Print => self.print_tab(ui),
            Step::Shoot => self.shop_shoot(ui),
            Step::Calibrate => self.shop_calibrate(ui),
            Step::Check => self.shop_check(ui, c),
        }
    }
    fn shop_shoot(&mut self, ui: &mut Ui) {
        let mut pick = false;
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.set_max_width(640.0);
            head(ui, "Eichfoto aufnehmen", HELP_REF);
            ui.label("Einmal je Druck. Danach ist der Farbstich dieses Drucks bekannt.");
            ui.add_space(8.0);
            for (n, (t, d)) in SHOOT.iter().enumerate() {
                ui.horizontal_top(|ui| {
                    ui.add_sized([26.0, 22.0], egui::Label::new(RichText::new(format!("{}", n + 1)).size(18.0).color(ACCENT)));
                    ui.vertical(|ui| {
                        ui.strong(*t);
                        ui.label(*d);
                    });
                });
                ui.add_space(6.0);
            }
            ui.set_max_width(260.0);
            pick = primary(ui, true, "Eichfoto öffnen …");
        });
        if pick {
            self.shop_pick();
        }
    }
    fn shop_calibrate(&mut self, ui: &mut Ui) {
        let mut pick = false;
        ui.horizontal(|ui| {
            head(ui, "Eichen", HELP_CAL);
            pick = ui.button("Anderes Foto …").clicked();
            if let Some(p) = &self.shop_photo {
                ui.weak(p.file_name().unwrap_or_default().to_string_lossy());
            }
        });
        if pick {
            self.shop_pick();
        }
        let Some(p) = self.shop_photo.clone() else {
            note(ui, "Foto öffnen oder hierher ziehen, auf dem Chart und Neutralgrau nebeneinander liegen.");
            return;
        };
        match &self.shop_corr {
            None => { ui.weak("Chart wird gesucht …"); return; }
            Some(Err(e)) => { ui.colored_label(WARN, e); }
            Some(Ok(k)) if k.serial == chart::PASSPORT => {
                ui.label("ColorChecker Passport erkannt. Damit werden alle 24 Felder des eigenen Charts gemessen.");
                if ui.add_enabled(!self.shop_busy, egui::Button::new("Alle Felder messen")).clicked() {
                    let charts = self.charts.clone();
                    self.shop_busy = true;
                    self.spawn(move |tx| {
                        let _ = tx.send(Msg::Calibrated(scene::remeasure(&p, &charts).map(Box::new)));
                    });
                }
            }
            Some(Ok(k)) => {
                let known = self.charts.iter().any(|c| c.serial == k.serial && !c.gray.is_empty());
                ui.colored_label(ACCENT, format!("{} erkannt. Jetzt mitten auf das Neutralgrau klicken.{}", label(k.serial), if known { " Die bisherige Eichung wird ersetzt." } else { "" }));
                if k.seen.len() > 1 {
                    ui.weak(format!("Auf dem Foto liegen {}. Geeicht wird {}, Auswahl in der Liste links.", k.seen.iter().map(|s| label(*s)).collect::<Vec<_>>().join(" und "), label(k.serial)));
                }
                if let Some(t) = &self.shop_tex {
                    let (a, s) = (ui.available_size(), t.size_vec2());
                    let r = ui.add(egui::Image::new((t.id(), s * (a.x / s.x).min(a.y / s.y))).sense(egui::Sense::click())).on_hover_cursor(egui::CursorIcon::Crosshair);
                    if let (true, false, Some(q)) = (r.clicked(), self.shop_busy, r.interact_pointer_pos()) {
                        let h = (q - r.rect.min) / r.rect.size();
                        let (charts, serial) = (self.charts.clone(), k.serial);
                        self.shop_busy = true;
                        self.status = "Eichung läuft …".into();
                        self.spawn(move |tx| {
                            let _ = tx.send(Msg::Calibrated(scene::calibrate(&p, f64::from(h.x), f64::from(h.y), &charts, serial).map(Box::new)));
                        });
                    }
                }
            }
        }
    }
    /// Foto hinter der Auswertung, klein über dem Farbfit. Klick zeigt es groß.
    fn shop_strip(&mut self, ui: &mut Ui, serial: u32) {
        let Some(p) = self.shop_photo.clone() else { return };
        let gauge = chart::gauge_photo(serial);
        let own = gauge.as_ref() == Some(&p);
        let (mut pick, mut back) = (false, false);
        ui.horizontal(|ui| {
            if let Some(t) = &self.shop_tex {
                let s = t.size_vec2();
                let r = ui.add(egui::Image::new((t.id(), s * (130.0 / s.y))).corner_radius(6.0).sense(egui::Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand);
                if r.on_hover_text(if self.shop_big { "Farbfit zeigen" } else { "Foto groß zeigen" }).clicked() {
                    self.shop_big = !self.shop_big;
                }
            }
            ui.vertical(|ui| {
                ui.strong(if own { "Eichfoto" } else { "Chartfoto" });
                note(ui, chart::photo_name(&p));
                if own {
                    note(ui, "Mit diesem Foto wurde geeicht, ΔE fällt hier deshalb klein aus. Wie gut das Chart trifft, zeigt ein anderes Foto.");
                }
                if self.shop_tex.is_some() && ui.link(if self.shop_big { "Farbfit zeigen" } else { "Groß zeigen" }).clicked() {
                    self.shop_big = !self.shop_big;
                }
                pick = ui.link("Anderes Foto …").clicked();
                back = gauge.is_some() && !own && ui.link("Zum Eichfoto").clicked();
            });
        });
        ui.add_space(6.0);
        if pick {
            self.shop_pick();
            self.step = Step::Check;
        }
        if let (true, Some(g)) = (back, gauge) {
            self.shop_open(g);
        }
    }
    fn shop_check(&mut self, ui: &mut Ui, c: Option<Chart>) {
        let Some(c) = c else {
            ui.weak("Noch kein Chart vorhanden");
            return;
        };
        let best = c.neutral_field();
        let mut again = false;
        card(ui, |ui| {
            ui.horizontal(|ui| {
                match best {
                    None => { ui.colored_label(WARN, "Noch nicht geeicht. Weiter mit Schritt 2."); }
                    Some((i, d)) => {
                        ui.label(RichText::new(format!("Neutralgrau: {} {}", c.patches[i].id, chart::nice(&c.patches[i].name))).size(18.0).strong());
                        info(ui, "Neutralgrau dieses Charts", HELP_CHECK);
                        note(ui, format!("Farbstich höchstens {} %. {}", de(d, 1), if d <= 2.0 { "Für jede Weißabgleich-Pipette geeignet." } else if d <= 3.5 { "Für die Pipette brauchbar." } else { "Nach der Pipette den angezeigten Ausgleich eingeben, siehe Fotos, Korrektur." }));
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| again = best.is_some() && c.serial != chart::PASSPORT && ui.button("Korrigiert nachdrucken …").clicked());
            });
            if best.is_some() {
                ui.horizontal(|ui| {
                    for (i, p) in c.patches.iter().enumerate().skip(18) {
                        let Some(g) = c.gray.get(&p.id) else { continue };
                        let on = best.is_some_and(|b| b.0 == i);
                        ui.label(RichText::new(format!("{} {}", p.id, chart::nice(&p.name))).size(12.0).color(if on { ACCENT } else { Color32::from_gray(225) }));
                        note(ui, format!("R {}  B {} %", signed(g[0]), signed(g[1])));
                        ui.add_space(8.0);
                    }
                });
            }
        });
        ui.add_space(4.0);
        if again {
            (self.base, self.serial, self.card, self.render_asked, self.rendered, self.confirm) = (Some(c.serial), self.next_serial(), false, false, None, false);
            self.step = Step::Print;
            return;
        }
        if self.shop_photo.is_none() {
            // Eichfoto, sonst das gemerkte Foto, sonst ein gerade geladenes mit diesem Chart
            let known = self.set.shots.get(&c.serial).filter(|p| p.exists()).cloned();
            let open = || self.solved.iter().find(|(p, r)| matches!(r, Some(Ok(k)) if k.serial == c.serial) && p.exists()).map(|x| x.0.clone());
            if let Some(p) = chart::gauge_photo(c.serial).or(known).or_else(open) {
                self.shop_open(p);
            }
        }
        self.shop_strip(ui, c.serial);
        if let (true, Some(t)) = (self.shop_big, &self.shop_tex) {
            let (a, s) = (ui.available_size(), t.size_vec2());
            if ui.add(egui::Image::new((t.id(), s * (a.x / s.x).min(a.y / s.y))).sense(egui::Sense::click())).clicked() {
                self.shop_big = false;
            }
            return;
        }
        if let (Some(p), Some(Ok(k))) = (self.shop_photo.clone(), self.shop_corr.clone()) {
            self.fit_view(ui, p, &k);
            return;
        }
        if let Some(Err(e)) = &self.shop_corr {
            ui.colored_label(WARN, e);
        }
        if self.shop_busy {
            note(ui, "Auswertung läuft …");
        } else if self.shop_photo.is_none() && ui.button("Chartfoto öffnen, Farbfit zeigen …").clicked() {
            self.shop_pick();
            self.step = Step::Check;
        }
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            note(ui, format!("{}   ·   {}   ·   {}", c.printer, c.profile, chart::date_de(&c.created)));
            note(ui, format!("Farbwerte: {}", chart::nice(&c.reference)));
            ui.add_space(6.0);
            egui::Grid::new(c.serial).spacing([6.0, 6.0]).show(ui, |ui| {
                for (i, p) in c.patches.iter().enumerate() {
                    let rgb = core::lab_rgb(p.lab).map(|v| (core::encode(v) * 255.0) as u8);
                    let (r, _) = ui.allocate_exact_size(egui::vec2(128.0, 52.0), egui::Sense::hover());
                    ui.painter().rect_filled(r, 4.0, Color32::from_rgb(rgb[0], rgb[1], rgb[2]));
                    let ink = if p.lab[0] > 55.0 { Color32::BLACK } else { Color32::WHITE };
                    ui.painter().text(r.min + egui::vec2(6.0, 5.0), egui::Align2::LEFT_TOP, format!("{} {}\n{:.0} / {:.0} / {:.0}", p.id, chart::nice(&p.name), p.lab[0], p.lab[1].round() + 0.0, p.lab[2].round() + 0.0), egui::FontId::proportional(12.0), ink);
                    if best.is_some_and(|b| b.0 == i) {
                        ui.painter().rect_stroke(r, 4.0, egui::Stroke::new(3.0_f32, ACCENT), egui::StrokeKind::Outside);
                    }
                    if i % 6 == 5 {
                        ui.end_row();
                    }
                }
            });
            note(ui, "Werte: L / a / b. Blau umrandet: empfohlenes Neutralgrau.");
            if c.serial == chart::PASSPORT {
                ui.add_space(14.0);
                ui.label(RichText::new("Wozu die Felder da sind").size(15.0).strong());
                ui.set_max_width(800.0);
                for (a, b) in FIELDS {
                    ui.add_space(5.0);
                    ui.label(a);
                    note(ui, b);
                }
            }
        });
    }
}

/// Weißabgleich, wie er in den Reglern steht
fn wb(c: &Correction) -> (u32, i32) {
    c.wb.unwrap_or((core::TEMP, core::TINT))
}

// ---------- Auswertung ----------
const INK: Color32 = Color32::from_gray(225);
const LINE: Color32 = Color32::from_gray(62);
/// Rot, Grün, Blau als Datenreihen
const CH: [Color32; 3] = [Color32::from_rgb(240, 90, 80), Color32::from_rgb(90, 200, 100), Color32::from_rgb(100, 150, 255)];
const ORANGE: Color32 = Color32::from_rgb(230, 130, 50);
fn font(s: f32) -> egui::FontId {
    egui::FontId::proportional(s)
}
type Ticks = Vec<(f64, String)>;
fn ticks(a: i32, b: i32, step: usize) -> Ticks {
    (a..=b).step_by(step).map(|v| (f64::from(v), v.to_string())).collect()
}
/// Rahmen eines Diagramms: Titel, Achsen, Hilfslinien. `map` bildet Werte auf den Bildschirm ab.
struct Axes {
    p: egui::Painter,
    resp: egui::Response,
    r: egui::Rect,
    x: (f64, f64),
    y: (f64, f64),
}
impl Axes {
    fn new(ui: &mut Ui, w: f32, title: &str, x: (f64, f64, Ticks), y: (f64, f64, Ticks), square: bool) -> Axes {
        let (r, resp) = ui.allocate_exact_size(egui::vec2(w, if square { (w + 10.0).min(330.0) } else { 240.0 }), egui::Sense::hover());
        let p = ui.painter_at(r.intersect(ui.clip_rect()));
        p.text(r.min, egui::Align2::LEFT_TOP, title, font(13.0), INK);
        let mut a = egui::Rect::from_min_max(r.min + egui::vec2(34.0, 26.0), r.max - egui::vec2(10.0, 18.0));
        if square {
            let u = (f64::from(a.width()) / (x.1 - x.0)).min(f64::from(a.height()) / (y.1 - y.0));
            a = egui::Rect::from_min_size(a.min, egui::vec2(((x.1 - x.0) * u) as f32, ((y.1 - y.0) * u) as f32));
        }
        let s = Axes { p, resp, r: a, x: (x.0, x.1), y: (y.0, y.1) };
        for (t, l) in &x.2 {
            let q = s.map(*t, y.0);
            if !l.starts_with(char::is_alphabetic) {
                s.p.vline(q.x, a.y_range(), egui::Stroke::new(1.0_f32, LINE));
            }
            s.p.text(q + egui::vec2(0.0, 3.0), egui::Align2::CENTER_TOP, l, font(10.5), DIM);
        }
        for (t, l) in &y.2 {
            let q = s.map(x.0, *t);
            s.p.hline(a.x_range(), q.y, egui::Stroke::new(1.0_f32, LINE));
            s.p.text(q - egui::vec2(5.0, 0.0), egui::Align2::RIGHT_CENTER, l, font(10.5), DIM);
        }
        s
    }
    fn map(&self, u: f64, v: f64) -> egui::Pos2 {
        let f = |t: f64, r: (f64, f64)| ((t - r.0) / (r.1 - r.0)) as f32;
        egui::pos2(self.r.left() + f(u, self.x) * self.r.width(), self.r.bottom() - f(v, self.y) * self.r.height())
    }
    /// Säule von 0 bis `v`
    fn bar(&self, x: f64, w: f64, v: f64, col: Color32) {
        self.p.rect_filled(egui::Rect::from_two_pos(self.map(x - w / 2.0, 0.0), self.map(x + w / 2.0, v.clamp(self.y.0, self.y.1))), 2.0, col);
    }
    fn near(&self, pts: &[egui::Pos2]) -> Option<usize> {
        let h = self.resp.hover_pos()?;
        (0..pts.len()).min_by(|&a, &b| pts[a].distance(h).total_cmp(&pts[b].distance(h))).filter(|&n| pts[n].distance(h) < 16.0)
    }
    /// Säule unter dem Mauszeiger bei Einheitsbreite
    fn column(&self) -> Option<usize> {
        let h = self.resp.hover_pos().filter(|h| self.r.contains(*h))?;
        Some((self.x.0 + f64::from((h.x - self.r.left()) / self.r.width()) * (self.x.1 - self.x.0)) as usize)
    }
    fn legend(&self, items: &[(Color32, String)]) {
        let mut x = self.r.left() + 6.0;
        for (c, t) in items {
            self.p.circle_filled(egui::pos2(x + 4.0, self.r.top() + 9.0), 4.0, *c);
            x = self.p.text(egui::pos2(x + 12.0, self.r.top() + 9.0), egui::Align2::LEFT_CENTER, t, font(11.0), INK).right() + 12.0;
        }
    }
}
fn plots(ui: &mut Ui, shot: &Path, c: &Correction, tex: &egui::TextureHandle, best: Option<usize>, visible: f32) {
    let rgb = |l: core::V3| { let v = core::lab_rgb(l).map(|v| (core::encode(v) * 255.0) as u8); Color32::from_rgb(v[0], v[1], v[2]) };
    let id = |n: usize| c.fields[n].0.split(' ').next().unwrap_or_default().to_string();
    let name = if c.serial == chart::PASSPORT { c.chart_name.clone() } else { label(c.serial) };
    ui.label(RichText::new(format!("{}   ·   {name}   ·   ΔE Mittel {}   ·   schlechtestes Feld {}   ·   Kreuzprüfung {}", chart::photo_name(shot), de(c.mean(), 2), de(c.max(), 2), de(c.loo, 2))).size(13.0));
    note(ui, "Innen Sollfarbe, außen Foto nach Korrektur, Zahl = ΔE. Blau umrandet: Feld für die Pipette");
    let full = ui.available_width();
    let mut hover: Option<usize> = None;
    // ---- Chart ----
    let s = tex.size_vec2();
    let k = (full / s.x).min(visible * 0.5 / s.y);
    let (r, resp) = ui.allocate_exact_size(s * k, egui::Sense::hover());
    let p = ui.painter_at(r.intersect(ui.clip_rect()));
    p.image(tex.id(), r, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
    let pass = c.serial == chart::PASSPORT;
    let pos = chart::positions();
    for (n, (_, soll, _)) in c.fields.iter().enumerate() {
        // Mitte und halbe Kante der Messfläche in Bildpunkten
        let (m, half) = if pass { (egui::vec2((n % 6) as f32 * 145.0 + 72.5, (n / 6) as f32 * 145.0 + 72.5), 32.0) } else { (egui::vec2(pos[n][0] as f32 / 2.0, pos[n][1] as f32 / 2.0), 20.5) };
        let q = egui::Rect::from_center_size(r.min + m * k, egui::Vec2::splat(half * 2.0 * k));
        let field = q.expand(half * k);
        if resp.hover_pos().is_some_and(|h| field.contains(h)) {
            hover = Some(n);
        }
        p.rect_filled(q, 0.0, rgb(*soll));
        let edge = if soll[0] > 55.0 { Color32::BLACK } else { Color32::WHITE };
        p.rect_stroke(q, 0.0, egui::Stroke::new(1.0_f32, edge), egui::StrokeKind::Outside);
        if best == Some(n) {
            p.rect_stroke(field, 3.0, egui::Stroke::new(3.0_f32, ACCENT), egui::StrokeKind::Outside);
        }
        let t = if c.ok[n] { de(c.de[n], 1) } else { "zu hell".into() };
        p.text(q.center(), egui::Align2::CENTER_CENTER, t, font((half * k * 0.9).clamp(9.0, 15.0)), edge);
    }
    ui.add_space(12.0);
    let w = (full - 28.0) / 2.0;
    // ---- Farbort und Helligkeit ----
    ui.horizontal_top(|ui| {
        let a = Axes::new(ui, w, "Farbort a (waagrecht) / b: Ring Soll, Punkt Foto", (-60.0, 80.0, ticks(-60, 80, 20)), (-60.0, 80.0, ticks(-60, 80, 20)), true);
        ui.add_space(8.0);
        let b = Axes::new(ui, w, "Helligkeit L: Soll (waagrecht) / Foto", (0.0, 100.0, ticks(0, 100, 20)), (0.0, 100.0, ticks(0, 100, 20)), true);
        let ab: Vec<_> = c.fields.iter().map(|f| a.map(f.2[1], f.2[2])).collect();
        let ll: Vec<_> = c.fields.iter().map(|f| b.map(f.1[0], f.2[0])).collect();
        hover = hover.or(a.near(&ab)).or(b.near(&ll));
        b.p.line_segment([b.map(0.0, 0.0), b.map(100.0, 100.0)], egui::Stroke::new(1.0_f32, DIM));
        for (n, (_, soll, _)) in c.fields.iter().enumerate() {
            let on = hover == Some(n);
            let q = a.map(soll[1], soll[2]);
            a.p.line_segment([q, ab[n]], egui::Stroke::new(1.5_f32, INK));
            a.p.circle_stroke(q, 6.0, egui::Stroke::new(1.5_f32, INK));
            a.p.circle(ab[n], 4.0, rgb(*soll), egui::Stroke::new(1.0_f32, Color32::BLACK));
            b.p.circle(ll[n], if on { 7.0 } else { 5.0 }, rgb(*soll), egui::Stroke::new(1.5_f32, INK));
            // bunte Felder im a/b-Bild, Graufelder im Helligkeitsbild beschriften, sonst wird es zu eng
            let col = if on { ACCENT } else { DIM };
            if on || n < 18 {
                a.p.text(q + egui::vec2(8.0, -7.0), egui::Align2::LEFT_CENTER, id(n), font(10.5), col);
            }
            if on || n >= 18 {
                b.p.text(ll[n] + egui::vec2(9.0, 7.0), egui::Align2::LEFT_CENTER, id(n), font(10.5), col);
            }
        }
    });
    ui.add_space(12.0);
    // ---- Abweichungen ----
    ui.horizontal_top(|ui| {
        let top = c.max().ceil().max(3.0);
        let a = Axes::new(ui, w, "Abweichung ΔE je Feld (unter 1 kaum sichtbar)", (0.0, 24.0, (0..24).map(|n| (n as f64 + 0.5, if w > 420.0 || n % 2 == 0 { id(n) } else { String::new() })).collect()), (0.0, top, ticks(0, top as i32, (top as usize / 6).max(1))), false);
        hover = hover.or(a.column().filter(|n| *n < c.fields.len()));
        for n in 0..c.fields.len().min(24) {
            a.bar(n as f64 + 0.5, 0.7, c.de[n], if hover == Some(n) { INK } else if c.ok[n] { ACCENT } else { DIM });
        }
        ui.add_space(8.0);
        let d: Vec<(f64, f64)> = c.fields.iter().skip(18).map(|f| (f.2[1] - f.1[1], f.2[2] - f.1[2])).collect();
        let m = d.iter().fold(1.0f64, |m, v| m.max(v.0.abs()).max(v.1.abs())).ceil();
        let b = Axes::new(ui, w, "Farbstich der Graufelder nach der Korrektur", (0.0, 6.0, (0..6).map(|n| (n as f64 + 0.5, id(18 + n))).collect()), (-m, m * 1.35, ticks(-m as i32, m as i32, (m as usize / 3).max(1))), false);
        b.p.hline(b.r.x_range(), b.map(0.0, 0.0).y, egui::Stroke::new(1.0_f32, DIM));
        for (n, v) in d.iter().enumerate() {
            b.bar(n as f64 + 0.32, 0.3, v.0, ACCENT);
            b.bar(n as f64 + 0.68, 0.3, v.1, ORANGE);
        }
        b.legend(&[(ACCENT, "Δa, + rötlich".into()), (ORANGE, "Δb, + gelblich".into())]);
        hover = hover.or(b.column().filter(|n| *n < d.len()).map(|n| n + 18));
    });
    ui.add_space(12.0);
    // ---- Matrixfit ----
    let soll: Vec<core::V3> = c.fields.iter().map(|f| core::lab_rgb(f.1)).collect();
    let after: Vec<core::V3> = c.fields.iter().map(|f| core::lab_rgb(f.2)).collect();
    if let Some(back) = core::inv(&c.matrix) {
        // Kamerawerte nur auf Neutral gebracht, Helligkeit an den Graufeldern angeglichen
        let cam: Vec<core::V3> = after.iter().map(|v| { let q = core::mv(&back, *v); std::array::from_fn(|i| q[i] / c.neutral[i]) }).collect();
        let g = |v: &[core::V3]| (18..v.len()).filter(|&i| c.ok[i]).map(|i| v[i][1]).sum::<f64>();
        let f = g(&soll) / g(&cam);
        let before: Vec<core::V3> = cam.iter().map(|v| v.map(|x| x * f)).collect();
        ui.horizontal_top(|ui| {
            for (title, v) in [("Fit vor der Farbmatrix: Soll (waagrecht) / Kamera", &before), ("Fit nach der Farbmatrix: Soll (waagrecht) / Foto", &after)] {
                let t: Ticks = [(0.01, "0,01"), (0.03, "0,03"), (0.1, "0,1"), (0.3, "0,3"), (1.0, "1")].into_iter().map(|(v, l): (f64, &str)| (v.log10(), l.into())).collect();
                let a = Axes::new(ui, w, title, (-2.1, 0.1, t.clone()), (-2.1, 0.1, t), true);
                a.p.line_segment([a.map(-2.1, -2.1), a.map(0.1, 0.1)], egui::Stroke::new(1.0_f32, DIM));
                let mut l = vec![];
                for k in 0..3 {
                    let ok: Vec<usize> = (0..v.len()).filter(|&n| c.ok[n]).collect();
                    let mean = ok.iter().map(|&n| soll[n][k]).sum::<f64>() / ok.len().max(1) as f64;
                    let (e, t) = ok.iter().fold((0.0, 0.0), |(e, t), &n| (e + (v[n][k] - soll[n][k]).powi(2), t + (soll[n][k] - mean).powi(2)));
                    l.push((CH[k], format!("{} R² {}", ["R", "G", "B"][k], de(1.0 - e / t, 4))));
                    let pts: Vec<_> = (0..v.len()).map(|n| a.map(soll[n][k].max(0.008).log10(), v[n][k].max(0.008).log10())).collect();
                    hover = hover.or(a.near(&pts));
                    for (n, q) in pts.iter().enumerate() {
                        a.p.circle(*q, if hover == Some(n) { 6.5 } else { 4.0 }, CH[k], egui::Stroke::new(1.0_f32, Color32::BLACK));
                    }
                }
                a.legend(&l);
                ui.add_space(8.0);
            }
        });
        ui.add_space(12.0);
    }
    // ---- Licht und Belichtung ----
    ui.horizontal_top(|ui| {
        let (r, resp) = ui.allocate_exact_size(egui::vec2(w, 240.0), egui::Sense::hover());
        let p = ui.painter_at(r.intersect(ui.clip_rect()));
        p.text(r.min, egui::Align2::LEFT_TOP, c.light.map_or("Beleuchtung: hier nicht messbar".into(), |l| format!("Licht am Chart, {:.0} % Unterschied (ausgeglichen)", l * 100.0)), font(13.0), INK);
        if c.map.len() == 24 {
            let (lo, hi) = c.map.iter().fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
            let (cw, ch) = ((r.width() - 20.0) / 6.0, (r.height() - 30.0) / 4.0);
            for (n, v) in c.map.iter().enumerate() {
                let q = egui::Rect::from_min_size(r.min + egui::vec2((n % 6) as f32 * cw + if n % 6 > 2 { 10.0 } else { 0.0 }, 26.0 + (n / 6) as f32 * ch), egui::vec2(cw - 2.0, ch - 2.0));
                let t = ((v - lo) / (hi - lo).max(1e-9)) as f32;
                let mix = |a: f32, b: f32| (a + (b - a) * t) as u8;
                p.rect_filled(q, 3.0, Color32::from_rgb(mix(28.0, 200.0), mix(48.0, 224.0), mix(84.0, 255.0)));
                p.text(q.center(), egui::Align2::CENTER_CENTER, format!("{:.0} %", v * 100.0), font(12.0), if t > 0.45 { Color32::BLACK } else { Color32::WHITE });
                if resp.hover_pos().is_some_and(|h| q.contains(h)) {
                    hover = Some(n);
                }
            }
        }
        ui.add_space(8.0);
        let peak = |v: &core::V3| v.iter().fold(0.0f64, |a, b| a.max(*b));
        if let Some((n, v)) = c.raw.iter().enumerate().max_by(|a, b| peak(a.1).total_cmp(&peak(b.1))) {
            let a = Axes::new(ui, w, &format!("Belichtung RAW, Feld {}: {}", id(n), if peak(v) < 0.97 { format!("Reserve {} Blenden", de((0.97 / peak(v)).log2(), 1)) } else { "überbelichtet".into() }), (0.0, 3.0, (0..3).map(|k| (k as f64 + 0.5, ["Rot", "Grün", "Blau"][k].into())).collect()), (0.0, 100.0, ticks(0, 100, 20)), false);
            for k in 0..3 {
                a.bar(k as f64 + 0.5, 0.5, v[k] * 100.0, CH[k]);
                a.p.text(a.map(k as f64 + 0.5, v[k] * 100.0) - egui::vec2(0.0, 3.0), egui::Align2::CENTER_BOTTOM, format!("{:.0} %", v[k] * 100.0), font(11.0), INK);
            }
        }
    });
    ui.add_space(10.0);
    if let Some(n) = hover {
        let (name, s, m) = &c.fields[n];
        egui::Tooltip::always_open(ui.ctx().clone(), ui.layer_id(), egui::Id::new("fit_tip"), egui::PopupAnchor::Pointer).show(|ui| {
            ui.strong(chart::nice(name));
            ui.label(format!("Soll  L {}  a {}  b {}", de(s[0], 1), de(s[1], 1), de(s[2], 1)));
            ui.label(format!("Foto  L {}  a {}  b {}", de(m[0], 1), de(m[1], 1), de(m[2], 1)));
            ui.label(format!("ΔE {}", de(c.de[n], 2)));
        });
    }
}

// ---------- Bausteine ----------
const CARD: Color32 = Color32::from_gray(42);
const DIM: Color32 = Color32::from_gray(160);
fn card<R>(ui: &mut Ui, f: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new().fill(CARD).corner_radius(8).inner_margin(12).show(ui, |ui| {
        ui.set_width(ui.available_width());
        f(ui)
    }).inner
}
/// Nebentext
fn note(ui: &mut Ui, t: impl Into<String>) -> egui::Response {
    ui.label(RichText::new(t).size(12.0).color(DIM))
}
/// Hauptaktion einer Ansicht
fn primary(ui: &mut Ui, on: bool, t: &str) -> bool {
    let b = egui::Button::new(RichText::new(t).size(15.0).strong().color(if on { Color32::from_gray(16) } else { DIM })).fill(if on { ACCENT } else { Color32::from_gray(56) });
    ui.add_enabled_ui(on, |ui| ui.add_sized([ui.available_width(), 36.0], b)).inner.clicked()
}
/// Zahl mit Dezimalkomma
fn de(v: f64, n: usize) -> String {
    format!("{v:.n$}").replace('.', ",")
}
fn signed(v: f64) -> String {
    format!("{:+.1}", (v - 1.0) * 100.0).replace("+0.0", "0.0").replace("-0.0", "0.0").replace('.', ",").replace('-', "−")
}
const UV: egui::Rect = egui::Rect { min: egui::pos2(0.0, 0.0), max: egui::pos2(1.0, 1.0) };
/// Größtes mittiges Rechteck mit dem Seitenverhältnis von `size`
fn fitted(size: egui::Vec2, r: egui::Rect) -> egui::Rect {
    egui::Rect::from_center_size(r.center(), size * (r.width() / size.x).min(r.height() / size.y).max(0.0))
}
/// Uhrzeit der Kamera
fn clock(t: Option<i64>) -> String {
    t.map_or("–".into(), |t| format!("{:02}:{:02}:{:02}", t.rem_euclid(86400) / 3600, t.rem_euclid(3600) / 60, t.rem_euclid(60)))
}
fn pause(s: i64) -> String {
    match s / 60 {
        m if m < 60 => format!("{m} min"),
        m if m < 1440 => format!("{} h {:02}", m / 60, m % 60),
        m => format!("{} Tage", (m + 720) / 1440),
    }
}
/// Ungefähre Farbe des Lichts, nur zur Anzeige
fn light_color(k: f64) -> Color32 {
    let t = k.clamp(1500.0, 15000.0) / 100.0;
    let c = |v: f64| v.clamp(0.0, 255.0) as u8;
    let r = if t <= 66.0 { 255.0 } else { 329.7 * (t - 60.0).powf(-0.1332) };
    let g = if t <= 66.0 { 99.47 * t.ln() - 161.12 } else { 288.12 * (t - 60.0).powf(-0.0755) };
    let b = if t >= 66.0 { 255.0 } else if t <= 19.0 { 0.0 } else { 138.52 * (t - 10.0).ln() - 305.04 };
    Color32::from_rgb(c(r), c(g), c(b))
}
/// Fenstersymbol: vier Farbfelder
fn icon() -> egui::IconData {
    let im = image::load_from_memory(include_bytes!("../assets/farbtreu.png")).expect("eingebautes Symbol").to_rgba8();
    egui::IconData { width: im.width(), height: im.height(), rgba: im.into_raw() }
}

// ---------- Hilfe ----------
/// Kleiner Infoknopf mit Erklärung zum Aufklappen.
fn info(ui: &mut Ui, title: &str, text: &str) {
    ui.scope(|ui| {
        ui.spacing_mut().button_padding = egui::vec2(7.0, 2.0);
        ui.menu_button(RichText::new("?").size(13.0).color(ACCENT), |ui| {
            ui.set_max_width(380.0);
            ui.strong(title);
            ui.add(egui::Label::new(text).wrap());
        });
    });
}
fn head(ui: &mut Ui, title: &str, text: &str) {
    ui.horizontal(|ui| {
        ui.heading(title);
        info(ui, title, text);
    });
}
const SHOOT: [(&str, &str); 5] = [
    ("Druck auskühlen lassen", "Einige Minuten warten und die Farbfelder nicht berühren."),
    ("Neutralgrau danebenlegen", "Eine Graukarte oder Weißabgleichkarte, direkt neben das Chart, nicht darauf."),
    ("Gleichmäßiges Tageslicht", "Am Fenster ohne direkte Sonne, Raumlicht aus. Beide im selben Licht, ohne Schatten und Spiegelung."),
    ("Als RAW aufnehmen", "Senkrecht von oben. Das Chart füllt etwa die halbe Bildbreite, alle Eckmarker sind sichtbar."),
    ("Knapp belichten", "Weder das weiße Feld noch das Neutralgrau darf ausfressen."),
];
const HELP_LIST: &str = "Jeder Druck hat eine eigene Nummer. Sie steht auf dem Chart und steckt in den Markern. Dadurch findet Farbtreu auf jedem Foto die passende Eichung.\n\nFür normale Fotos genügt ein geeichtes Chart.";
const HELP_SYNC: &str = "Farbtreu sichert deine Bibliothek im gewählten Ordner, am besten in der Cloud: Charts mit Eichung, Eichfotos, Kameraprofile und die Einstellungen dieses Rechners. Das geschieht beim Start, nach jeder Eichung und nach jedem Übertragen. Deine übrigen Fotos sind nicht dabei.\n\nAuf einem weiteren Rechner denselben Ordner wählen: Farbtreu holt dort Charts, Eichfotos und Kameraprofile. Unterscheiden sich zwei Fassungen, gilt die neuere. In der Sicherung wird nichts gelöscht.\n\n„Verschieben …“ zieht den Ordner samt Inhalt um. Hast du ihn selbst verschoben, sucht Farbtreu ihn in der Nähe und schlägt den Fund vor.";
const HELP_PRINT: &str = "1. ICC-Profil für Drucker und Papier wählen. Es kommt vom Drucker- oder Papierhersteller.\n2. Unter „Farbstich ausgleichen nach“ ein geeichtes Chart wählen. Dessen gemessener Farbstich wird vorab herausgerechnet. Beim ersten Druck „ohne Ausgleich“.\n3. Drucken, in Originalgröße und ohne Farbverbesserung im Treiber.\n\nDas Chart erscheint danach automatisch in der Liste.";
const HELP_REF: &str = "Das Neutralgrau ist der Maßstab: eine Fläche, die alle Farben des Lichts gleich stark zurückwirft. Alle Charts werden daran gemessen, nicht aneinander. Deshalb darf ein Chart selbst einen Farbstich haben, solange er bekannt ist.\n\nEine mit demselben Drucker gedruckte Graukarte eignet sich nicht, sie kann denselben Farbstich haben. Ersatzweise geht mehrfach gefaltetes, weißes Gewindedichtband.";
const HELP_CAL: &str = "Farbtreu vergleicht jedes Graufeld mit der angeklickten Fläche und speichert die Abweichung. Sie wird künftig bei jedem Foto herausgerechnet, das Neutralgrau brauchst du dann nicht mehr.\n\nLiegt ein ColorChecker Passport neben dem Chart, werden stattdessen alle 24 Felder gemessen.";
const FIELDS: [(&str, &str); 6] = [
    ("Reihe A und B", "Farben aus dem Alltag: Haut, Himmel, Laub, Blüten, dazu kräftige Mischfarben. Sie zeigen, wie die Kamera typische Motive wiedergibt."),
    ("Reihe C", "Die Grundfarben Blau, Grün, Rot und ihre Gegenfarben Gelb, Magenta, Cyan. An diesen kräftigen Farben zeigen sich Fehler der Kamera besonders deutlich."),
    ("Reihe D", "Sechs Graustufen von Weiß bis Schwarz für Neutralpunkt, Helligkeit und Belichtung."),
    ("Kreativtafel im Passport", "Leicht getönte Graufelder: Ein Pipettenklick darauf macht das Bild gezielt wärmer oder kühler. Dazu bunte Felder und sehr helle und sehr dunkle Stufen zur Sichtkontrolle. Farbtreu wertet sie nicht aus."),
    ("Weißabgleichtafel", "Große neutrale Fläche für den Weißabgleich in der Kamera oder mit der Pipette."),
    ("Graukarte 18 %", "Nur im Passport Photo 2. Zum Einmessen der Belichtung, ebenfalls neutral."),
];
const HELP_PICK: &str = "Nur nötig, wenn du den Weißabgleich selbst mit der Pipette setzt. Das Feld hat einen bekannten kleinen Farbstich, diese Änderung gleicht ihn aus. Übernimmst du die Werte von Farbtreu, ist nichts zu tun.";
const HELP_CHECK: &str = "Blau umrandet ist das Feld mit dem kleinsten Farbstich. Darauf klickst du in anderen Programmen mit der Weißabgleich-Pipette. Weiß 95 und Grau 20 scheiden aus, sie sind zu hell und zu dunkel.\n\nR und B zeigen, wie weit Rot und Blau vom Neutralgrau abweichen. Ein Foto misst das auf etwa 1 % genau.\n\nFarbtreu selbst verwendet alle Graufelder mit ihren gemessenen Werten. Ein Nachdruck ist dafür nicht nötig.";
const HELP_SCENES: &str = "Jeder farbige Balken ist eine Szene: Fotos im selben Licht. Ein weiteres Chartfoto beginnt automatisch eine neue, eine lange Pause auch. Das erste Chart gilt auch für die Fotos davor. Nummern in Klammern haben noch kein Chart.\n\nTrenner setzen: auf den Balken oder in eine Pause klicken. Rechts davon entsteht eine neue Szene.\nTrenner verschieben: Griff seitlich ziehen.\nTrenner entfernen: Griff nach oben ziehen.\n\nSzene ohne Chart, aber dasselbe Licht wie nebenan? Szene anklicken und rechts deren Chart übernehmen.\n\nTasten: 1 bis 9 Szene, 0 ohne Korrektur, A alles automatisch, X Trenner vor dem markierten Foto, Pfeile blättern, Umschalt+Pfeile erweitern, Strg+Z rückgängig.";
const HELP_LIGHT: &str = "Oben das Chartfoto der Szene, darunter die Werte im Vergleich.\n\nKamera-WB ist der Weißabgleich, den die Kamera gewählt hat. Stand er auf Automatik, zeigt ein großer Sprung anderes Licht. Kleine Unterschiede sind normal, die Automatik schwankt je nach Motiv.\n\nLichtwert ist die Helligkeit aus Blende, Zeit und ISO. Ein Schritt ist eine Blende.";
const HELP_FIT: &str = "Jedes Foto bekommt die Korrektur des letzten Chartfotos davor. Nach einer längeren Pause beginnt eine neue Szene, dafür ist ein neues Chartfoto nötig. Das Chart lässt sich auch von Hand wählen.\n\nΔE ist der Farbabstand zwischen Soll und Foto nach der Korrektur: unter 1 kaum sichtbar, ab 3 deutlich. Die Kreuzprüfung misst Felder, die nicht mitgerechnet wurden.";
const HELP_STEPS: &str = "Diese Schritte sind alles, was Farbtreu festlegt. Der Zuschnitt bleibt unberührt, das RAW wird nie geändert.\n\nDer Feinschliff ist Geschmack, keine Korrektur: Er zieht je Foto die hellsten Stellen auf Weiß und die dunkelsten auf Schwarz, dazu Kontrast und Schärfe. Die Vorschau zeigt ihn angenähert.\n\nDie Werte sind Vorschläge: Weißabgleich, Profil und Objektivkorrektur stehen nach dem Import in den Reglern, wirken sofort, auch beim Export, und lassen sich dort ändern.\n\nGespeichert wird in einer XMP-Datei neben dem RAW und in einem Kameraprofil. Beides zeigt „Dateiinhalt anzeigen“.";
const HELP_MOVE: &str = "1. Fotos übertragen.\n2. Raw-Programm neu starten, damit es das Kameraprofil kennt.\n3. Im Importdialog die Entwicklungseinstellungen auf „Ohne“ stellen, sonst überschreibt die Vorgabe alle Werte. Dann importieren.\n\nSchon importiert? Fotos auswählen und „Metadaten aus Dateien lesen“.\n\nRAW und XMP müssen zusammenbleiben.";

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.receive();
        let drop: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        if !drop.is_empty() {
            if let (Tab::Charts, Some(p)) = (self.tab, drop.iter().find(|p| scene::is_raw(p))) {
                self.step = Step::Calibrate;
                self.shop_open(p.clone());
            } else {
                self.tab = Tab::Photos;
                let one = drop.first().filter(|p| drop.len() == 1 && p.is_dir()).cloned();
                self.open(drop.iter().flat_map(|p| if p.is_dir() { scene::list(p) } else if scene::is_raw(p) { vec![p.clone()] } else { vec![] }).collect());
                self.folder = one;
            }
        }
        egui::TopBottomPanel::top("kopf").show(ctx, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Farbtreu").size(19.0).strong());
                ui.add_space(16.0);
                for (t, n) in [(Tab::Photos, "Fotos"), (Tab::Charts, "Charts"), (Tab::Help, "Hilfe")] {
                    ui.selectable_value(&mut self.tab, t, RichText::new(n).size(15.0));
                }
            });
            ui.add_space(4.0);
        });
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| note(ui, if self.status.is_empty() { "Bereit" } else { &self.status }));
        match self.tab {
            Tab::Photos => {
                egui::TopBottomPanel::top("ablauf").show(ctx, |ui| { ui.add_space(4.0); self.flow_bar(ui); ui.add_space(4.0) });
                if !self.correct {
                    self.assign_view(ctx);
                    self.auto_dialog(ctx);
                    self.self_shot(ctx);
                    return;
                }
                egui::SidePanel::left("liste").default_width(300.0).show(ctx, |ui| { ui.add_space(6.0); self.photo_list(ui) });
                egui::SidePanel::right("korrektur").exact_width(336.0).show(ctx, |ui| self.side(ui));
                egui::CentralPanel::default().show(ctx, |ui| self.preview(ui));
            }
            Tab::Charts => {
                egui::SidePanel::left("charts").exact_width(250.0).show(ctx, |ui| { ui.add_space(6.0); self.chart_list(ui) });
                egui::CentralPanel::default().show(ctx, |ui| self.workshop(ui));
            }
            Tab::Help => {
                egui::SidePanel::left("kapitel").exact_width(250.0).show(ctx, |ui| {
                    ui.add_space(8.0);
                    ui.heading("Anleitung");
                    ui.add_space(6.0);
                    for (i, (t, _)) in guide::GUIDE.iter().enumerate() {
                        if ui.selectable_label(false, *t).clicked() {
                            self.jump = Some(i);
                        }
                    }
                    ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| { ui.add_space(8.0); note(ui, concat!("Farbtreu ", env!("CARGO_PKG_VERSION"))) });
                });
                egui::CentralPanel::default().show(ctx, |ui| self.help(ui));
            }
        }
        self.self_shot(ctx);
    }
    fn raw_input_hook(&mut self, _: &egui::Context, raw: &mut egui::RawInput) {
        if self.shot.as_ref().is_some_and(|s| s.1 > 60) && self.busy() == 0 && !self.loading {
            let e = self.script.pop_front().unwrap_or_default();
            if e.iter().any(|e| matches!(e, egui::Event::PointerButton { modifiers, .. } if modifiers.shift)) {
                raw.modifiers = egui::Modifiers::SHIFT;
            }
            raw.events.extend(e);
        }
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.save_settings();
    }
}
impl App {
    fn help(&mut self, ui: &mut Ui) {
        let jump = self.jump.take();
        egui::ScrollArea::vertical().id_salt("hilfe").auto_shrink(false).show(ui, |ui| {
            ui.set_max_width(760.0);
            for (i, (title, lines)) in guide::GUIDE.iter().enumerate() {
                ui.add_space(8.0);
                let h = card(ui, |ui| {
                    ui.label(RichText::new(*title).size(18.0).strong());
                    ui.add_space(4.0);
                    for l in *lines {
                        // Nummer oder Punkt in einer eigenen Spalte, damit Folgezeilen bündig stehen
                        let (mark, text) = match l.split_once(". ").filter(|x| x.0.parse::<u8>().is_ok()) {
                            Some((n, t)) => (Some(n), t),
                            None => l.strip_prefix("- ").map_or((None, *l), |t| (Some("•"), t)),
                        };
                        if let Some(m) = mark {
                            ui.horizontal_top(|ui| {
                                ui.add_sized([18.0, 18.0], egui::Label::new(RichText::new(m).color(ACCENT)));
                                ui.add(egui::Label::new(text).wrap());
                            });
                        } else if let Some((a, b)) = text.split_once(" | ") {
                            ui.label(RichText::new(a).strong());
                            ui.add(egui::Label::new(RichText::new(b).color(Color32::from_gray(185))).wrap());
                            ui.add_space(3.0);
                        } else {
                            ui.add(egui::Label::new(text).wrap());
                        }
                        ui.add_space(2.0);
                    }
                    ui.min_rect()
                });
                if jump == Some(i) {
                    ui.scroll_to_rect_animation(h.expand(14.0), Some(egui::Align::Min), egui::style::ScrollAnimation::none());
                }
            }
            // Platz, damit auch das letzte Kapitel nach oben springen kann
            ui.add_space(ui.clip_rect().height() * 0.5);
        });
    }
    /// Nur für die Entwicklung: FARBTREU_SHOT=datei.png speichert ein Bild des Fensters und beendet das Programm.
    fn self_shot(&mut self, ctx: &egui::Context) {
        let Some((p, n)) = &mut self.shot else { return };
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
        let img = ctx.input(|i| i.events.iter().find_map(|e| if let egui::Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None }));
        if let Some(im) = img {
            let raw: Vec<u8> = im.pixels.iter().flat_map(|c| [c.r(), c.g(), c.b()]).collect();
            if let Some(b) = image::RgbImage::from_raw(im.size[0] as u32, im.size[1] as u32, raw) {
                let _ = b.save(&*p);
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        *n += 1;
        let n = *n;
        if n == 40 && std::env::var_os("FARBTREU_ICC").is_some() {
            (self.tab, self.step) = (Tab::Charts, Step::Print);
            self.set.icc = std::env::var_os("FARBTREU_ICC").map(PathBuf::from);
        }
        // FARBTREU_SHOP=1..4: Werkstatt-Schritt zeigen, FARBTREU_SHOP_PHOTO: Foto dazu
        if let (40, Some(k)) = (n, std::env::var("FARBTREU_SHOP").ok()) {
            (self.tab, self.step) = (Tab::Charts, match k.as_str() { "1" => Step::Print, "2" => Step::Shoot, "3" => Step::Calibrate, _ => Step::Check });
            if let Some(n) = std::env::var("FARBTREU_SHOP_CHART").ok().and_then(|v| v.parse().ok()) {
                self.shop_chart = n;
            }
            if let Some(p) = std::env::var_os("FARBTREU_SHOP_PHOTO") {
                self.shop_open(p.into());
            }
        }
        // FARBTREU_HELP=Kapitel zeigt die Hilfe
        if let (40, Some(k)) = (n, std::env::var("FARBTREU_HELP").ok().and_then(|v| v.parse().ok())) {
            (self.tab, self.jump) = (Tab::Help, Some(k));
        }
        if n == 40 && !self.paths.is_empty() {
            self.cur = Some(std::env::var("FARBTREU_NR").ok().and_then(|n| n.parse().ok()).unwrap_or(0));
            self.sel = HashSet::from([self.cur.unwrap_or(0)]);
            // FARBTREU_PHASE=2 zeigt den Schritt „Korrektur“
            self.correct = std::env::var_os("FARBTREU_PHASE").is_some();
        }
        if n > 60 && !self.loading && !self.shop_busy && !self.shot_sent && self.busy() == 0 && self.script.is_empty() {
            self.shot_sent = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
        }
    }
}

/// FARBTREU_KEYS="X;2;c:120,300;d:120,300,60,200;m:120,300": Tasten (S+ Umschalt, C+ Strg), Klick (s: mit Umschalt), Ziehen (h: ohne Loslassen), Zeigen für Prüfläufe mit FARBTREU_SHOT.
fn script() -> std::collections::VecDeque<Vec<egui::Event>> {
    use egui::{Event, PointerButton::Primary, pos2};
    let mut out = std::collections::VecDeque::new();
    for w in std::env::var("FARBTREU_KEYS").unwrap_or_default().split(';').filter(|w| !w.is_empty()) {
        let shift = if w.starts_with("s:") { egui::Modifiers::SHIFT } else { Default::default() };
        let press = |pos, pressed| Event::PointerButton { pos, button: Primary, pressed, modifiers: shift };
        if let Some((kind, v)) = w.split_once(':') {
            let v: Vec<f32> = v.split(',').filter_map(|x| x.parse().ok()).collect();
            let (Some(&x), Some(&y)) = (v.first(), v.get(1)) else { continue };
            let a = pos2(x, y);
            out.extend([vec![Event::PointerMoved(a)], vec![]]);
            if matches!(kind, "d" | "h") && v.len() == 4 {
                let b = pos2(v[2], v[3]);
                out.push_back(vec![press(a, true)]);
                out.extend((1..=6).map(|k| vec![Event::PointerMoved(a + (b - a) * (k as f32 / 6.0))]));
                if kind == "d" {
                    out.push_back(vec![press(b, false)]);
                }
            } else if matches!(kind, "c" | "s") {
                out.extend([vec![press(a, true)], vec![press(a, false)]]);
            }
        } else if let Some(key) = egui::Key::from_name(w.rsplit('+').next().unwrap_or(w)) {
            let modifiers = if w.starts_with("S+") { egui::Modifiers::SHIFT } else if w.starts_with("C+") { egui::Modifiers { ctrl: true, command: true, ..Default::default() } } else { Default::default() };
            out.extend([true, false].map(|pressed| vec![Event::Key { key, physical_key: None, pressed, repeat: false, modifiers }]));
        }
        out.extend([vec![], vec![], vec![]]);
    }
    out
}
/// Neutrales Grau als Umgebung, damit die Oberfläche das Farburteil nicht beeinflusst.
fn style(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = Color32::from_gray(32);
    v.window_fill = Color32::from_gray(46);
    v.extreme_bg_color = Color32::from_gray(24);
    v.selection.bg_fill = Color32::from_rgb(52, 86, 136);
    v.override_text_color = Some(Color32::from_gray(225));
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.corner_radius = 6.into();
    }
    ctx.set_theme(egui::Theme::Dark);
    ctx.set_visuals(v);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 7.0);
        s.spacing.button_padding = egui::vec2(10.0, 6.0);
        s.text_styles.insert(egui::TextStyle::Body, egui::FontId::proportional(14.0));
        s.text_styles.insert(egui::TextStyle::Button, egui::FontId::proportional(14.0));
        s.text_styles.insert(egui::TextStyle::Heading, egui::FontId::proportional(18.0));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Läuft nur mit eigenem FARBTREU_HOME, damit nie die echten Eichungen berührt werden.
    #[test]
    fn sync_keeps_the_newer_file_and_a_backup() {
        if std::env::var_os("FARBTREU_HOME").is_none() {
            return println!("übersprungen: FARBTREU_HOME nicht gesetzt");
        }
        let d = std::env::temp_dir().join(format!("farbtreu-sync-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let mut c = serde_json::from_str::<Chart>(include_str!("../testdata/chart.json")).unwrap();
        (c.serial, c.name) = (30, "a".into());
        c.save().unwrap();
        chart::sync(&d).unwrap();
        assert_eq!(chart::sync(&d).unwrap(), (0, 0));
        let there = d.join("Farbtreu Charts/FT-0030.json");
        c.name = "b".into();
        std::fs::write(&there, serde_json::to_string(&c).unwrap()).unwrap();
        std::fs::File::options().write(true).open(&there).unwrap().set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(60)).unwrap();
        assert_eq!(chart::sync(&d).unwrap(), (1, 0));
        let p = Chart::path(30);
        assert!(std::fs::read_to_string(&p).unwrap().contains("\"b\"") && std::fs::read_to_string(p.with_extension("json.bak")).unwrap().contains("\"a\""));
        std::fs::remove_file(&there).unwrap();
        assert_eq!(chart::sync(&d).unwrap(), (0, 1));
        assert!(chart::sync(&d.join("fehlt")).is_err());
        // Verschieben, auch in einen Ort mit vorhandenem Ordner, und Wiederfinden nach fremdem Umzug
        let (old, x, y) = (chart::shared_dir(&d), d.join("x"), d.join("y"));
        std::fs::create_dir_all(x.join("Farbtreu Charts")).and_then(|()| std::fs::create_dir_all(&y)).unwrap();
        let a = chart::move_shared(&old, &x).unwrap();
        assert!(a == x.join("Farbtreu Charts") && a.join("FT-0030.json").exists() && !old.exists());
        assert!(chart::move_shared(&a, &x).is_err());
        let b = chart::move_shared(&a, &y).unwrap();
        assert!(b.join("FT-0030.json").exists() && !a.exists());
        // Sicherung: Eichfoto geht hin und kommt zurück, Einstellungen nur hin
        let raw = d.join("DSC_1.NEF");
        std::fs::write(&raw, b"raw").unwrap();
        chart::keep_photo(30, &raw).unwrap();
        std::fs::write(chart::home().join("zuordnung.json"), "{}").unwrap();
        assert_eq!(chart::sync(&b).unwrap(), (0, 1));
        let photo = chart::gauge_photo(30).unwrap();
        assert!(b.join("Eichfotos/FT-0030 DSC_1.NEF").exists() && std::fs::read_dir(b.join("Einstellungen")).unwrap().count() == 1);
        std::fs::remove_file(&photo).unwrap();
        assert_eq!((chart::sync(&b).unwrap(), chart::gauge_photo(30)), ((1, 0), Some(photo.clone())));
        std::fs::remove_file(photo).unwrap();
        assert_eq!((chart::shared_dir(&b), chart::find_shared(&a)), (b.clone(), Some(b)));
        let _ = (std::fs::remove_file(&p), std::fs::remove_file(p.with_extension("json.bak")), std::fs::remove_dir_all(&d));
    }
}
