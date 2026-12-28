#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Farbtreu: print a test chart, detect scenes, store color corrections for the raw editor, transfer photos.
mod chart;
mod guide;
mod core;
mod marker;
mod scene;
#[cfg(test)]
mod sim;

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
    // farbtreu --raw FILE ...: raw patch and background values as JSON lines, for studying the method
    if args.first().is_some_and(|a| a == "--raw") {
        args[1..].iter().for_each(|f| println!("{}", scene::raw_values(Path::new(f)).unwrap_or_else(|e| format!("{f}: {e}"))));
        return Ok(());
    }
    // farbtreu --light FILE ...: light value and light color as used for the "Different light?" hint, and the automatic scene
    if args.first().is_some_and(|a| a == "--light") {
        let all: Vec<Photo> = args[1..].par_iter().map(|f| scene::scan(Path::new(f))).collect();
        let scenes = scene::anchors(&all, Settings::default().valid);
        all.iter().zip(scenes).for_each(|(p, s)| println!("{} {} EV {:.1?} warm {:.2?} {:?} scene {}", App::stem(&p.path), clock(p.time), p.ev, p.warm, p.chart, App::stem(&all[s].path)));
        return Ok(());
    }
    // farbtreu --gauge FILE.NEF U V SERIAL show|save: calibrate gray patches (position of the neutral reference in the upright image, 0..1)
    if let [a, f, u, v, n, save] = args.as_slice() {
        if a == "--gauge" {
            match scene::calibrate(Path::new(f), u.parse().unwrap_or(0.0), v.parse().unwrap_or(0.0), &chart::load_all().unwrap_or_default(), n.parse().unwrap_or(0)) {
                Ok(c) => {
                    println!("{} {:.4?}", label(c.serial), c.gray);
                    c.patches[18..].iter().for_each(|p| println!("  {} {:<8} {:.2?}", p.id, p.name, p.lab));
                    if save == "save" {
                        println!("saved: {:?}", c.save());
                    }
                }
                Err(e) => println!("{e}"),
            }
            return Ok(());
        }
    }
    // farbtreu --render FILE.png PROFILE.icc BASE(0=none) chart|card: write the print file, print nothing
    if let [a, out, icc, base, kind] = args.as_slice() {
        if a == "--render" {
            let all = chart::load_all().unwrap_or_default();
            let b = base.parse::<u32>().ok().filter(|b| *b > 0).and_then(|b| all.iter().find(|c| c.serial == b));
            match chart::render(2, "Corrected", "", Path::new(icc), b, kind == "card", chart::is_cmyk(Path::new(icc))).and_then(|r| r.save_png(Path::new(out)).map(|()| r.expect)) {
                Ok(e) => e.iter().for_each(|(n, s, l)| println!("{n:<14} target {s:?} expected {l:.1?}")),
                Err(e) => println!("{e}"),
            }
            return Ok(());
        }
    }
    // farbtreu --new SERIAL BASE(0=none) PROFILE.icc PRINTER NAME FILE.png: create a chart and write the print file
    if let [a, serial, base, icc, printer, name, out] = args.as_slice() {
        if a == "--new" {
            let all = chart::load_all().unwrap_or_default();
            let (serial, base) = (serial.parse().unwrap_or(0), base.parse::<u32>().unwrap_or(0));
            if !(1..=chart::MAX_SERIAL).contains(&serial) || all.iter().any(|c| c.serial == serial) {
                println!("Serial number invalid or already used");
                std::process::exit(1);
            }
            let b = all.iter().find(|c| base > 0 && c.serial == base);
            match chart::render(serial, name, printer, Path::new(icc), b, false, chart::is_cmyk(Path::new(icc))).and_then(|r| r.save_png(Path::new(out)).and_then(|()| r.chart.map_or(Ok(()), |c| c.save())).map(|()| r.expect)) {
                Ok(e) => e.iter().for_each(|(n, s, l)| println!("{n:<14} target {s:?} expected {l:.1?}")),
                Err(e) => println!("{e}"),
            }
            return Ok(());
        }
    }
    // test images need a known size
    let win = if std::env::var_os("FARBTREU_SHOT").is_some() { Window::default() } else { load_settings().window };
    let opt = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size(win.size).with_min_inner_size([1040.0, 640.0]).with_icon(icon()).with_drag_and_drop(true),
        ..Default::default()
    };
    eframe::run_native("Farbtreu", opt, Box::new(move |cc| Ok(Box::new(App::new(cc, args.first().map(PathBuf::from))))))
}

/// Evaluation without a window: farbtreu --check [--chart SERIAL] FILE.NEF ...
fn check(args: &[String]) {
    let (want, files) = match args { [a, n, rest @ ..] if a == "--chart" => (n.parse().ok(), rest), _ => (None, args) };
    let charts = chart::load_all().unwrap_or_default();
    for f in files {
        let t = std::time::Instant::now();
        let p = scene::scan(Path::new(f));
        let t1 = t.elapsed();
        match scene::solve_chart(Path::new(f), &charts, want) {
            Ok(c) => println!(
                "{f}\n  Charts in the photo {:?}, outlines {:.3?}\n  White balance {:?} eyedropper {:?}\n  {} {} preview chart {:?} | dE {:.2} max {:.2} LOO {:.2} veil {:.3?} odd {:?} two lights {:.1} light {:.0} % gray spread {:?}\n  neutral {:.4?}\n  matrix {:.4?}\n  profile name {} / {}\n  scan {t1:.0?}, total {:.0?}",
                c.seen, c.frames, c.wb, c.pick, label(c.serial), c.camera, p.chart, c.mean(), c.max(), c.loo, c.veil, c.odd, c.two_lights, c.light.unwrap_or(0.0) * 100.0, c.gray_spread, c.neutral, c.matrix, scene::profile_name(&p, c.serial, scene::Steps::default()), scene::adobe_model(&c.camera), t.elapsed()
            ),
            Err(e) => println!("{f}: {e}"),
        }
    }
}

/// Where chart photos go when copying or moving
#[derive(PartialEq, Clone, Copy, serde::Serialize, serde::Deserialize)]
enum ChartPhotos {
    With,
    Goner,
    Folder,
    Leave,
    Delete,
}
impl ChartPhotos {
    /// Choices that make sense for a kind of transfer
    fn choices(mode: Mode) -> &'static [ChartPhotos] {
        match mode {
            Mode::Copy => &[ChartPhotos::With, ChartPhotos::Goner, ChartPhotos::Folder, ChartPhotos::Leave],
            Mode::Move => &[ChartPhotos::With, ChartPhotos::Goner, ChartPhotos::Folder, ChartPhotos::Leave, ChartPhotos::Delete],
            Mode::InPlace => &[ChartPhotos::With, ChartPhotos::Goner, ChartPhotos::Folder, ChartPhotos::Delete],
        }
    }
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Settings {
    source: Option<PathBuf>,
    /// Open an inserted memory card automatically
    auto_card: bool,
    target: Option<PathBuf>,
    mode: Mode,
    by_day: bool,
    steps: scene::Steps,
    /// Minutes before and after a chart photo in which it applies
    valid: i64,
    chart_photos: ChartPhotos,
    /// Photos marked as goners are not copied or moved
    skip_goners: bool,
    icc: Option<PathBuf>,
    /// A photo lab prints the chart, not the own printer
    lab: bool,
    printer: String,
    /// Width of the images in the timeline
    thumb: f32,
    /// Last photo per chart, so that "Check" shows the evaluation again
    shots: std::collections::BTreeMap<u32, PathBuf>,
    window: Window,
}
/// The window as it was when the program was last closed
#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Window {
    size: [f32; 2],
    maximized: bool,
    fullscreen: bool,
}
impl Default for Window {
    fn default() -> Self {
        Window { size: [1320.0, 840.0], maximized: true, fullscreen: false }
    }
}
/// How a print is calibrated
#[derive(PartialEq, Clone, Copy)]
enum Gauge {
    Gray,
    Colors,
}
impl Default for Settings {
    fn default() -> Self {
        Settings { source: None, auto_card: true, target: None, mode: Mode::Copy, by_day: true, steps: scene::Steps::default(), valid: 10, chart_photos: ChartPhotos::With, skip_goners: true, icc: None, lab: false, printer: String::new(), thumb: 150.0, shots: Default::default(), window: Window::default() }
    }
}
fn log_path() -> PathBuf {
    chart::home().join("log.txt")
}
/// Appends, never overwrites.
fn write_log(lines: &[String]) -> std::io::Result<()> {
    use std::io::Write;
    std::fs::create_dir_all(chart::home())?;
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(log_path())?;
    writeln!(f, "{} {:02}:{:02} UTC  {}\n", chart::date(t.div_euclid(86400)), t / 3600 % 24, t / 60 % 60, lines.join("\n"))
}
fn settings_path() -> PathBuf {
    chart::home().join("settings.json")
}
fn load_settings() -> Settings {
    std::fs::read_to_string(settings_path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

enum Msg {
    Photo(u64, usize, Box<Photo>),
    Solved(u64, PathBuf, Result<Correction, String>),
    Preview(u64, Result<(Option<Img>, Option<Img>, Option<scene::Tone>), String>),
    /// Eyedropper: file name, photos that get the white balance
    Spot(String, Vec<String>, Result<(u32, i32), String>),
    Moved(Result<(PathBuf, bool), String>),
    /// Number of deleted chart photos
    MoveEnd(usize),
    Printers(Vec<String>),
    Rendered(u64, Result<Box<Rendered>, String>),
    Printed(Result<String, String>),
    Calibrated(Result<Box<Chart>, String>),
    Synced(Result<(usize, usize), String>),
    /// Memory card inserted (drive and its RAW files) or removed
    Card(Option<(PathBuf, Vec<PathBuf>)>),
    /// Photo in the chart workshop: image and evaluation
    Stored(Result<(), String>),
    Found(Option<PathBuf>),
    Shop(PathBuf, Option<Img>, Box<Result<Correction, String>>),
}
/// Filter by mark
#[derive(PartialEq, Clone, Copy)]
enum Show {
    All,
    Keepers,
    Open,
    Goners,
}
#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Photos,
    Charts,
    Help,
}
/// Steps of the chart workshop
#[derive(PartialEq, Clone, Copy)]
enum Step {
    Print,
    Shoot,
    Calibrate,
    Check,
}
#[derive(PartialEq, Clone, Copy)]
enum View {
    /// Evaluation of the chart photo that belongs to it
    Fit,
    /// Before and after in one image with a slider
    Split,
    Both,
    Before,
    After,
}
struct Hist {
    bins: [[f32; 64]; 3],
    mean: [f64; 3],
    /// Share of pure black and pure white in percent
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
    /// Where the photos are now
    paths: Vec<PathBuf>,
    /// Chart photos deleted at the end
    deleted: usize,
}

/// Assignments changed by hand: photo -> chart photo or none, identified by name and capture time
type Manual = HashMap<String, Option<String>>;
fn manual_path() -> PathBuf {
    chart::home().join("scenes.json")
}
/// From this mean ΔE on, something is probably wrong with the chart photo
const POOR: f64 = 3.0;
/// Below this color temperature a calibration photo is not daylight
const WARM: u32 = 4000;
/// What was evened out on the chart, None: nothing
fn chart_notes(c: &Correction) -> Option<String> {
    let mut v = vec![];
    let r = c.veil.map(|v| v * 100.0);
    if r[0].max(r[1]) > 0.0 {
        v.push(if chart::is_factory(c.serial) { format!("Reflection of {:.0} % subtracted", r[0]) } else { format!("Reflection subtracted: left {:.0} %, right {:.0} %", r[0], r[1]) });
    }
    if c.two_lights > 0.0 {
        v.push(format!("Halves in light of different color ({:.0} %), evened out", c.two_lights));
    }
    if !c.odd.is_empty() {
        v.push(format!("Left out, does not fit: {}", c.odd.iter().filter_map(|&n| c.fields.get(n)).map(|f| f.0.as_str()).collect::<Vec<_>>().join(", ")));
    }
    (!v.is_empty()).then(|| v.join("\n"))
}
const HELP_NOTES: &str = "Reflections add the same light to all patches of a half. Farbtreu calculates it from the known patch colors and subtracts it, separately for each half. Patches that do not fit at all, for example under a finger, are left out.\n\nA photo without reflections is still the better choice.";
/// Selected photos are being dragged
struct Dragged;
/// Mark on a photo, as text
fn badge(p: &egui::Painter, r: egui::Rect, flag: Option<i32>) {
    let (t, back, ink) = match flag {
        Some(1) => ("✔ Keeper", Color32::from_gray(235), Color32::from_gray(16)),
        Some(-1) => ("✖ Goner", Color32::from_gray(20), Color32::from_gray(235)),
        _ => return,
    };
    let g = p.layout_no_wrap(t.into(), font(11.0), ink);
    let b = egui::Rect::from_min_size(r.left_bottom() + egui::vec2(3.0, -20.0), g.size() + egui::vec2(8.0, 4.0));
    p.rect(b, 3.0, back, egui::Stroke::new(1.0_f32, Color32::from_gray(140)), egui::StrokeKind::Inside);
    p.galley(b.min + egui::vec2(4.0, 2.0), g, ink);
}
/// Color of a scene. The number is always shown with it.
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
    // photos
    /// Inserted memory card
    sd: Option<PathBuf>,
    /// Folder the shown photos come from
    folder: Option<PathBuf>,
    epoch: u64,
    paths: Vec<PathBuf>,
    photos: Vec<Option<Photo>>,
    thumbs: HashMap<usize, egui::TextureHandle>,
    solved: HashMap<PathBuf, Option<Result<Correction, String>>>,
    manual: Manual,
    /// Earlier states for "Undo"
    undo: Vec<Manual>,
    /// Chart photos by capture time: scene 1, 2, 3 ...
    scenes: Vec<PathBuf>,
    /// per photo: suspected different light than at the assigned chart
    hints: Vec<Option<&'static str>>,
    /// Photo that should become visible in the list
    reveal: Option<usize>,
    /// Photos with a detected chart
    charted: HashSet<PathBuf>,
    /// Scenes with several charts: the chart photo that is used
    best: HashMap<PathBuf, PathBuf>,
    /// Show the steps for printing from a card
    matte: bool,
    gauge: Gauge,
    /// Frames left to maximize the window or make it full screen. Doing it when the window is created leaves it small on Windows.
    restore: u8,
    /// The next click into the photo measures a neutral spot; Some(true) while measuring
    dropper: Option<bool>,
    /// Program icon for the about page
    logo: egui::TextureHandle,
    /// White balance being dragged, written on release
    wb_edit: Option<(u32, i32)>,
    /// Last white balance set by hand and the photo it came from
    wb_last: Option<((u32, i32), String)>,
    /// Photos shown in the list of the second step
    show: Show,
    /// Confirmation before all manual assignments are dropped
    ask_auto: bool,
    /// A scene border is being dragged
    pulling: bool,
    /// Scene last scrolled into the bar
    chip_at: Option<(usize, PathBuf)>,
    /// Second step "Correction" instead of "Assign"
    correct: bool,
    /// Position of the slider between before and after, 0 to 1
    wipe: f32,
    /// per photo: path of the chart photo
    link: Vec<Option<PathBuf>>,
    sel: HashSet<usize>,
    cur: Option<usize>,
    only_sel: bool,
    preview_id: u64,
    preview_key: Option<(PathBuf, Option<PathBuf>, bool, Option<(u32, i32)>)>,
    /// R, G, B histogram and averages for before and after
    hist: [Option<Hist>; 2],
    xmp_view: Option<(String, String)>,
    /// Full-size preview, and the part of it currently shown at display size
    source: [Option<Img>; 2],
    /// The shown photo has no correction: “after” equals “before”
    plain: bool,
    /// Tones of the shown photo
    tone: Option<scene::Tone>,
    unsaved: bool,
    shown: [Option<((u64, usize, usize, Option<(scene::Steps, Option<scene::Tone>)>), egui::TextureHandle)>; 2],
    preview_err: Option<String>,
    loading: bool,
    // chart workshop, independent of the photo area
    step: Step,
    sync: Option<PathBuf>,
    sync_state: String,
    /// Some: the folder is missing at the remembered place; contains the match found nearby
    sync_found: Option<Option<PathBuf>>,
    shop_chart: u32,
    shop_photo: Option<PathBuf>,
    shop_tex: Option<egui::TextureHandle>,
    shop_corr: Option<Result<Correction, String>>,
    /// Large photo under "Check" instead of the evaluation
    shop_big: bool,
    shop_busy: bool,
    job: Job,
    // print
    printers: Vec<String>,
    serial: u32,
    name: String,
    rendered: Option<Box<Rendered>>,
    sheet: Option<egui::TextureHandle>,
    dev: Option<printing::Settings>,
    confirm: bool,
    confirm_move: bool,
    /// Serial number of the calibrated print whose errors are compensated
    base: Option<u32>,
    card: bool,
    render_id: u64,
    /// The preview for the current print settings has been requested or is done
    render_asked: bool,
    render_error: Option<String>,
    /// Chart whose deletion has to be confirmed
    delete: Option<u32>,
    view: View,
    /// Photo for which the view was last chosen
    viewed: Option<PathBuf>,
    /// View last chosen, applies to every photo that is not a chart photo
    last_view: View,
    /// The shown photo is a chart photo
    on_chart: bool,
    /// Help chapter to jump to
    jump: Option<usize>,
    sheets: HashMap<(PathBuf, u32), egui::TextureHandle>,
    shot: Option<(PathBuf, u32)>,
    shot_sent: bool,
    /// For test runs only: input events, one bundle per frame
    script: std::collections::VecDeque<Vec<egui::Event>>,
    /// First start, or the library folder is gone: ask for its location before anything else
    setup: Option<Setup>,
}
struct Setup {
    library: PathBuf,
    backup: Option<PathBuf>,
    open: Option<PathBuf>,
    error: String,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, open: Option<PathBuf>) -> App {
        style(&cc.egui_ctx);
        App::start(cc.egui_ctx.clone(), open)
    }
    fn start(ctx: egui::Context, open: Option<PathBuf>) -> App {
        chart::upgrade_library();
        let (tx, rx) = channel();
        let set = load_settings();
        let restore = if (set.window.maximized || set.window.fullscreen) && std::env::var_os("FARBTREU_SHOT").is_none() { 30 } else { 0 };
        let setup = (!chart::home().exists()).then(|| Setup { library: chart::home(), backup: None, open: open.clone(), error: String::new() });
        let (charts, status) = match if setup.is_some() { Ok(vec![]) } else { chart::load_all() } {
            Ok(c) => (c, String::new()),
            Err(e) => (vec![], e),
        };
        let i = icon();
        let im = egui::ColorImage::from_rgba_unmultiplied([i.width as usize, i.height as usize], &i.rgba);
        let logo = ctx.load_texture("logo", im, egui::TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear)));
        let mut a = App {
            logo, ctx, tx, rx, tab: Tab::Photos, set, status, sd: None, folder: None, epoch: 0, paths: vec![], photos: vec![], thumbs: HashMap::new(), solved: HashMap::new(),
            manual: std::fs::read_to_string(manual_path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default(), undo: vec![], scenes: vec![], hints: vec![], reveal: None, charted: HashSet::new(), best: HashMap::new(), matte: false, gauge: Gauge::Gray, restore, dropper: None, wb_edit: None, wb_last: None, show: Show::All, ask_auto: false, pulling: false, chip_at: None, correct: false, wipe: 0.5, link: vec![], sel: HashSet::new(), cur: None, only_sel: false, preview_id: 0, preview_key: None, hist: [None, None], xmp_view: None, source: [None, None], tone: None, unsaved: false, shown: [None, None],
            preview_err: None, loading: false, step: Step::Shoot, sync: chart::sync_dir(), sync_state: String::new(), sync_found: None, shop_chart: 1, shop_photo: None, shop_tex: None, shop_corr: None, shop_big: false, shop_busy: false, job: Job::default(), printers: vec![], serial: 1, name: "My test chart".into(), rendered: None, sheet: None,
            dev: None, confirm: false, confirm_move: false, base: None, card: false, render_id: 0, render_asked: false, render_error: None, delete: None, view: View::Split, last_view: View::Split, on_chart: false, plain: false, viewed: None, jump: None, sheets: HashMap::new(), shot: std::env::var_os("FARBTREU_SHOT").map(|p| (p.into(), 0)), shot_sent: false, script: script(), charts, setup,
        };
        if a.setup.is_some() {
            return a;
        }
        a.serial = a.next_serial();
        a.shop_chart = a.charts.iter().rev().find(|c| !chart::is_factory(c.serial)).map_or(1, |c| c.serial);
        a.set.icc = a.set.icc.take().filter(|p| p.exists());
        if a.charts.iter().all(|c| chart::is_factory(c.serial)) {
            a.step = Step::Print;
        }
        a.base = a.charts.iter().rev().find(|c| !chart::is_factory(c.serial) && !c.gray.is_empty()).map(|c| c.serial);
        a.spawn(|tx| {
            let _ = tx.send(Msg::Printers(printing::printers()));
        });
        // earlier versions stored the parent folder
        if let Some(p) = a.sync.as_ref().map(|d| chart::shared_dir(d)).filter(|p| p.is_dir() && Some(p) != a.sync.as_ref()) {
            let _ = chart::set_sync_dir(Some(&p));
            a.sync = Some(p);
        }
        let n = scene::renew_profiles();
        if n > 0 {
            a.status = "Camera profiles were converted to the new layout, color values are unchanged. Restart your raw editor, then choose “Read Metadata from Files”.".into();
        }
        a.start_sync();
        if let Some(p) = open {
            if p.is_dir() { a.open_folder(p) } else { a.open(vec![p]) }
        }
        a.watch_card();
        a
    }
    fn next_serial(&self) -> u32 {
        chart::next_serial(&self.charts.iter().map(|c| c.serial).collect::<Vec<_>>(), &chart::retired())
    }
    fn spawn(&self, f: impl FnOnce(&Sender<Msg>) + Send + 'static) {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            f(&tx);
            ctx.request_repaint();
        });
    }
    fn save_settings(&self) {
        if self.setup.is_some() {
            return;
        }
        if let Ok(s) = serde_json::to_string_pretty(&self.set) {
            let _ = std::fs::create_dir_all(chart::home()).and_then(|()| std::fs::write(settings_path(), s));
        }
    }

    /// Reports every two seconds whether a memory card has appeared or disappeared.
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
        self.status = if paths.is_empty() { "No RAW files found".into() } else { String::new() };
        self.paths = paths.clone();
        let (tx, ctx, ep) = (self.tx.clone(), self.ctx.clone(), self.epoch);
        std::thread::spawn(move || {
            // at most 8 files at a time: easy on card and memory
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
        let want = self.photos.iter().flatten().find(|f| f.path == p).and_then(|f| self.wanted(f));
        let (ep, charts) = (self.epoch, self.charts.clone());
        self.spawn(move |tx| {
            let r = scene::solve_chart(&p, &charts, want);
            let _ = tx.send(Msg::Solved(ep, p, r));
        });
    }
    /// Entry in the manual assignments: which chart counts if a photo shows several
    fn chart_key(p: &Photo) -> String {
        format!("chart {}", scene::key(p))
    }
    fn wanted(&self, p: &Photo) -> Option<u32> {
        self.manual.get(&Self::chart_key(p))?.as_ref()?.parse().ok()
    }
    /// Evaluates the photos again for which another chart was chosen since `old`
    fn rechart(&mut self, old: &Manual) {
        let changed: Vec<PathBuf> = self.photos.iter().flatten().filter(|p| { let k = Self::chart_key(p); old.get(&k) != self.manual.get(&k) }).map(|p| p.path.clone()).collect();
        changed.into_iter().for_each(|p| self.solve(p));
    }
    /// If the chart photo behind photo `i` shows several charts: which one counts
    fn chart_choice(&mut self, ui: &mut Ui, i: usize) {
        let Some(shot) = self.link[i].as_ref().map(|l| self.chart_of(l).clone()) else { return };
        let Some(key) = self.photos.iter().flatten().find(|p| p.path == shot).map(Self::chart_key) else { return };
        let by_hand = self.manual.contains_key(&key);
        let (seen, now) = match self.solved.get(&shot) {
            Some(Some(Ok(c))) if c.seen.len() > 1 => (c.seen.clone(), Some((c.serial, c.mean()))),
            Some(Some(Err(_))) if by_hand => (vec![], None),
            _ => return,
        };
        let mut pick: Option<Option<u32>> = None;
        ui.add_space(4.0);
        if !seen.is_empty() {
            ui.label(format!("{} charts in {}:", seen.len(), Self::stem(&shot))).on_hover_text("One of them gives the correction. Without a choice it is the purchased chart, otherwise the calibrated print with the highest number.");
        }
        for s in seen {
            let on = now.is_some_and(|n| n.0 == s);
            let known = self.charts.iter().find(|c| c.serial == s);
            let state = match known {
                _ if on => format!("   ΔE {}   in use", num(now.map_or(0.0, |n| n.1), 1)),
                None => "   not in your library".into(),
                Some(c) if c.gray.is_empty() => "   not calibrated".into(),
                Some(_) => String::new(),
            };
            if ui.add_enabled_ui(known.is_some(), |ui| ui.selectable_label(on, format!("{}{state}", chart_title(s)))).inner.on_hover_text("Click to use this chart").clicked() && !on {
                pick = Some(Some(s));
            }
        }
        if by_hand && ui.link("Choose the chart automatically").clicked() {
            pick = Some(None);
        }
        if let Some(s) = pick {
            self.change(|m| match s {
                Some(s) => { m.insert(key, Some(s.to_string())); }
                None => { m.remove(&key); }
            });
            self.status = s.map_or("Chart chosen automatically".into(), |s| format!("{} now counts in {}", chart_title(s), Self::stem(&shot)));
        }
    }
    fn relink(&mut self) {
        let known: Vec<usize> = (0..self.photos.len()).filter(|&i| self.photos[i].is_some()).collect();
        let ph: Vec<Photo> = known.iter().filter_map(|&i| self.photos[i].as_ref().map(|p| Photo { thumb: None, ..p.clone() })).collect();
        let auto = scene::anchors(&ph, self.set.valid);
        self.charted = ph.iter().filter(|p| p.chart.is_some()).map(|p| p.path.clone()).collect();
        let by_key: HashMap<String, usize> = ph.iter().enumerate().map(|(j, p)| (scene::key(p), j)).collect();
        // a chart found later by hand within a scene applies to the whole scene
        let mut found: HashMap<usize, usize> = HashMap::new();
        for (k, p) in ph.iter().enumerate().filter(|(_, p)| p.chart.is_some()) {
            if let Some(&j) = self.manual.get(&scene::key(p)).and_then(|m| by_key.get(m.as_ref()?)).filter(|&&j| ph[j].chart.is_none()) {
                let f = found.entry(j).or_insert(k);
                if ph[k].time < ph[*f].time {
                    *f = k;
                }
            }
        }
        // earliest members of each scene
        let mut first: HashMap<usize, usize> = HashMap::new();
        for (k, &i) in known.iter().enumerate() {
            let hand = self.manual.get(&scene::key(&ph[k]));
            let mut j = match hand {
                // scene from another folder or a deleted photo: as if there were no entry
                Some(Some(m)) => Some(by_key.get(m).copied().unwrap_or(auto[k])),
                Some(None) => None,
                None => Some(auto[k]),
            };
            j = j.map(|j| found.get(&j).copied().unwrap_or(j));
            // a chart photo is always corrected, by itself if need be
            if ph[k].chart.is_some() && j.is_none_or(|j| ph[j].chart.is_none()) {
                j = Some(k);
            }
            self.link[i] = j.map(|j| ph[j].path.clone());
            // assigned by hand means checked
            self.hints[i] = j.filter(|&j| hand.is_none() && ph[k].chart.is_none() && ph[j].chart.is_some()).and_then(|j| scene::other_light(&ph[k], &ph[j]));
            if let Some(j) = j {
                let f = first.entry(j).or_insert(k);
                if k == j || (*f != j && (ph[k].time, &ph[k].path) < (ph[*f].time, &ph[*f].path)) {
                    *f = k;
                }
            }
        }
        // numbers by time of day: the photo that names the scene counts, otherwise its earliest one
        let mut s: Vec<(usize, usize)> = first.into_iter().collect();
        s.sort_by(|a, b| (ph[a.1].time, &ph[a.1].path).cmp(&(ph[b.1].time, &ph[b.1].path)));
        self.scenes = s.iter().map(|&(j, _)| ph[j].path.clone()).collect();
        self.find_best();
    }
    /// Mark in the manual assignments: this chart photo was chosen by hand for its scene
    fn use_key(p: &Photo) -> String {
        format!("use {}", scene::key(p))
    }
    /// Chart photos of a scene
    fn pool(&self, scene: &PathBuf) -> Vec<&Photo> {
        self.photos.iter().zip(&self.link).filter_map(|(p, l)| p.as_ref().filter(|p| l.as_ref() == Some(scene) && self.charted.contains(&p.path))).collect()
    }
    /// For comparing charts: ΔE, plus a surcharge for reflections, because a clean chart is better than a corrected one
    fn chart_error(&self, p: &Path) -> Option<f64> {
        self.solved.get(p)?.as_ref()?.as_ref().ok().map(|c| c.mean() + 10.0 * c.veil[0].max(c.veil[1]))
    }
    /// Several charts in a scene are not averaged: reflections and shadows distort in one direction only, so the chart
    /// with the smallest error is the most reliable one.
    fn find_best(&mut self) {
        let mut pools: HashMap<&PathBuf, Vec<&Photo>> = HashMap::new();
        for (p, l) in self.photos.iter().zip(&self.link) {
            if let (Some(p), Some(l)) = (p, l) {
                if self.charted.contains(&p.path) {
                    pools.entry(l).or_default().push(p);
                }
            }
        }
        self.best = pools
            .into_iter()
            .filter_map(|(l, v)| {
                let hand = v.iter().find(|p| self.manual.contains_key(&Self::use_key(p)));
                let b = hand.or_else(|| v.iter().filter(|p| self.chart_error(&p.path).is_some()).min_by(|a, b| self.chart_error(&a.path).unwrap_or(0.0).total_cmp(&self.chart_error(&b.path).unwrap_or(0.0))))?;
                Some((l.clone(), b.path.clone()))
            })
            .collect();
    }
    /// The chart photo whose correction a scene gets
    fn chart_of<'a>(&'a self, scene: &'a PathBuf) -> &'a PathBuf {
        self.best.get(scene).unwrap_or(scene)
    }
    /// Use this chart photo for its scene, or let Farbtreu choose again.
    fn use_chart(&mut self, i: usize, on: bool) {
        let Some(l) = self.link[i].clone() else { return };
        let keys: Vec<String> = self.pool(&l).into_iter().map(Self::use_key).collect();
        let old = self.manual.clone();
        for k in keys {
            self.manual.remove(&k);
        }
        if let Some(p) = self.photos[i].as_ref().filter(|_| on) {
            self.manual.insert(Self::use_key(p), None);
        }
        if self.manual != old {
            self.undo.push(old);
            self.find_best();
            self.save_manual();
        }
    }
    fn has_chart(&self, link: Option<&PathBuf>) -> bool {
        link.is_some_and(|l| self.charted.contains(l))
    }
    /// Photos in list order, unread ones at the end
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
            self.status = format!("Assignment not saved: {e}");
        }
    }
    /// Assign the selected photos. `None`: automatic again, `Some(None)`: without a chart.
    fn put(&mut self, to: Option<Option<PathBuf>>) {
        let many = self.sel.len() > 1;
        // in a multiple selection, chart photos stay in their own scene
        // unless the target has no chart yet: then they bring it
        let bare = to.as_ref().and_then(Option::as_ref).is_some_and(|t| !self.has_chart(Some(t)));
        let who: Vec<usize> = self.sel.iter().copied().filter(|&i| self.photos[i].as_ref().is_some_and(|p| !many || bare || p.chart.is_none())).collect();
        let target = to.as_ref().map(|t| t.as_ref().and_then(|t| self.photos.iter().flatten().find(|p| p.path == *t)).map(scene::key));
        if let (Some(None), [i]) = (&to, who.as_slice()) {
            if self.charted.contains(&self.paths[*i]) {
                self.status = "A chart photo is always corrected and therefore keeps its scene".into();
                return;
            }
        }
        let brings = who.iter().copied().find(|&i| bare && self.charted.contains(&self.paths[i]));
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
        let n = if who.len() == 1 { "1 photo".into() } else { format!("{} photos", who.len()) };
        self.status = match &to {
            _ if brings.is_some() => brings.and_then(|i| self.link[i].as_ref()).map_or(String::new(), |l| format!("{} now uses this chart", self.scene_title(Some(l)).0)),
            None => format!("{n} assigned automatically again"),
            Some(None) => format!("{n} without correction"),
            Some(Some(t)) => format!("{n} moved to scene {}", self.scene_no(t).map_or(0, |n| n + 1)),
        };
        self.save_manual();
    }
    /// Divider before this photo: the section to its right becomes a scene of its own.
    fn split(&mut self, i: usize) {
        let o = self.order();
        let at = o.iter().position(|&k| k == i).unwrap_or(0);
        let same = |k: &usize| self.photos[*k].is_some() && self.link[*k] == self.link[i];
        let left: Vec<usize> = o[..at].iter().rev().copied().take_while(same).collect();
        let right: Vec<usize> = o[at..].iter().copied().take_while(same).collect();
        if left.is_empty() || right.is_empty() {
            self.status = "A scene already starts here".into();
            return;
        }
        let chart = |v: &[usize]| v.iter().copied().find(|&k| self.charted.contains(&self.paths[k]));
        // name of the new scene: one of its photos that does not name another scene yet
        let fresh = |v: &[usize]| v.iter().copied().find(|&k| !self.scenes.contains(&self.paths[k])).unwrap_or(v[0]);
        let own = right.iter().any(|&k| self.link[k].as_ref() == Some(&self.paths[k]) && self.charted.contains(&self.paths[k]));
        // if the chart of the scene is on the right, the left part is the new one
        let mut part = if own { left } else { right };
        part.sort_by_key(|k| o.iter().position(|x| x == k));
        let c = chart(&part);
        let name = self.paths[c.unwrap_or_else(|| fresh(&part))].clone();
        self.join(&part, Some(name.clone()));
        let n = self.scene_no(&name).map_or(0, |n| n + 1);
        self.status = if c.is_some() { format!("Scene {n} with its own chart") } else { format!("Scene {n} is new and has no chart yet. On the right, take over the chart of another scene, or press its number.") };
    }
    /// Drop all manual assignments and dividers in the open photos
    fn hand_made(&self) -> Vec<String> {
        self.photos.iter().flatten().flat_map(|p| [scene::key(p), Self::use_key(p)]).filter(|k| self.manual.contains_key(k)).collect()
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
        self.status = "All scenes are automatic again, manual dividers are gone. Ctrl+Z brings them back.".into();
    }
    fn want_auto(&mut self) {
        match self.hand_made().len() {
            0 => self.status = "Everything is already assigned automatically".into(),
            1 => self.all_auto(),
            _ => self.ask_auto = true,
        }
    }
    /// Give a whole section including its chart photos to a scene. What would be there automatically counts as automatic again.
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
        let n = if who.len() == 1 { "1 photo".into() } else { format!("{} photos", who.len()) };
        self.status = format!("{n} now in {}", self.scene_title(to.as_ref()).0);
    }
    fn take_back(&mut self) {
        if let Some(m) = self.undo.pop() {
            let old = std::mem::replace(&mut self.manual, m);
            self.rechart(&old);
            self.relink();
            self.status = "Last change undone".into();
            self.save_manual();
        }
    }
    /// No chart applies to this photo, so its white balance can be set by hand
    fn bare(&self, i: usize) -> bool {
        self.photos[i].is_some() && match self.link[i].as_ref().filter(|l| self.has_chart(Some(l))) {
            None => true,
            Some(l) => matches!(self.solved.get(self.chart_of(l)), Some(Some(Err(_)))),
        }
    }
    /// White balance set by hand, if no chart applies
    fn hand(&self, i: usize) -> Option<(u32, i32)> {
        let k = format!("wb {}", scene::key(self.photos[i].as_ref()?));
        let (a, b) = self.manual.get(&k)?.as_ref()?.split_once(' ')?;
        Some((a.parse().ok()?, b.parse().ok()?)).filter(|_| self.bare(i))
    }
    /// The correction this photo gets: from its chart or by hand
    fn fix(&self, i: usize) -> Option<Correction> {
        self.corr(i).cloned().or_else(|| scene::by_hand(&self.photos[i].as_ref()?.model, self.hand(i)?))
    }
    fn fixed(&self, i: usize) -> bool {
        self.corr(i).is_some() || self.hand(i).is_some()
    }
    /// Keys of the selected photos without a chart, at least the shown one
    fn bare_keys(&self, i: usize) -> Vec<String> {
        let who: Vec<usize> = if self.sel.contains(&i) { self.sel.iter().copied().collect() } else { vec![i] };
        who.into_iter().filter(|&k| self.bare(k)).filter_map(|k| self.photos[k].as_ref().map(scene::key)).collect()
    }
    fn set_wb(&mut self, keys: Vec<String>, wb: Option<(u32, i32)>, from: &str) {
        let n = keys.len();
        self.change(|m| for k in keys {
            match wb { Some(w) => m.insert(format!("wb {k}"), Some(format!("{} {}", w.0, w.1))), None => m.remove(&format!("wb {k}")) };
        });
        let who = if n == 1 { "1 photo".into() } else { format!("{n} photos") };
        self.status = match wb {
            Some(w) => {
                self.wb_last = Some((w, from.into()));
                format!("White balance {} K, tint {:+} for {who}", w.0, w.1)
            }
            None => format!("White balance of the camera for {who}"),
        };
    }
    /// Changes the stored assignments so that it can be undone
    fn change(&mut self, f: impl FnOnce(&mut Manual)) {
        let old = self.manual.clone();
        f(&mut self.manual);
        if self.manual != old {
            self.rechart(&old);
            self.undo.push(old);
            self.save_manual();
        }
    }
    /// Keeper 1, goner -1, mark removed 0. Chart photos can be goners by themselves, marks set by hand win.
    fn flag(&self, i: usize) -> Option<i32> {
        self.own_flag(i).or_else(|| (self.chart_photos() == ChartPhotos::Goner && self.charted.contains(&self.paths[i])).then_some(-1))
    }
    /// The mark set by hand
    fn own_flag(&self, i: usize) -> Option<i32> {
        match self.manual.get(&format!("mark {}", scene::key(self.photos[i].as_ref()?)))?.as_deref()? { "keeper" => Some(1), "goner" => Some(-1), _ => Some(0) }
    }
    /// Marks the selected photos. With a single one, the next photo follows, for quick sorting.
    fn set_flag(&mut self, order: &[usize], f: i32) {
        let who: Vec<usize> = self.sel.iter().copied().filter(|&i| self.photos[i].is_some() && (f != 0 || self.flag(i).is_some())).collect();
        if who.is_empty() {
            return;
        }
        let keys: Vec<String> = who.iter().filter_map(|&i| self.photos[i].as_ref().map(|p| format!("mark {}", scene::key(p)))).collect();
        let word = match f { 1 => "keeper", -1 => "goner", _ => "none" };
        self.change(|m| for k in keys { m.insert(k, Some(word.into())); });
        let count = |f| (0..self.photos.len()).filter(|&i| self.flag(i) == Some(f)).count();
        self.status = format!("{}: {}.   Total: keepers {}, goners {}", if who.len() == 1 { Self::stem(&self.paths[who[0]]) } else { format!("{} photos", who.len()) }, if f == 0 { "mark removed" } else { word }, count(1), count(-1));
        if let ([i], true) = (who.as_slice(), f != 0) {
            if let Some(&n) = order.iter().position(|o| o == i).and_then(|p| order.get(p + 1)) {
                (self.sel, self.cur, self.reveal) = (HashSet::from([n]), Some(n), Some(n));
            }
        }
    }
    /// Goners stay behind when copying or moving. Chart photos marked automatically come along, “leave out” is a choice of its own.
    fn left_out(&self, i: usize) -> bool {
        self.set.skip_goners && self.set.mode != Mode::InPlace && self.own_flag(i) == Some(-1)
    }
    fn corr(&self, i: usize) -> Option<&Correction> {
        self.solved.get(self.chart_of(self.link[i].as_ref()?))?.as_ref()?.as_ref().ok()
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
                        self.status = "Memory card removed".into();
                    }
                    self.sd = None;
                }
                Msg::Card(Some((dir, paths))) => {
                    self.sd = Some(dir.clone());
                    // never replace anything that is currently open from another folder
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
                    let found = p.chart.map(|_| p.path.clone());
                    self.photos[i] = Some(*p);
                    if let Some(p) = found {
                        self.solve(p);
                    }
                    relink = true;
                }
                Msg::Solved(ep, p, r) if ep == self.epoch => {
                    // search started by hand: from now on the photo counts as a chart photo
                    if let Ok(c) = &r {
                        if let Some(f) = self.photos.iter_mut().flatten().find(|f| f.path == p && f.chart != Some(c.serial)) {
                            f.chart = Some(c.serial);
                            relink = true;
                        }
                    }
                    self.sheets.retain(|k, _| k.0 != p);
                    self.solved.insert(p, Some(r));
                    self.find_best();
                    self.preview_key = None;
                }
                Msg::Preview(id, r) if id == self.preview_id => {
                    self.loading = false;
                    match r {
                        Ok((b, a, t)) => {
                            self.tone = t;
                            // without a correction the photo stays as it is, also as “after”
                            self.plain = a.is_none();
                            let a = a.or_else(|| b.clone());
                            self.hist = [b.as_ref().map(histogram), a.as_ref().map(histogram)];
                            self.source = [b, a];
                            self.shown = [None, None];
                            self.preview_err = None;
                        }
                        Err(e) => (self.preview_err, self.source, self.hist) = (Some(e), [None, None], [None, None]),
                    }
                }
                Msg::Spot(from, keys, r) => {
                    self.dropper = None;
                    match r {
                        Ok(w) => self.set_wb(keys, Some(w), &from),
                        Err(e) => (self.status, self.dropper) = (e, Some(false)),
                    }
                }
                Msg::Moved(r) => {
                    self.job.done += 1;
                    match r {
                        Ok((p, c)) => {
                            self.job.corrected += usize::from(c);
                            self.job.paths.push(p);
                        }
                        Err(e) => self.job.errors.push(e),
                    }
                }
                Msg::MoveEnd(deleted) => {
                    self.job.running = false;
                    self.job.deleted = deleted;
                    self.start_sync();
                    let j = &self.job;
                    self.status = format!("{} of {} photos transferred, {} with correction, {} errors. Restart your raw editor before importing.", j.done - j.errors.len(), j.total, j.corrected, j.errors.len());
                    if deleted > 0 {
                        self.status = format!("{deleted} chart photos deleted. {}", self.status);
                    }
                    if self.set.mode == Mode::Move || (self.set.mode == Mode::InPlace && self.paths.iter().any(|p| !p.exists())) {
                        // moved files are no longer at the source
                        let mut left: Vec<PathBuf> = self.paths.iter().filter(|p| p.exists()).cloned().collect();
                        let dir = self.folder.clone().filter(|_| self.set.mode == Mode::InPlace);
                        if self.set.mode == Mode::InPlace {
                            left.extend(self.job.paths.iter().filter(|p| !self.paths.contains(p)).cloned());
                        }
                        let s = std::mem::take(&mut self.status);
                        self.open(left);
                        self.folder = dir;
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
                Msg::Rendered(id, Err(e)) if id == self.render_id => self.render_error = Some(e),
                Msg::Printed(r) => {
                    self.matte = false;
                    self.status = match r {
                        Ok(s) => match self.rendered.as_ref().and_then(|r| r.chart.clone()) {
                            Some(c) => self.printed_chart(c, &format!("{s}. ")),
                            None => s,
                        },
                        Err(e) => format!("Printing failed: {e}"),
                    }
                }
                Msg::Calibrated(r) => {
                    self.shop_busy = false;
                    self.status = match r {
                        Ok(c) => {
                            let n = c.serial;
                            c.keep_old();
                            let s = self.keep_chart(*c, "Calibration saved. ");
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
                Msg::Stored(Err(e)) => self.status = format!("Calibration saved, but the calibration photo could not be stored: {e}"),
                Msg::Found(p) => self.sync_found = Some(p),
                Msg::Synced(Err(e)) => {
                    self.sync_state = "Backup error".into();
                    self.status = e;
                }
                Msg::Synced(Ok((got, put))) => {
                    self.sync_state = if got + put == 0 { "Everything is backed up".into() } else { format!("{put} backed up, {got} fetched") };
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
                    self.shop_tex = im.map(|i| self.tex("workshop", &i));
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
    /// Create a freshly printed chart and go to the next step.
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
            let r = if p.exists() { scene::solve_chart(&p, &charts, want) } else { Err("Photo not available. Insert the memory card or open another photo.".into()) };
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
        self.sync_state = "Backing up …".into();
        self.sync_found = None;
        self.spawn(move |tx| {
            let lost = !d.is_dir();
            let _ = tx.send(Msg::Synced(chart::sync(&d)));
            if lost {
                let _ = tx.send(Msg::Found(chart::find_shared(&d)));
            }
        });
    }
    /// Remembers the folder with the chart files itself, not its parent.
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
        head(ui, "Backup", HELP_SYNC);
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
                ui.colored_label(WARN, "The folder is no longer there");
            } else {
                note(ui, &self.sync_state);
            }
            if let Some(Some(p)) = self.sync_found.clone() {
                note(ui, format!("Found in “{}”", name(p.parent())));
                if ui.button("Use this one").on_hover_text(p.display().to_string()).clicked() {
                    self.use_sync(&p);
                }
            }
            ui.horizontal(|ui| {
                if !lost && ui.button("Move …").on_hover_text("Choose a destination. Farbtreu moves the folder with everything in it.").clicked() {
                    if let Some(p) = pick(Some(&d)) {
                        match chart::move_shared(&d, &p) {
                            Ok(to) => {
                                self.use_sync(&to);
                                self.status = format!("Backup moved to {}", to.display());
                            }
                            Err(e) => self.status = e,
                        }
                    }
                }
                if ui.button(if lost { "Check again" } else { "Back up" }).clicked() {
                    self.start_sync();
                }
            });
            if ui.link("Use another folder …").on_hover_text("Switches the folder, the current one stays as it is").clicked() {
                if let Some(p) = pick(Some(&d)) {
                    self.use_sync(&p);
                }
            }
        } else {
            note(ui, "No folder selected");
            if ui.button("Choose folder …").clicked() {
                if let Some(p) = pick(None) {
                    self.use_sync(&p);
                }
            }
        }
        ui.horizontal(|ui| {
            if !chart::is_factory(self.shop_chart) && ui.link("Export …").on_hover_text("Save the selected chart as a single file").clicked() {
                let p = Chart::path(self.shop_chart);
                if let Some(to) = rfd::FileDialog::new().set_file_name(format!("{}.json", label(self.shop_chart))).save_file() {
                    self.status = std::fs::copy(&p, &to).map_or_else(|e| e.to_string(), |_| format!("{} exported", label(self.shop_chart)));
                }
            }
            if ui.link("Import …").clicked() {
                if let Some(p) = rfd::FileDialog::new().add_filter("Chart file", &["json"]).pick_file() {
                    self.status = match chart::import(&p) {
                        Ok(c) => {
                            self.shop_chart = c.serial;
                            self.keep_chart(c, "Imported. ")
                        }
                        Err(e) => e,
                    };
                }
            }
        });
    }
    fn delete_chart(&mut self, serial: u32) {
        if let Err(e) = chart::delete(serial) {
            self.status = e;
            return;
        }
        self.charts.retain(|c| c.serial != serial);
        self.set.shots.remove(&serial);
        self.save_settings();
        self.sheets.retain(|k, _| k.1 != serial);
        let own = |c: &&Chart| !chart::is_factory(c.serial);
        if self.base == Some(serial) {
            self.base = self.charts.iter().rev().filter(own).find(|c| !c.gray.is_empty()).map(|c| c.serial);
        }
        if self.shop_chart == serial {
            let next = self.charts.iter().rev().find(own).map(|c| (c.serial, !c.gray.is_empty()));
            self.shop_chart = next.map_or(serial, |n| n.0);
            self.step = match next { None => Step::Print, Some((_, true)) => Step::Check, Some(_) => Step::Shoot };
        }
        (self.shop_photo, self.shop_tex, self.shop_corr) = (None, None, None);
        (self.serial, self.rendered, self.render_asked, self.confirm) = (self.next_serial(), None, false, false);
        let again: Vec<PathBuf> = self.solved.keys().cloned().collect();
        again.into_iter().for_each(|p| self.solve(p));
        self.status = format!("{} deleted, its number stays reserved", label(serial));
        self.start_sync();
    }
    fn keep_chart(&mut self, c: Chart, pre: &str) -> String {
        let s = match c.save() {
            Ok(()) => format!("{pre}{} saved", label(c.serial)),
            Err(e) => return format!("{pre}Saving failed: {e}"),
        };
        self.charts.retain(|x| x.serial != c.serial);
        self.charts.push(c);
        self.charts.sort_by_key(|c| chart::rank(c.serial));
        self.render_asked = false;
        self.start_sync();
        s
    }

    fn start_transfer(&mut self) {
        let idx: Vec<usize> = (0..self.paths.len()).filter(|&i| (!self.only_sel || self.sel.contains(&i)) && !self.left_out(i)).collect();
        // one camera profile per chart photo in use
        let mut names: HashMap<PathBuf, (String, (u32, i32), core::V3, core::M3)> = HashMap::new();
        let s = self.set.steps;
        let on = |b: bool| if b { "on" } else { "off" };
        let mut log = vec![
            format!("{} photos, {}", idx.len(), match self.set.mode { Mode::Copy => "copy", Mode::Move => "move", Mode::InPlace => "leave in place" }),
            format!("  Steps: white balance on, color matrix {}, linear tone curve {}, lens correction {}, color fringes {}, finishing {}", on(s.matrix), on(s.linear), on(s.lens), on(s.ca), if s.finish { format!("white and black point {}, contrast {}, sharpness {}", on(s.auto), s.contrast, s.sharp) } else { "off".into() }),
        ];
        for &i in &idx {
            let (Some(shot), Some(c)) = (self.link[i].as_ref().map(|l| self.chart_of(l).clone()), self.corr(i)) else { continue };
            if names.contains_key(&shot) {
                continue;
            }
            let Some(p) = self.photos.iter().flatten().find(|p| p.path == shot) else { continue };
            let n = scene::profile_name(p, c.serial, self.set.steps);
            match scene::install_profile(c, &n, self.set.steps) {
                Ok(p) => log.push(format!("  {}: {} K / {:+}, {}", label(c.serial), wb(c).0, wb(c).1, p.map_or("Standard profile of the camera".into(), |p| format!("Camera profile written: {}", p.display())))),
                Err(e) => {
                    self.status = format!("Camera profile not saved: {e}");
                    return;
                }
            }
            names.insert(shot, (n, wb(c), c.neutral, c.matrix));
        }
        let stay = self.stay();
        let drop = self.to_delete();
        let items: Vec<Item> = idx
            .iter()
            .filter(|&&i| !(stay && self.charted.contains(&self.paths[i]) || drop.contains(&self.paths[i])))
            .map(|&i| Item { path: self.paths[i].clone(), time: self.photos[i].as_ref().and_then(|p| p.time), profile: self.link[i].as_ref().and_then(|s| names.get(self.chart_of(s))).cloned().or_else(|| {
                // by hand: the standard profile and only the white balance
                let c = scene::by_hand(&self.photos[i].as_ref()?.model, self.hand(i)?)?;
                Some(("Adobe Standard".into(), wb(&c), c.neutral, c.matrix))
            }), flag: self.flag(i), steps: s, aside: self.chart_photos() == ChartPhotos::Folder && self.charted.contains(&self.paths[i]) })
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
                            Ok(p) => format!("  {} -> {}{}", it.path.display(), if *p == it.path { "RAW not touched".into() } else { p.display().to_string() }, if it.profile.is_some() || it.flag.is_some() { format!(" | XMP written: {}{}", p.with_extension("xmp").display(), if it.profile.is_some() { "" } else { ", mark only" }) } else { " | no correction".into() }),
                            Err(e) => format!("  ERROR {e}"),
                        };
                        let _ = tx.send(Msg::Moved(r.map(|p| (p, it.profile.is_some()))));
                        ctx.request_repaint();
                        line
                    }).collect();
                    log.extend(lines);
                });
            }
            // only once every photo has its correction
            let mut deleted = 0;
            if log.iter().any(|l| l.starts_with("  ERROR")) {
                if !drop.is_empty() {
                    log.push("  Chart photos kept because of errors".into());
                }
            } else {
                for p in drop {
                    match std::fs::remove_file(&p) {
                        Ok(()) => {
                            deleted += 1;
                            log.push(format!("  Chart photo deleted: {}", p.display()));
                            for x in ["xmp", "XMP", "xmp.bak"] {
                                let _ = std::fs::remove_file(p.with_extension(x));
                            }
                        }
                        Err(e) => log.push(format!("  Chart photo not deleted: {}: {e}", p.display())),
                    }
                }
            }
            if let Err(e) = write_log(&log) {
                let _ = tx.send(Msg::Moved(Err(format!("Log not written: {e}"))));
            }
            let _ = tx.send(Msg::MoveEnd(deleted));
        });
    }

    /// Chart photos are left out of the transfer
    fn stay(&self) -> bool {
        self.chart_photos() == ChartPhotos::Leave
    }
    /// The setting, if it exists for this kind of transfer
    fn chart_photos(&self) -> ChartPhotos {
        let c = self.set.chart_photos;
        if ChartPhotos::choices(self.set.mode).contains(&c) { c } else { ChartPhotos::With }
    }
    /// Chart photos that are deleted after the transfer: evaluated, not used for a calibration, and only if all photos
    /// of their scene are corrected in the same run.
    fn to_delete(&self) -> Vec<PathBuf> {
        if self.chart_photos() != ChartPhotos::Delete {
            return vec![];
        }
        let inside = |i: usize| (!self.only_sel || self.sel.contains(&i)) && !self.left_out(i);
        let open: HashSet<&PathBuf> = (0..self.paths.len()).filter(|&i| !inside(i)).filter_map(|i| self.link[i].as_ref()).collect();
        (0..self.paths.len())
            .filter(|&i| inside(i) && self.charted.contains(&self.paths[i]) && self.corr(i).is_some())
            .filter(|&i| self.link[i].as_ref().is_some_and(|l| !open.contains(l)) && !self.set.shots.values().any(|s| *s == self.paths[i]))
            .map(|i| self.paths[i].clone())
            .collect()
    }

    // ---------- user interface ----------
    /// Row below the header: the two steps and the source of the photos
    fn flow_bar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            for (v, n, t) in [(false, "1  Assign", "Which photo belongs to which chart?"), (true, "2  Correction", "Check the result, set the steps, transfer")] {
                if ui.selectable_label(self.correct == v, RichText::new(n).size(15.0).strong()).on_hover_text(t).clicked() {
                    self.correct = v;
                    self.reveal = self.cur;
                }
            }
            ui.separator();
            if ui.button("Open folder …").clicked() {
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
            if ui.button("Choose photos …").clicked() {
                if let Some(p) = rfd::FileDialog::new().add_filter("RAW", &scene::RAW_EXT).pick_files() {
                    self.open(p);
                }
            }
            if ui.add_enabled(self.sd.is_some(), egui::Button::new("Memory card")).on_hover_text("Read all RAW photos on the inserted card again, including subfolders").on_disabled_hover_text("No memory card inserted").clicked() {
                if let Some(p) = self.sd.clone() {
                    self.open_folder(p);
                }
            }
            if ui.checkbox(&mut self.set.auto_card, "open automatically").on_hover_text("Open the memory card at start-up and when it is inserted, as long as no other folder is open").changed() {
                self.save_settings();
            }
            if let Some(d) = &self.folder {
                let t = format!("{}  ·  {} photos including subfolders", d.display(), self.paths.len());
                ui.add(egui::Label::new(RichText::new(&t).size(12.0).color(DIM)).truncate()).on_hover_text(&t);
            }
        });
    }
    /// Heading of a scene
    fn scene_title(&self, link: Option<&PathBuf>) -> (String, Color32) {
        match link.and_then(|s| Some((s, self.scene_no(s)?))) {
            Some((s, n)) => (format!("Scene {}  ·  {}", n + 1, if self.has_chart(Some(s)) { Self::stem(self.chart_of(s)) } else { "no chart".into() }), scene_color(n)),
            None => ("Without correction".into(), Color32::from_gray(150)),
        }
    }
    fn scene_state(&self, link: Option<&PathBuf>) -> String {
        match link.filter(|l| self.has_chart(Some(*l))).map(|s| self.solved.get(self.chart_of(s))) {
            None => {
                let who: Vec<usize> = (0..self.photos.len()).filter(|&i| self.photos[i].is_some() && self.link[i].as_ref() == link).collect();
                match who.iter().filter(|&&i| self.hand(i).is_some()).count() { 0 => "stays uncorrected".into(), n if n == who.len() => "white balance by hand".into(), n => format!("{n} by hand, the others stay uncorrected") }
            }
            Some(Some(Some(Ok(c)))) => format!("{}  ·  ΔE {}{}", label(c.serial), num(c.mean(), 1), if c.mean() < POOR { "" } else { ", check chart" }),
            Some(Some(Some(Err(e)))) => e.clone(),
            _ => "Evaluating chart …".into(),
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

    /// Photos by time, filtered by mark
    fn listed(&self) -> Vec<usize> {
        let mut o = self.order();
        o.retain(|&i| match self.show { Show::All => true, Show::Keepers => self.flag(i) == Some(1), Show::Open => !matches!(self.flag(i), Some(1 | -1)), Show::Goners => self.flag(i) == Some(-1) });
        o
    }
    /// List in the "Correction" step: selection only
    fn photo_list(&mut self, ui: &mut Ui) {
        let count = |f| (0..self.photos.len()).filter(|&i| self.flag(i) == Some(f)).count();
        let (k, g) = (count(1), count(-1));
        ui.horizontal_wrapped(|ui| {
            for (v, t) in [(Show::All, "All".to_string()), (Show::Keepers, format!("Keepers {k}")), (Show::Open, "Unmarked".into()), (Show::Goners, format!("Goners {g}"))] {
                ui.selectable_value(&mut self.show, v, RichText::new(t).size(12.0));
            }
        });
        let order = self.listed();
        if order.is_empty() && !self.paths.is_empty() {
            note(ui, "No photo with this mark. Keys: P keeper, X goner, U remove the mark.");
        }
        self.list_keys(ui, &order, false);
        // heading at every change of chart: (photo or none, first photo of the block, number in the block)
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
                    p.text(at(12.0, 38.0), egui::Align2::LEFT_TOP, format!("{count} {}  ·  {}", if count == 1 { "photo" } else { "photos" }, self.scene_state(self.link[i].as_ref())), font(12.0), Color32::GRAY);
                    if resp.on_hover_text("Click selects all photos of this section").clicked() {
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
                    p.image(t.id(), fitted(t.size_vec2(), egui::Rect::from_center_size(at(50.0, 29.0), egui::vec2(72.0, 50.0))), UV, if self.flag(i) == Some(-1) { Color32::from_gray(80) } else { Color32::WHITE });
                }
                badge(&p, egui::Rect::from_center_size(at(50.0, 29.0), egui::vec2(72.0, 50.0)), self.flag(i));
                p.text(at(94.0, 10.0), egui::Align2::LEFT_TOP, self.paths[i].file_name().unwrap_or_default().to_string_lossy(), font(14.0), Color32::from_gray(230));
                let (s, c) = match &self.photos[i] {
                    None => ("reading …".into(), Color32::GRAY),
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

    // ---------- step 1: assign ----------
    fn assign_view(&mut self, ctx: &egui::Context) {
        let ih = (self.set.thumb * 2.0 / 3.0).round();
        egui::TopBottomPanel::bottom("timeline").exact_height(ih + 160.0).show(ctx, |ui| {
            ui.add_space(6.0);
            self.scene_bar(ui);
            self.timeline(ui, ih);
        });
        egui::SidePanel::right("light").exact_width(300.0).show(ctx, |ui| self.light_card(ui));
        egui::CentralPanel::default().show(ctx, |ui| {
            if self.cur.is_none() && self.busy() == 0 {
                if let Some(&i) = self.order().first() {
                    (self.cur, self.sel) = (Some(i), HashSet::from([i]));
                }
            }
            let Some(i) = self.cur.filter(|&i| i < self.paths.len()) else {
                ui.centered_and_justified(|ui| ui.label(RichText::new(if self.paths.is_empty() { "Drop RAW photos or a folder here\n\nTake a photo of the chart shortly before or after your subject.\nFarbtreu assigns the correction automatically." } else { "Reading photos …" }).size(16.0).color(DIM)));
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
                self.mark_buttons(ui, i);
            });
            // show the small image until the large preview is ready
            let area = ui.available_rect_before_wrap();
            let size = self.source[0].as_ref().filter(|_| !self.loading).map(|m| egui::vec2(m.w as f32, m.h as f32)).or(self.thumbs.get(&i).map(|t| t.size_vec2()));
            let Some(size) = size else { return };
            let r = fitted(size, area);
            if !self.loading {
                self.refresh(0, (r.size() * ui.ctx().pixels_per_point()).round());
            }
            if let Some(id) = self.shown[0].as_ref().filter(|_| !self.loading).map(|x| x.1.id()).or(self.thumbs.get(&i).map(|t| t.id())) {
                ui.painter().image(id, r, UV, Color32::WHITE);
                if let Some(Some(Ok(c))) = self.solved.get(&self.paths[i]) {
                    mark_charts(ui, r, c, &[(c.serial, "in use")]);
                }
            }
        });
    }
    fn auto_dialog(&mut self, ctx: &egui::Context) {
        if !self.ask_auto {
            return;
        }
        let n = self.hand_made().len();
        let r = egui::Modal::new(egui::Id::new("auto")).show(ctx, |ui| {
            ui.set_width(360.0);
            ui.heading("Make everything automatic again?");
            ui.add_space(4.0);
            ui.label(format!("{n} photos were assigned by hand. Your dividers and assignments in these photos will be dropped. Ctrl+Z brings them back."));
            ui.add_space(8.0);
            ui.horizontal(|ui| (ui.button("Drop them").clicked(), ui.button("Cancel").clicked())).inner
        });
        if r.inner.0 || ctx.input(|k| k.key_pressed(egui::Key::Enter)) {
            self.all_auto();
            self.ask_auto = false;
        } else if r.inner.1 || r.should_close() {
            self.ask_auto = false;
        }
    }
    /// Selected photo next to its chart photo: is it the same light?
    fn light_card(&mut self, ui: &mut Ui) {
        ui.add_space(8.0);
        egui::TopBottomPanel::bottom("next").frame(egui::Frame::NONE).show_separator_line(false).show_inside(ui, |ui| {
            let without = (0..self.paths.len()).filter(|&i| self.photos[i].is_some() && !self.has_chart(self.link[i].as_ref()) && self.hand(i).is_none()).count();
            if without > 0 {
                note(ui, format!("{without} photos have neither a chart nor a white balance by hand"));
            }
            if primary(ui, !self.paths.is_empty() && self.busy() == 0, "Continue to correction") {
                (self.correct, self.reveal) = (true, self.cur);
            }
            ui.add_space(8.0);
        });
        let Some(i) = self.cur.filter(|&i| i < self.paths.len()) else { return };
        let Some(p) = self.photos[i].clone() else { return };
        let link = self.link[i].clone();
        let mut take: Option<PathBuf> = None;
        let mut choose: Option<(usize, bool)> = None;
        egui::ScrollArea::vertical().id_salt("light").show(ui, |ui| card(ui, |ui| {
            let (t, col) = self.scene_title(link.as_ref());
            head(ui, "Same light?", HELP_LIGHT);
            ui.label(RichText::new(t).strong().color(col));
            let j = link.as_ref().and_then(|l| self.paths.iter().position(|x| x == self.chart_of(l)));
            if j.is_some() && !self.has_chart(link.as_ref()) {
                note(ui, "This scene has no chart. You can set its white balance by hand in step 2.");
                // chart taken before or only afterwards: take it over with one click
                let at = link.as_ref().and_then(|l| self.scene_no(l)).unwrap_or(0);
                let near = [self.scenes[..at].iter().rposition(|s| self.charted.contains(s)), self.scenes[at..].iter().position(|s| self.charted.contains(s)).map(|k| k + at)];
                if near.iter().any(Option::is_some) {
                    ui.add_space(4.0);
                    ui.label("Use a chart for the whole scene:");
                }
                for (k, t) in near.into_iter().zip(["before", "after"]) {
                    let Some(k) = k else { continue };
                    let s = self.scenes[k].clone();
                    let t0 = self.photos.iter().flatten().find(|p| p.path == s).and_then(|p| p.time);
                    // from another day: add the date, it is rarely the same light
                    let day = |t: Option<i64>| t.map(|t| t.div_euclid(86400));
                    let time = match day(t0).filter(|d| Some(*d) != day(p.time)) {
                        Some(d) => format!("{} {}", chart::day(d), &clock(t0)[..5]),
                        None => clock(t0),
                    };
                    let b = egui::Button::new(RichText::new(format!("Scene {}, chart {t} ({time})", k + 1)).color(scene_color(k))).min_size(egui::vec2(ui.available_width(), 0.0));
                    if ui.add(b).on_hover_text("Only makes sense if the light was the same").clicked() {
                        take = Some(s);
                    }
                }
                ui.add_space(4.0);
            } else if j == Some(i) {
                note(ui, "This is the chart photo of this scene, or drag it onto another scene to use it there too");
            } else if j.is_none() {
                note(ui, "This photo has no chart. You can set its white balance by hand in step 2.");
            } else if let Some(j) = j {
                if let Some(t) = self.thumbs.get(&j) {
                    let w = ui.available_width();
                    let (r, _) = ui.allocate_exact_size(egui::vec2(w, w * 2.0 / 3.0), egui::Sense::hover());
                    ui.painter().image(t.id(), fitted(t.size_vec2(), r), UV, Color32::WHITE);
                }
            }
            let c = j.filter(|&j| j != i && self.photos[j].as_ref().is_some_and(|p| p.chart.is_some())).and_then(|j| self.photos[j].clone());
            egui::Grid::new("light").num_columns(3).spacing([14.0, 5.0]).show(ui, |ui| {
                ui.weak("");
                ui.weak("photo");
                ui.weak(if c.is_some() { "Chart photo" } else { "" });
                ui.end_row();
                let mut row = |n: &str, f: &dyn Fn(&Photo) -> String| {
                    ui.weak(n);
                    ui.label(f(&p));
                    ui.label(c.as_ref().map(f).unwrap_or_default());
                    ui.end_row();
                };
                row("Time", &|p| clock(p.time));
                row("Camera WB", &|p| p.kelvin.map_or("–".into(), |k| format!("{} K", k.0)));
                row("Tint", &|p| p.kelvin.map_or("–".into(), |k| format!("{:+}", k.1)));
                row("Light value", &|p| p.ev.map_or("–".into(), |e| num(e, 1)));
            });
            if let Some(h) = self.hints[i] {
                ui.colored_label(WARN, format!("Different light? {h}"));
            }
            if let Some(t) = self.corr(i).filter(|c| c.mean() < POOR).and_then(chart_notes) {
                note(ui, t).on_hover_text(HELP_NOTES);
            }
            if self.corr(i).is_some_and(|c| c.mean() >= POOR) {
                ui.colored_label(WARN, "High ΔE at the chart").on_hover_text("Probably reflections, shadows or mixed light on the chart. If a neighboring scene had the same light, its chart may be the better choice: press its number.");
            }
            self.chart_choice(ui, i);
            // several chart photos: the best one counts, another can be chosen
            let pool: Vec<(usize, String, Option<f64>, bool)> = link.as_ref().map_or(vec![], |l| self.pool(l)).into_iter().filter_map(|q| Some((self.paths.iter().position(|x| *x == q.path)?, Self::stem(&q.path), self.chart_error(&q.path), self.manual.contains_key(&Self::use_key(q))))).collect();
            if pool.len() > 1 {
                ui.add_space(4.0);
                ui.label(format!("{} chart photos in this scene:", pool.len())).on_hover_text("Farbtreu uses the one with the smallest ΔE. They are not averaged, because a reflection on one chart would spoil the result.");
                for (k, name, e, _) in &pool {
                    let t = format!("{name}   {}{}", e.map_or("not evaluated".into(), |e| format!("ΔE {}", num(e, 1))), if j == Some(*k) { "   in use" } else { "" });
                    if ui.selectable_label(j == Some(*k), t).on_hover_text("Click to use this chart for the scene").clicked() {
                        choose = Some((*k, true));
                    }
                }
                if let Some(q) = pool.iter().find(|q| q.3) {
                    if ui.link("Use the best one automatically").clicked() {
                        choose = Some((q.0, false));
                    }
                }
            }
            if p.chart.is_none() {
                match self.solved.get(&self.paths[i]) {
                    None => {
                        if ui.link("Look for a chart in this photo").on_hover_text("In case a small or dark chart was missed").clicked() {
                            self.solve(self.paths[i].clone());
                        }
                    }
                    Some(Some(Err(e))) => { ui.colored_label(WARN, e); }
                    Some(_) => { note(ui, "Searching …"); }
                }
            }
        }));
        if let Some((k, on)) = choose {
            self.use_chart(k, on);
        }
        if let Some(t) = take {
            let all: Vec<usize> = self.order().into_iter().filter(|&k| self.link[k] == link).collect();
            self.join(&all, Some(t));
            self.cur = Some(i);
        }
    }
    /// Photos side by side by time of day. Colored bands are the scenes, their borders can be dragged.
    fn timeline(&mut self, ui: &mut Ui, ih: f32) {
        const BAND: f32 = 24.0;
        let w = self.set.thumb;
        let order = self.order();
        self.list_keys(ui, &order, true);
        // position of every photo, sections (from, to) and pauses
        let (mut xs, mut segs, mut gaps, mut x) = (vec![], Vec::<(usize, usize)>::new(), vec![], 4.0f32);
        for (n, &i) in order.iter().enumerate() {
            let t = |i: usize| self.photos[i].as_ref().and_then(|p| p.time);
            let before = n.checked_sub(1).map(|k| order[k]);
            let new = before.is_none_or(|b| self.link[b] != self.link[i] || self.photos[b].is_some() != self.photos[i].is_some());
            if let (Some(a), Some(b)) = (before.and_then(t), t(i)) {
                if b - a > 300 {
                    let day = a.div_euclid(86400) != b.div_euclid(86400);
                    gaps.push((n, new, x + 32.0, pause(b - a), day.then(|| chart::day(b.div_euclid(86400)))));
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
        // the mouse wheel scrolls horizontally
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
        egui::ScrollArea::horizontal().id_salt("time").auto_shrink(false).scroll_source(egui::scroll_area::ScrollSource { drag: false, ..Default::default() }).show_viewport(ui, |ui, vp| {
            let o = ui.max_rect().min;
            ui.set_width(total.max(vp.width()));
            ui.set_height(BAND + ih + 58.0);
            let cell = |n: usize| egui::Rect::from_min_size(o + egui::vec2(xs[n], BAND + 4.0), egui::vec2(w, ih));
            if let Some(n) = reveal {
                ui.scroll_to_rect_animation(cell(n).expand2(egui::vec2(w * 0.6, 0.0)), None, egui::style::ScrollAnimation::none());
            }
            let mouse = ui.input(|k| k.pointer.hover_pos());
            // keep scrolling when dragging at the edge
            let mut busy_edge = false;
            let seen = |a: f32, b: f32| b >= vp.left() - w && a <= vp.right() + w;
            let p = ui.painter().clone();
            for (n, new, x, t, day) in gaps.iter().filter(|g| seen(g.2, g.2)) {
                let c = o + egui::vec2(*x, BAND + 4.0 + ih / 2.0);
                // the pause itself is also a place for a divider
                if !new && !dragging && self.photos[order[*n]].is_some() {
                    let r = ui.interact(egui::Rect::from_center_size(c, egui::vec2(60.0, ih)), ui.id().with(("pause", order[*n])), egui::Sense::click());
                    if r.hovered() {
                        hint_at = Some(*n);
                    }
                    if r.on_hover_text("Click to place a divider here").clicked() {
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
                // the text stays visible even when the start of the band is scrolled out
                let left = r.left().max(ui.clip_rect().left()) + 8.0;
                let n = b - a;
                p.with_clip_rect(r.intersect(ui.clip_rect())).text(egui::pos2(left, r.center().y), egui::Align2::LEFT_CENTER, format!("{title}   {n} {}   {}", if n == 1 { "photo" } else { "photos" }, self.scene_state(self.link[i].as_ref())), font(13.0), Color32::from_gray(16));
                if over {
                    goal = Some(title.clone());
                }
                if resp.dnd_release_payload::<Dragged>().is_some() {
                    drop = Some(self.link[i].clone());
                }
                // gap closest to the mouse
                let all = mods.shift || mods.command;
                let gap = mouse.filter(|_| resp.hovered() && !all && !dragging).and_then(|m| {
                    let d = |n: usize| (o.x + f32::midpoint(xs[n - 1] + w, xs[n]) - m.x).abs();
                    (a + 1..b).min_by(|&u, &v| d(u).total_cmp(&d(v)))
                });
                hint_at = hint_at.or(gap);
                let click = resp.clicked();
                resp.on_hover_text("Click inserts a divider at the white line. Shift+click selects the whole section.");
                if click && (all || b - a == 1) {
                    block = Some((a, b));
                } else if let Some(n) = gap.filter(|_| click) {
                    insert = Some(n);
                }
            }
            for (n, &i) in order.iter().enumerate().filter(|(n, _)| seen(xs[*n], xs[*n] + w)) {
                let r = cell(n);
                let full = egui::Rect::from_min_max(r.min, r.max + egui::vec2(0.0, 52.0));
                let resp = ui.interact(full, ui.id().with(("image", i)), if self.photos[i].is_some() { egui::Sense::click_and_drag() } else { egui::Sense::click() });
                let sel = self.sel.contains(&i);
                p.rect_filled(full.expand(2.0), 5.0, if sel && !pulling { Color32::from_rgb(52, 76, 112) } else if resp.hovered() { Color32::from_gray(52) } else { Color32::from_gray(24) });
                if let Some(t) = self.thumbs.get(&i) {
                    p.image(t.id(), fitted(t.size_vec2(), r), UV, if dragging && sel { Color32::from_gray(110) } else if self.flag(i) == Some(-1) { Color32::from_gray(80) } else { Color32::WHITE });
                }
                badge(&p, r, self.flag(i));
                if self.cur == Some(i) {
                    p.rect_stroke(full.expand(2.0), 5.0, egui::Stroke::new(2.0_f32, ACCENT), egui::StrokeKind::Inside);
                }
                if resp.dnd_hover_payload::<Dragged>().is_some() {
                    goal = Some(self.scene_title(self.link[i].as_ref()).0);
                }
                let line = |k: f32| egui::pos2(r.left() + 6.0, r.bottom() + 3.0 + 16.0 * k);
                let Some(q) = &self.photos[i] else {
                    p.text(line(0.0), egui::Align2::LEFT_TOP, "reading …", font(12.0), DIM);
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
                    (Some(_), _) => ("Error", WARN),
                    (_, Some(_)) => ("Different light?", WARN),
                    _ if self.hand(i).is_some() => ("WB by hand", DIM),
                    _ if self.manual.contains_key(&scene::key(q)) => ("by hand", DIM),
                    _ => ("", DIM),
                };
                p.text(line(2.0), egui::Align2::LEFT_TOP, t, font(12.0), c);
                if resp.dnd_release_payload::<Dragged>().is_some() {
                    drop = Some(self.link[i].clone());
                }
                let can = !pulling && !segs.iter().any(|s| s.0 == n);
                if can && resp.contains_pointer() && !dragging {
                    let b = egui::Rect::from_min_size(egui::pos2(r.right() - 62.0, r.top() + 4.0), egui::vec2(58.0, 22.0));
                    let k = ui.interact(b, ui.id().with(("from here", i)), egui::Sense::click());
                    p.rect_filled(b, 6.0, if k.hovered() { ACCENT } else { Color32::from_gray(74) });
                    p.text(b.center(), egui::Align2::CENTER_CENTER, "from here", font(12.0), if k.hovered() { Color32::from_gray(16) } else { Color32::from_gray(230) });
                    if k.on_hover_text("Different light from here on: takes this and the following photos out of the scene (key D)").clicked() {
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
            // the new divider would go here
            if let Some(n) = hint_at {
                let c = o + egui::vec2(f32::midpoint(xs[n - 1] + w, xs[n]), BAND / 2.0);
                p.vline(c.x, o.y..=(o.y + BAND + ih + 8.0), egui::Stroke::new(2.0_f32, Color32::WHITE));
                p.circle_filled(c, 9.0, Color32::WHITE);
                p.text(c, egui::Align2::CENTER_CENTER, "+", font(17.0), Color32::from_gray(16));
            }
            // handles at the scene borders
            for k in 1..segs.len() {
                let (l, s) = (segs[k - 1], segs[k]);
                let (li, ri) = (order[l.0], order[s.0]);
                let mid = f32::midpoint(xs[s.0 - 1] + w, xs[s.0]);
                if self.photos[li].is_none() || self.photos[ri].is_none() || self.link[li] == self.link[ri] {
                    continue;
                }
                let g = egui::Rect::from_center_size(o + egui::vec2(mid, BAND / 2.0), egui::vec2(16.0, BAND));
                let resp = ui.interact(g, ui.id().with(("border", ri)), egui::Sense::drag()).on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
                let hot = resp.hovered() || resp.dragged();
                let knob = |x: f32, c: Color32| { p.rect_filled(egui::Rect::from_center_size(egui::pos2(x, g.center().y), egui::vec2(8.0, BAND + 2.0)), 4.0, c); };
                if !resp.dragged() {
                    knob(g.center().x, if hot { Color32::WHITE } else { Color32::from_gray(150) });
                }
                // only the bar shows what changes scene
                let strip = |a: usize, b: usize, link: Option<&PathBuf>| {
                    if a < b {
                        p.rect_filled(egui::Rect::from_min_max(o + egui::vec2(xs[a], 0.0), o + egui::vec2(xs[b - 1] + w, BAND)), 5.0, self.scene_title(link).1);
                    }
                };
                let Some(m) = mouse.filter(|_| resp.dragged() || resp.drag_stopped()) else {
                    resp.on_hover_text("Drag sideways to move the border, drag up to remove it");
                    continue;
                };
                pull = resp.dragged();
                // Pulling up releases the divider. It follows the mouse and disappears on release once past the threshold.
                const PULL: f32 = 45.0;
                let up = o.y - m.y;
                if up > 8.0 {
                    let off = up > PULL;
                    let top = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("divider")));
                    let c = if off { WARN } else { Color32::WHITE };
                    top.rect_filled(egui::Rect::from_center_size(egui::pos2(g.center().x, m.y), egui::vec2(8.0, BAND + 2.0)), 4.0, c);
                    if off {
                        let b = egui::Rect::from_min_size(egui::pos2(g.center().x + 14.0, m.y - 12.0), egui::vec2(134.0, 24.0));
                        top.rect_filled(b, 6.0, WARN);
                        top.text(b.center(), egui::Align2::CENTER_CENTER, "Remove divider", font(13.0), Color32::from_gray(16));
                        // the left scene wins unless it has no chart
                        let (part, link) = if self.has_chart(self.link[li].as_ref()) || !self.has_chart(self.link[ri].as_ref()) { (s, &self.link[li]) } else { (l, &self.link[ri]) };
                        strip(part.0, part.1, link.as_ref());
                        if resp.drag_stopped() {
                            remove = Some((part, link.clone()));
                        }
                    }
                    continue;
                }
                busy_edge = resp.dragged();
                // new border: before the first photo whose center is to the right of the mouse
                let n = (0..xs.len()).find(|&n| o.x + xs[n] + w / 2.0 > m.x).unwrap_or(xs.len());
                // a chart photo keeps its scene, the divider stops before it
                let own = |k: usize| self.link[order[k]].as_ref() == Some(&self.paths[order[k]]) && self.charted.contains(&self.paths[order[k]]);
                let lo = (l.0..s.0).rev().find(|&k| own(k)).map_or(l.0, |k| k + 1);
                let hi = (s.0..s.1).find(|&k| own(k)).unwrap_or(s.1);
                if (n < lo && lo > l.0) || (n > hi && hi < s.1) {
                    stop = true;
                }
                let n = n.clamp(lo, hi);
                // after releasing, the first photo to the right of the divider is shown large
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
        // number and target at the mouse pointer while dragging
        if let (true, Some(q)) = (dragging, ui.input(|x| x.pointer.hover_pos())) {
            let n = self.sel.len();
            let p = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("drag")));
            let t = format!("{n} {}{}", if n == 1 { "photo" } else { "photos" }, goal.map_or(String::new(), |g| format!("  ›  {g}")));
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
            self.status = "A chart photo keeps its scene. Drag the divider up to merge both scenes.".into();
        }
        if let Some(i) = look.filter(|&i| self.photos[i].is_some()) {
            self.cur = Some(i);
            if !self.has_chart(self.link[i].as_ref()) {
                // no chart on the right yet: select the whole section so that one digit is enough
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
    /// Bar above the timeline: assign selected photos to a scene.
    fn scene_bar(&mut self, ui: &mut Ui) {
        let mut to: Option<Option<Option<PathBuf>>> = None;
        let n = self.sel.len();
        let here: HashSet<Option<PathBuf>> = self.sel.iter().map(|&i| self.link[i].clone()).collect();
        let on = |l: Option<&PathBuf>| here.len() == 1 && here.contains(&l.cloned());
        let odd: Vec<usize> = self.order().into_iter().filter(|&i| self.hints[i].is_some()).collect();
        let (mut back, mut cut, mut show_odd, mut auto) = (false, false, false, false);
        let mut at = None;
        ui.horizontal(|ui| {
            note(ui, match n { 0 => "Select photos, then assign:".into(), 1 => "Assign 1 photo:".into(), _ => format!("Assign {n} photos:") });
            info(ui, "Assign scenes", HELP_SCENES);
            egui::ScrollArea::horizontal().id_salt("scenes").scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).max_width(ui.available_width() * 0.35).show(ui, |ui| {
                for (k, s) in self.scenes.iter().enumerate() {
                    let on = on(Some(s));
                    let full = self.has_chart(Some(s));
                    let b = egui::Button::new(RichText::new(if full { format!("{}", k + 1) } else { format!("({})", k + 1) }).strong().color(if on { Color32::from_gray(16) } else { scene_color(k) })).fill(if on { scene_color(k) } else { Color32::from_gray(52) }).min_size(egui::vec2(32.0, 0.0));
                    let r = ui.add(b).on_hover_text(format!("Scene {}, {}{}", k + 1, if full { format!("chart photo {}", Self::stem(self.chart_of(s))) } else { "no chart yet".into() }, if k < 9 { format!(" (key {})", k + 1) } else { String::new() }));
                    if on && self.chip_at.as_ref().is_none_or(|c| c.0 != k || c.1 != *s) {
                        r.scroll_to_me_animation(None, egui::style::ScrollAnimation::none());
                        at = Some((k, s.clone()));
                    }
                    if r.clicked() || r.dnd_release_payload::<Dragged>().is_some() {
                        to = Some(Some(Some(s.clone())));
                    }
                }
            });
            let r = ui.add(egui::Button::new("None").selected(n > 0 && on(None))).on_hover_text("No correction (key 0)");
            if r.clicked() || r.dnd_release_payload::<Dragged>().is_some() {
                to = Some(Some(None));
            }
            auto = ui.button("Automatic").on_hover_text("Drop all manual dividers and assignments (key A)").clicked();
            cut = ui.add_enabled(n > 0, egui::Button::new("Split here")).on_hover_text("Different light from the first selected photo on (key D)").clicked();
            back = ui.add_enabled(!self.undo.is_empty(), egui::Button::new("Undo")).on_hover_text("Undo the last assignment (Ctrl+Z)").clicked();
            if !odd.is_empty() {
                show_odd = ui.link(RichText::new(format!("{}× different light?", odd.len())).color(WARN)).on_hover_text("Selects the photos for which the camera measured clearly different light than at the chart. Only a suspicion, nothing is assigned by itself.").clicked();
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().slider_width = 90.0;
                ui.add(egui::Slider::new(&mut self.set.thumb, 100.0..=260.0).show_value(false)).on_hover_text("Image size in the timeline");
                note(ui, "Size");
                if ui.add(egui::DragValue::new(&mut self.set.valid).range(1..=1440).suffix(" min")).on_hover_text("A chart photo applies to photos up to this long before and after it. Between two charts, the nearer one counts.").changed() {
                    self.relink();
                }
                note(ui, "Chart applies for ±");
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
            if n == 0 { self.status = "Select photos first".into() } else { self.put(t) }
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
    /// Keys of the photo list while no input field is active
    fn list_keys(&mut self, ui: &mut Ui, order: &[usize], assign: bool) {
        if self.ask_auto {
            return;
        }
        use egui::{Key, Modifiers};
        if order.is_empty() || ui.memory(|m| m.focused().is_some()) {
            return;
        }
        let hit = |m: Modifiers, k: Key| ui.input_mut(|x| x.consume_key(m, k));
        if hit(Modifiers::COMMAND, Key::Z) {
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
        if self.sel.is_empty() || ui.input(|x| x.modifiers.any()) {
            return;
        }
        if let Some((_, f)) = [(Key::P, 1), (Key::X, -1), (Key::U, 0)].into_iter().find(|x| hit(Modifiers::NONE, x.0)) {
            self.set_flag(order, f);
        }
        if !assign {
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
        if hit(Modifiers::NONE, Key::D) {
            // from the earliest one if several photos are selected
            if let Some(i) = order.iter().copied().find(|i| self.sel.contains(i)) {
                self.split(i);
            }
        }
    }

    /// Request a large preview, never two at once. It is faster without correction.
    fn load_preview(&mut self, i: usize, corrected: bool) {
        let key = (self.paths[i].clone(), self.link[i].as_ref().filter(|_| corrected).map(|l| self.chart_of(l).clone()), self.set.steps.matrix, self.hand(i).filter(|_| corrected));
        if self.preview_key.as_ref() != Some(&key) && !self.loading {
            self.preview_key = Some(key.clone());
            self.preview_id += 1;
            self.tone = None;
            self.loading = true;
            // by hand there is no color matrix, only the white balance changes
            let (id, c, m) = (self.preview_id, self.fix(i).filter(|_| corrected), key.2 && key.3.is_none());
            self.spawn(move |tx| {
                let _ = tx.send(Msg::Preview(id, scene::preview(&key.0, c.as_ref(), m)));
            });
        }
    }
    /// Provide image `j` (0 before, 1 after) at exactly this size in screen pixels.
    fn refresh(&mut self, j: usize, px: egui::Vec2) {
        let key = (self.preview_id, px.x as usize, px.y as usize, (j == 1 && !self.plain).then_some((self.set.steps, self.tone)));
        if self.shown[j].as_ref().is_none_or(|x| x.0 != key) {
            if let Some(im) = &self.source[j] {
                let out = scene::display(im, key.1, key.2, key.3);
                if j == 1 {
                    self.hist[1] = Some(histogram(&out));
                }
                self.shown[j] = Some((key, self.tex(["before", "after"][j], &out)));
            }
        }
    }

    fn preview(&mut self, ui: &mut Ui) {
        let Some(i) = self.cur.filter(|&i| i < self.paths.len()) else {
            ui.centered_and_justified(|ui| ui.label(RichText::new(if self.paths.is_empty() { "Drop RAW photos or a folder here\n\nTake a photo of the chart shortly before or after your subject.\nFarbtreu assigns the correction automatically." } else { "Choose a photo from the list" }).size(16.0).color(DIM)));
            return;
        };
        // chart photos open with their evaluation, all others with the view chosen last
        if self.photos[i].is_some() && self.viewed.as_ref() != Some(&self.paths[i]) {
            let chart = self.link[i].as_ref().is_some_and(|l| *self.chart_of(l) == self.paths[i]) && self.has_chart(self.link[i].as_ref());
            (self.view, self.on_chart) = (if chart { View::Fit } else { self.last_view }, chart);
            self.viewed = Some(self.paths[i].clone());
        }
        self.load_preview(i, true);
        ui.horizontal(|ui| {
            ui.heading(self.paths[i].file_name().unwrap_or_default().to_string_lossy());
            if self.loading {
                ui.spinner();
            }
            self.mark_buttons(ui, i);
        });
        if self.dropper.is_some() {
            if !self.bare(i) || ui.input(|x| x.key_pressed(egui::Key::Escape)) {
                self.dropper = None;
            } else if self.view == View::Fit {
                self.view = View::Split;
            }
        }
        let old = self.view;
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.view, View::Fit, "Color fit");
            ui.selectable_value(&mut self.view, View::Split, "Split").on_hover_text("Before and after in one image, drag the slider with the mouse");
            ui.selectable_value(&mut self.view, View::Both, "Both");
            ui.selectable_value(&mut self.view, View::Before, "Before");
            ui.selectable_value(&mut self.view, View::After, "After");
        });
        if self.view != old && !(self.on_chart && self.view == View::Fit) {
            self.last_view = self.view;
        }
        if self.view == View::Fit {
            match self.link[i].as_ref().filter(|l| self.has_chart(Some(l))).map(|l| self.chart_of(l).clone()) {
                None => { note(ui, "No chart assigned, so there is no evaluation"); }
                Some(shot) => match self.solved.get(&shot).cloned() {
                    Some(Some(Ok(c))) => self.fit_view(ui, shot, &c),
                    Some(Some(Err(e))) => { ui.colored_label(WARN, e); }
                    _ => { note(ui, "Evaluating …"); }
                },
            }
            return;
        }
        if let Some(e) = &self.preview_err {
            ui.colored_label(WARN, e);
        }
        let imgs: Vec<usize> = (0..2).filter(|&k| self.source[k].is_some() && match self.view { View::Both | View::Split | View::Fit => true, View::Before => k == 0, View::After => k == 1 }).collect();
        if imgs.is_empty() && !self.loading {
            ui.weak("No preview available");
        }
        if self.plain && !self.loading && !imgs.is_empty() && self.view != View::Before {
            let wait = self.has_chart(self.link[i].as_ref()) && !self.link[i].as_ref().is_some_and(|l| matches!(self.solved.get(self.chart_of(l)), Some(Some(Err(_)))));
            note(ui, if wait { "Evaluating the chart …" } else { "No correction for this photo, so “After” is unchanged" });
        }
        let full = ui.available_size();
        let wipe = self.view == View::Split && imgs.len() == 2;
        let n = if wipe { 1.0 } else { imgs.len().max(1) as f32 };
        // portrait format and narrow windows: side by side, otherwise stacked, whichever is larger
        let fit = |s: egui::Vec2, w: f32, h: f32| (w / s.x).min(h / s.y);
        let s = imgs.first().and_then(|&k| self.source[k].as_ref()).map_or(egui::vec2(1.5, 1.0), |i| egui::vec2(i.w as f32, i.h as f32));
        let side = fit(s, full.x / n - 8.0, full.y - 24.0) >= fit(s, full.x, full.y / n - 26.0);
        let k = if side { fit(s, full.x / n - 8.0, full.y - 24.0) } else { fit(s, full.x, full.y / n - 26.0) };
        // compute at the real screen pixels, otherwise sharpness blurs when scaling down
        let px = (s * k * ui.ctx().pixels_per_point()).round();
        for &j in &imgs {
            self.refresh(j, px);
        }
        if let (true, [Some((_, a)), Some((_, b))]) = (wipe, &self.shown) {
            let (r, resp) = ui.allocate_exact_size(s * k, egui::Sense::click_and_drag());
            let p = ui.painter_at(r);
            if let Some(m) = resp.interact_pointer_pos().filter(|_| self.dropper.is_none()) {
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
            for (t, right, on) in [("Before", false, self.wipe > 0.12), ("After", true, self.wipe < 0.88)] {
                if on {
                    let b = egui::Rect::from_min_size(if right { r.right_top() + egui::vec2(-82.0, 10.0) } else { r.min + egui::vec2(10.0, 10.0) }, egui::vec2(72.0, 24.0));
                    p.rect_filled(b, 5.0, Color32::from_black_alpha(150));
                    p.text(b.center(), egui::Align2::CENTER_CENTER, t, font(13.0), Color32::WHITE);
                }
            }
            if self.dropper.is_some() {
                self.drop_on(i, r, &resp);
            }
            resp.on_hover_cursor(if self.dropper.is_some() { egui::CursorIcon::Crosshair } else { egui::CursorIcon::ResizeHorizontal });
            return;
        }
        let finish = self.set.steps.finish;
        let mut hits = vec![];
        let mut body = |ui: &mut Ui| {
            for &j in &imgs {
                let Some((_, t)) = &self.shown[j] else { continue };
                ui.vertical(|ui| {
                    ui.label(RichText::new(match j { 0 => "Before: camera image", _ if self.plain => "After: unchanged", _ if finish => "After: color and finishing", _ => "After: color" }).size(12.0).color(DIM)).on_hover_text("Both images come from the camera preview. Only the color and, if switched on, the finishing are changed. The result in your raw editor may differ slightly.");
                    hits.push(ui.add(egui::Image::new((t.id(), s * k)).sense(egui::Sense::click())));
                });
            }
        };
        if side { ui.horizontal_top(|ui| body(ui)); } else { body(ui); }
        if self.dropper.is_some() {
            for r in hits {
                self.drop_on(i, r.rect, &r);
                r.on_hover_cursor(egui::CursorIcon::Crosshair);
            }
        }
    }
    fn mark_buttons(&mut self, ui: &mut Ui, i: usize) {
        let f = self.flag(i);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            for (v, t, h) in [(-1, "Goner", "Mark as goner and go to the next photo (key X). Nothing is deleted"), (1, "Keeper", "Mark as keeper and go to the next photo (key P)")] {
                let on = f == Some(v);
                if ui.add(egui::Button::new(format!("{}{t}", if !on { "" } else if v == 1 { "✔ " } else { "✖ " })).selected(on)).on_hover_text(format!("{h}. Click again or press U to remove the mark.")).clicked() {
                    self.sel = HashSet::from([i]);
                    let order = if self.correct { self.listed() } else { self.order() };
                    self.set_flag(&order, if on { 0 } else { v });
                }
            }
        });
    }
    /// Eyedropper click into the photo
    fn drop_on(&mut self, i: usize, r: egui::Rect, resp: &egui::Response) {
        let Some(m) = resp.interact_pointer_pos().filter(|_| resp.clicked() && self.dropper == Some(false)) else { return };
        let (u, v) = (f64::from((m.x - r.left()) / r.width()), f64::from((m.y - r.top()) / r.height()));
        self.dropper = Some(true);
        let (path, keys, from) = (self.paths[i].clone(), self.bare_keys(i), Self::stem(&self.paths[i]));
        self.spawn(move |tx| {
            let _ = tx.send(Msg::Spot(from, keys, scene::neutral_spot(&path, u.clamp(0.0, 0.999), v.clamp(0.0, 0.999))));
        });
    }

    /// All evaluations of a chart photo: chart, color positions, lightness, deviations, matrix fit, light and exposure.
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
        // development only: capture the image further down
        if let Some(y) = std::env::var("FARBTREU_SCROLL").ok().and_then(|v| v.parse().ok()) {
            area = area.vertical_scroll_offset(y);
        }
        area.show(ui, |ui| plots(ui, &shot, c, &tex, best, visible));
    }

    /// Right bar: correction, histogram and steps at the top, transfer fixed at the bottom.
    fn side(&mut self, ui: &mut Ui) {
        egui::TopBottomPanel::bottom("transfer").frame(egui::Frame::NONE).show_separator_line(false).show_inside(ui, |ui| {
            ui.add_space(8.0);
            card(ui, |ui| self.transfer_card(ui));
            ui.add_space(8.0);
        });
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.add_space(8.0);
            card(ui, |ui| self.correction_card(ui));
            if let Some(i) = self.cur.filter(|&i| i < self.paths.len() && self.bare(i)) {
                ui.add_space(8.0);
                card(ui, |ui| self.wb_card(ui, i));
            }
            ui.add_space(8.0);
            card(ui, |ui| self.steps_card(ui));
            if self.hist[0].is_some() {
                ui.add_space(8.0);
                card(ui, |ui| self.histogram_card(ui));
            }
        });
    }

    fn histogram_card(&self, ui: &mut Ui) {
        ui.heading("Histogram");
        for (name, h) in [("Before", &self.hist[0]), ("After", &self.hist[1])] {
            let Some(h) = h else { continue };
            note(ui, format!("{name}   R {:.0}   G {:.0}   B {:.0}", h.mean[0], h.mean[1], h.mean[2]));
            note(ui, format!("Pure black {} %, pure white {} %", num(h.ends[0], 1), num(h.ends[1], 1)));
            let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 46.0), egui::Sense::hover());
            let p = ui.painter_at(r);
            p.rect_filled(r, 4.0, Color32::from_gray(20));
            // highest bar without the edges: clipped white should not flatten the rest
            let top = h.bins.iter().flat_map(|b| &b[1..63]).fold(1.0f32, |a, b| a.max(*b));
            for (k, col) in [Color32::from_rgb(240, 90, 80), Color32::from_rgb(90, 200, 100), Color32::from_rgb(100, 150, 255)].into_iter().enumerate() {
                let pts = (0..64).map(|i| egui::pos2(r.left() + r.width() * i as f32 / 63.0, r.bottom() - 1.0 - (h.bins[k][i] / top).min(1.0) * (r.height() - 4.0))).collect();
                p.add(egui::Shape::line(pts, egui::Stroke::new(1.3_f32, col)));
            }
        }
    }

    /// All steps with their values and the exact file contents.
    fn steps_card(&mut self, ui: &mut Ui) {
        let cur = self.cur.filter(|&i| i < self.paths.len());
        let c = cur.and_then(|i| self.fix(i));
        let hand = cur.is_some_and(|i| self.hand(i).is_some());
        head(ui, "Processing steps", HELP_STEPS);
        let old = self.set.steps;
        let s = &mut self.set.steps;
        let standard = c.as_ref().is_none_or(|c| scene::adobe_profile(&c.camera).is_some());
        let mut yes = true;
        ui.add_enabled(false, egui::Checkbox::new(&mut yes, "White balance"));
        note(ui, c.as_ref().map_or("No chart assigned".into(), |c| format!("{} K, tint {:+}{}. Can be changed in your raw editor", wb(c).0, wb(c).1, if hand { ", by hand" } else { "" })));
        ui.add_enabled(standard || !s.matrix, egui::Checkbox::new(&mut s.matrix, "Color matrix")).on_disabled_hover_text("Cannot be switched off without the standard profile of this camera");
        note(ui, if hand { "Needs a chart, not used for this photo" } else if s.matrix { "Corrects every hue, replaces the standard color look" } else { "Off: standard color look, only without color cast" });
        ui.checkbox(&mut s.finish, "Finishing");
        if s.finish {
            ui.horizontal(|ui| {
                ui.add_space(18.0);
                ui.checkbox(&mut s.auto, "White and black point").on_hover_text("Per photo: raises the exposure until the brightest 5 % are bright, less if larger areas of strong color would turn pale. The Highlights slider catches what would clip. Then the darkest 1 % go to black. At most 2.5 stops, photos are never made darker.");
            });
            if let (true, Some(t)) = (s.auto, self.tone) {
                ui.horizontal(|ui| {
                    ui.add_space(18.0);
                    note(ui, format!("Exposure {}, Highlights {}, Blacks {}", if t.ev == 0.0 { "0".into() } else { format!("+{}", num(t.ev, 2)) }, t.lights, t.blacks));
                });
            }
            ui.spacing_mut().slider_width = 130.0;
            for (v, max, name) in [(&mut s.contrast, 60, "Contrast"), (&mut s.sharp, 120, "Sharpness")] {
                ui.horizontal(|ui| {
                    ui.add_space(18.0);
                    ui.add_sized([62.0, 18.0], egui::Label::new(RichText::new(name).size(13.0)));
                    ui.add(egui::Slider::new(v, 0..=max));
                });
            }
            let d = scene::Steps::default();
            if (s.contrast, s.sharp) != (d.contrast, d.sharp) && ui.link("Default values").clicked() {
                (s.contrast, s.sharp) = (d.contrast, d.sharp);
            }
        } else {
            note(ui, "Off: nothing is set");
        }
        ui.checkbox(&mut s.linear, "Linear tone curve");
        note(ui, if s.linear { "Flatter and darker, not visible in the preview" } else { "Off: the usual contrast curve" });
        ui.checkbox(&mut s.lens, "Lens correction");
        note(ui, if s.lens { "Distortion and vignetting, applied by your raw editor" } else { "Off: nothing is set" });
        ui.checkbox(&mut s.ca, "Remove color fringes");
        note(ui, if s.ca { "Applied by your raw editor, not visible in the preview" } else { "Off: nothing is set" });
        let s = *s;
        // while a slider is dragged, save only after it is released
        self.unsaved |= s != old;
        if self.unsaved && !ui.ctx().input(|i| i.pointer.any_down()) {
            self.unsaved = false;
            self.save_settings();
        }
        ui.add_space(4.0);
        egui::CollapsingHeader::new("Show file contents").show(ui, |ui| {
            let (Some(i), Some(c)) = (cur, &c) else {
                note(ui, "Nothing is written for this photo");
                return;
            };
            let name = if hand {
                "Adobe Standard".into()
            } else {
                let Some(shot) = self.link[i].as_ref().and_then(|l| self.photos.iter().flatten().find(|p| p.path == *self.chart_of(l))) else { return };
                scene::profile_name(shot, c.serial, s)
            };
            let key = format!("{}|{name}|{:?}|{:?}{}", self.paths[i].display(), wb(c), s, format!("{:?}", self.tone));
            if self.xmp_view.as_ref().is_none_or(|v| v.0 != key) {
                let old = std::fs::read_to_string(self.paths[i].with_extension("xmp")).ok();
                self.xmp_view = Some((key, scene::xmp(old.as_deref(), &name, wb(c), s, self.tone).unwrap_or_else(|e| e)));
            }
            ui.strong(format!("{}.xmp", self.paths[i].file_stem().unwrap_or_default().to_string_lossy()));
            note(ui, "Next to the RAW file, existing entries are kept");
            ui.label(RichText::new(self.xmp_view.as_ref().map_or("", |v| &v.1)).monospace().size(10.5));
            if hand || !s.matrix && !s.linear {
                note(ui, "No separate camera profile, the standard profile is enough");
                return;
            }
            ui.strong(format!("{name}.dcp"));
            note(ui, scene::profile_dir().display().to_string());
            if s.matrix {
                note(ui, "Matrix camera to sRGB");
                for r in c.matrix {
                    ui.label(RichText::new(format!("{:>7.3} {:>7.3} {:>7.3}", r[0], r[1], r[2])).monospace());
                }
            } else {
                note(ui, "Standard profile of the camera with a linear tone curve");
            }
        });
        if log_path().exists() && ui.link("Open log").on_hover_text(log_path().display().to_string()).clicked() {
            let cmd = if cfg!(windows) { "notepad" } else { "open" };
            if let Err(e) = std::process::Command::new(cmd).arg(log_path()).spawn() {
                self.status = format!("Log not opened: {e}");
            }
        }
    }

    /// White balance by hand, for photos without a chart
    fn wb_card(&mut self, ui: &mut Ui, i: usize) {
        head(ui, "White balance by hand", HELP_HAND);
        let Some(p) = self.photos[i].clone() else { return };
        let Some(cam) = p.kelvin else {
            note(ui, "Not possible: the standard profile for this camera is missing.");
            return;
        };
        let name = Self::stem(&p.path);
        let keys = self.bare_keys(i);
        let set = self.hand(i);
        let on = self.dropper.is_some();
        if ui.add_enabled(self.dropper != Some(true), egui::Button::new(if on { "Now click a neutral spot" } else { "Eyedropper" }).selected(on).min_size(egui::vec2(ui.available_width(), 0.0))).on_hover_text("Then click something in the photo that is gray or white in reality").clicked() {
            self.dropper = if on { None } else { Some(false) };
        }
        let mut w = self.wb_edit.or(set).unwrap_or(cam);
        let mut done = false;
        ui.horizontal(|ui| {
            for r in [ui.add(egui::DragValue::new(&mut w.0).range(2000..=50000).speed(15.0).suffix(" K")).on_hover_text("Temperature: drag, or click and type"), ui.add(egui::DragValue::new(&mut w.1).range(-150..=150).speed(0.3).prefix("Tint ")).on_hover_text("Tint: negative is greener, positive more magenta")] {
                if r.changed() {
                    self.wb_edit = Some(w);
                }
                done |= r.drag_stopped() || r.lost_focus() || (r.changed() && !r.dragged() && !r.has_focus());
            }
        });
        if done {
            if let Some(w) = self.wb_edit.take().filter(|w| Some(*w) != set) {
                self.set_wb(keys.clone(), Some(w), &name);
            }
        }
        note(ui, if set.is_some() { format!("Set by hand. Camera: {} K, tint {:+}", cam.0, cam.1) } else { "Value of the camera, nothing is written".into() });
        if keys.len() > 1 {
            note(ui, format!("Applies to {} selected photos without a chart", keys.len()));
        }
        if let Some((l, from)) = self.wb_last.clone().filter(|l| Some(l.0) != set) {
            if ui.button(format!("Use {} K, tint {:+} again", l.0, l.1)).on_hover_text(format!("Last set for {from}")).clicked() {
                self.set_wb(keys.clone(), Some(l), &from);
            }
        }
        let Some(w) = set else { return };
        let scene: Vec<String> = (0..self.paths.len()).filter(|&k| self.link[k].is_some() && self.link[k] == self.link[i] && self.bare(k) && self.hand(k) != set).filter_map(|k| self.photos[k].as_ref().map(scene::key)).collect();
        if !scene.is_empty() && ui.button(format!("Apply to whole scene ({} more)", scene.len())).clicked() {
            self.set_wb(scene, Some(w), &name);
        }
        if ui.link("Back to the value of the camera").clicked() {
            self.set_wb(keys, None, &name);
        }
    }
    fn correction_card(&mut self, ui: &mut Ui) {
        head(ui, "Correction", HELP_FIT);
        if let Some(i) = self.cur.filter(|&i| i < self.paths.len()) {
            let named = |k: usize, s: &PathBuf| if self.has_chart(Some(s)) { format!("Scene {}, chart {}", k + 1, Self::stem(self.chart_of(s))) } else { format!("Scene {}, no chart", k + 1) };
            let hand = self.photos[i].as_ref().is_some_and(|p| self.manual.contains_key(&scene::key(p)));
            let text = match self.link[i].as_ref() {
                Some(s) => format!("{}{}", self.scene_no(s).map_or_else(|| Self::stem(s), |k| named(k, s)), if hand { "" } else { " (automatic)" }),
                None => "Without correction".into(),
            };
            let mut pick: Option<Option<Option<PathBuf>>> = None;
            egui::ComboBox::from_id_salt("chart").width(ui.available_width() - 8.0).selected_text(text).show_ui(ui, |ui| {
                if ui.button("Automatic (nearest chart)").clicked() {
                    pick = Some(None);
                }
                for (k, s) in self.scenes.iter().enumerate() {
                    if ui.button(named(k, s)).clicked() {
                        pick = Some(Some(Some(s.clone())));
                    }
                }
                if ui.button("Without correction").clicked() {
                    pick = Some(Some(None));
                }
            });
            if self.sel.len() > 1 {
                ui.weak(format!("applies to {} selected photos", self.sel.len()));
            }
            if let Some(h) = self.hints[i] {
                ui.colored_label(WARN, format!("Different light? {h}")).on_hover_text("Compares the camera's automatic settings with the chart photo. Only a suspicion: if the scene is right, press its number and the hint disappears.");
            }
            if let Some(p) = pick {
                self.put(p);
            }
            let mut look = false;
            if let Some(c) = self.corr(i) {
                egui::Grid::new("values").num_columns(2).spacing([14.0, 4.0]).show(ui, |ui| {
                    let mut row = |a: &str, b: String| {
                        ui.weak(a);
                        ui.label(b);
                        ui.end_row();
                    };
                    row("Chart", if chart::is_factory(c.serial) { c.chart_name.clone() } else { label(c.serial) });
                    let m = c.mean();
                    row("Accuracy", format!("ΔE {}, {}", num(m, 2), if m < 1.5 { "very good" } else if m < POOR { "good" } else { "please check" }));
                    row("Neutral point", c.gray_spread.map_or("not calibrated".into(), |s| format!("Gray patches, ±{} %", num(s, 1))));
                }).response.on_hover_text(format!("Worst patch: ΔE {}\nCross-check: ΔE {}\nLight falloff across the chart: {}", num(c.max(), 2), num(c.loo, 2), c.light.map_or("not measurable".into(), |l| format!("{:.0} %", l * 100.0))));
                if let Some(t) = chart_notes(c) {
                    note(ui, t).on_hover_text(HELP_NOTES);
                }
                if let Some(k) = self.photos[i].as_ref().filter(|p| p.model != c.camera) {
                    ui.colored_label(WARN, format!("The chart is from {}, the photo from {}", c.camera, k.model));
                }
                if let (Some((f, p)), Some(w)) = (&c.pick, c.wb) {
                    note(ui, format!("The eyedropper on {f} gives {} K / {:+}. Then set temperature {:+} K, tint {:+}", p.0, p.1, i64::from(w.0) - i64::from(p.0), w.1 - p.1)).on_hover_text(HELP_PICK);
                }
                look = ui.button("View color fit").clicked();
            }
            self.chart_choice(ui, i);
            if self.photos[i].as_ref().is_some_and(|p| p.chart.is_none()) {
                match self.solved.get(&self.paths[i]) {
                    None => {
                        if ui.link("Look for a chart in this photo").on_hover_text("In case a small or dark chart was missed").clicked() {
                            self.solve(self.paths[i].clone());
                        }
                    }
                    Some(Some(Err(e))) => { ui.colored_label(WARN, e); }
                    Some(_) => { note(ui, "Searching …"); }
                }
            }
            if look {
                self.view = View::Fit;
            }
        } else {
            note(ui, "No photo selected");
        }
    }

    fn transfer_card(&mut self, ui: &mut Ui) {
        head(ui, "Transfer", HELP_MOVE);
        ui.horizontal(|ui| {
            for (m, n, t) in [(Mode::Copy, "Copy", "Originals stay, copies with the correction go to the destination folder"), (Mode::Move, "Move", "Originals are deleted after the copy has been verified"), (Mode::InPlace, "In place", "Photos stay where they are, only the correction is stored next to them")] {
                if ui.selectable_value(&mut self.set.mode, m, n).on_hover_text(t).changed() {
                    self.confirm_move = false;
                }
            }
        });
        if self.set.mode != Mode::InPlace {
            ui.horizontal(|ui| {
                if ui.button("Destination …").clicked() {
                    if let Some(p) = rfd::FileDialog::new().pick_folder() {
                        self.set.target = Some(p);
                        self.save_settings();
                    }
                }
                let t = self.set.target.as_ref().map_or("not selected".into(), |p| p.display().to_string());
                ui.add(egui::Label::new(RichText::new(&t).size(12.0).color(DIM)).truncate()).on_hover_text(&t);
            });
            ui.checkbox(&mut self.set.by_day, "Sort by year and day");
        }
        ui.horizontal(|ui| {
            note(ui, "Chart photos");
            let mut c = self.chart_photos();
            let old = c;
            let name = |c: ChartPhotos| match c { ChartPhotos::With => "keep with the others", ChartPhotos::Goner => "mark as goners", ChartPhotos::Folder => "to subfolder “Charts”", ChartPhotos::Leave => "leave out", ChartPhotos::Delete => "delete afterwards" };
            egui::ComboBox::from_id_salt("chart photos").selected_text(name(c)).show_ui(ui, |ui| {
                for &v in ChartPhotos::choices(self.set.mode) {
                    ui.selectable_value(&mut c, v, name(v));
                }
            }).response.on_hover_text("Finished photos keep their correction in any case. Only with the chart photos can it be calculated again later, for example after a new calibration.\n\nMark as goners: they stay with the others, flagged as rejected. Keeper, or U to remove the mark, wins for single photos.");
            if c != old {
                self.set.chart_photos = c;
                self.confirm_move = false;
                self.save_settings();
            }
        });
        ui.checkbox(&mut self.only_sel, format!("Selected photos only ({})", self.sel.len()));
        let place = self.set.mode == Mode::InPlace;
        let goners = (0..self.paths.len()).filter(|&i| (if place { self.flag(i) } else { self.own_flag(i) }) == Some(-1)).count();
        if goners > 0 {
            if self.set.mode == Mode::InPlace {
                note(ui, format!("{goners} goners stay in place, flagged as rejected"));
            } else if ui.checkbox(&mut self.set.skip_goners, format!("Leave out goners ({goners})")).on_hover_text("They stay where they are. Farbtreu deletes nothing. Unchecked: they come along, flagged as rejected.").changed() {
                self.confirm_move = false;
                self.save_settings();
            }
        }
        let stay = self.stay();
        let who: Vec<usize> = (0..self.paths.len()).filter(|&i| (!self.only_sel || self.sel.contains(&i)) && !self.left_out(i) && !(stay && self.charted.contains(&self.paths[i]))).collect();
        let gone = self.to_delete().len();
        let (n, with) = (who.len() - gone, who.iter().filter(|&&i| self.fixed(i)).count() - gone);
        note(ui, format!("{n} photos, {with} with correction"));
        let busy = self.busy();
        // for test runs only: starts as soon as everything has been read
        if busy == 0 && self.job.total == 0 && self.set.mode == Mode::Copy && self.set.target.is_some() && std::env::var_os("FARBTREU_RUN").is_some() && self.paths.iter().enumerate().all(|(i, _)| self.fixed(i)) {
            self.start_transfer();
        }
        let ready = n > 0 && busy == 0 && !self.job.running && (self.set.mode == Mode::InPlace || self.set.target.is_some());
        let ask = self.set.mode == Mode::Move || gone > 0;
        if self.confirm_move && ask {
            if self.set.mode == Mode::Move {
                ui.colored_label(WARN, format!("Delete {n} originals after verified copies?"));
            }
            if gone > 0 {
                ui.colored_label(WARN, format!("Permanently delete {gone} chart photos? These photos can then no longer be recalculated."));
            }
            ui.horizontal(|ui| {
                if ui.add_enabled(ready, egui::Button::new(if self.set.mode == Mode::Move { "Yes, move" } else { "Yes, delete charts" })).clicked() {
                    self.confirm_move = false;
                    self.start_transfer();
                }
                if ui.button("Cancel").clicked() {
                    self.confirm_move = false;
                }
            });
        } else if primary(ui, ready, match self.set.mode { Mode::Copy => "Copy photos", Mode::Move => "Move photos", Mode::InPlace => "Store correction" }) {
            if ask {
                self.confirm_move = true;
            } else {
                self.start_transfer();
            }
        }
        if busy > 0 {
            note(ui, format!("Reading {busy} files …"));
        }
        if self.job.total > 0 {
            ui.add(egui::ProgressBar::new(self.job.done as f32 / self.job.total as f32).text(format!("{} / {}", self.job.done, self.job.total)));
            egui::ScrollArea::vertical().max_height(120.0).show(ui, |ui| self.job.errors.iter().for_each(|e| { ui.colored_label(WARN, e); }));
        }
    }

    fn print_tab(&mut self, ui: &mut Ui) {
        egui::SidePanel::right("print").exact_width(330.0).show_inside(ui, |ui| egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            head(ui, "New print", HELP_PRINT);
            ui.add_space(6.0);
            let mut changed = false;
            ui.horizontal(|ui| {
                changed |= ui.radio_value(&mut self.card, false, "Test chart").changed();
                changed |= ui.radio_value(&mut self.card, true, "Gray card").on_hover_text("Whole card in neutral gray, for the white balance eyedropper in any program").changed();
            });
            ui.label("Compensate color cast using");
            egui::ComboBox::from_id_salt("base").width(290.0).selected_text(self.base.map_or("no compensation".into(), label)).show_ui(ui, |ui| {
                changed |= ui.selectable_value(&mut self.base, None, "no compensation").changed();
                for c in self.charts.iter().filter(|c| !chart::is_factory(c.serial) && !c.gray.is_empty()) {
                    changed |= ui.selectable_value(&mut self.base, Some(c.serial), format!("{} · {} · {}", label(c.serial), c.printer, c.profile)).changed();
                }
            });
            let based = self.base.and_then(|b| self.charts.iter().find(|c| c.serial == b)).cloned();
            if let (Some(b), Some(i)) = (&based, &self.set.icc) {
                if chart::profile_name(i, self.set.lab) != b.profile {
                    ui.colored_label(WARN, "This calibration belongs to a different ICC profile");
                }
            }
            ui.label("Name");
            changed |= ui.text_edit_singleline(&mut self.name).changed();
            ui.label("Serial number");
            ui.horizontal(|ui| {
                changed |= ui.add(egui::DragValue::new(&mut self.serial).range(1..=chart::MAX_SERIAL)).changed();
                ui.strong(label(self.serial));
            });
            let exists = self.charts.iter().any(|c| c.serial == self.serial);
            if exists && !self.card {
                ui.colored_label(WARN, "This number is in use. Printing replaces the existing calibration.");
            }
            ui.label("Printed by");
            ui.horizontal(|ui| {
                let old = self.set.lab;
                ui.radio_value(&mut self.set.lab, false, "My printer");
                ui.radio_value(&mut self.set.lab, true, "Photo lab").on_hover_text("You save the chart as a PNG in Adobe RGB and order the print. The lab converts it to its printer, the ICC profile only predicts the result.");
                if old != self.set.lab {
                    self.save_settings();
                    changed = true;
                }
            });
            ui.label("ICC profile (printer and paper)");
            if ui.button("Choose profile …").clicked() {
                if let Some(p) = rfd::FileDialog::new().add_filter("ICC profile", &["icc", "icm"]).pick_file() {
                    self.set.lab |= chart::is_cmyk(&p);
                    self.set.icc = Some(p);
                    self.save_settings();
                    changed = true;
                }
            }
            ui.weak(self.set.icc.as_ref().map_or("not selected".into(), |p| p.file_name().unwrap_or_default().to_string_lossy().into_owned()));
            if let Some(e) = &self.render_error {
                ui.colored_label(WARN, e);
            }
            if !self.set.lab {
            ui.label("Printer");
            let old = self.set.printer.clone();
            egui::ComboBox::from_id_salt("printer").width(290.0).selected_text(&self.set.printer).show_ui(ui, |ui| {
                for p in &self.printers {
                    ui.selectable_value(&mut self.set.printer, p.clone(), p);
                }
            });
            if old != self.set.printer {
                self.dev = None;
                changed = true;
            }
            if ui.button("Printer settings …").clicked() {
                match printing::dialog(&self.set.printer, self.dev.as_ref()) {
                    Ok(Some(d)) => self.dev = Some(d),
                    Ok(None) => {}
                    Err(e) => self.status = e,
                }
            }
            }
            if changed {
                (self.rendered, self.render_error) = (None, None);
                self.confirm = false;
                self.render_asked = false;
            }
            ui.add_space(10.0);
            if self.set.icc.is_some() && !self.render_asked {
                self.render_asked = true;
                self.render_id += 1;
                let id = self.render_id;
                let (s, n, i, card, lab) = (self.serial, self.name.clone(), self.set.icc.clone().unwrap_or_default(), self.card, self.set.lab);
                let p = if lab { "Photo lab".into() } else { self.set.printer.clone() };
                self.spawn(move |tx| {
                    let _ = tx.send(Msg::Rendered(id, chart::render(s, &n, &p, &i, based.as_ref(), card, lab).map(Box::new)));
                });
            }
            if let Some(r) = &self.rendered {
                let de: Vec<f64> = r.expect.iter().map(|(_, s, l)| core::de2000(*s, *l)).collect();
                ui.label(format!("Expected deviation: ΔE {}", self::num(de.iter().sum::<f64>() / de.len() as f64, 1)));
                for ((n, _, l), d) in r.expect.iter().zip(&de).filter(|x| *x.1 > 2.0).take(if self.base.is_some() { 6 } else { 0 }) {
                    note(ui, format!("{}: outside the printer gamut, ΔE {}", (n).to_string(), self::num(*d, 1))).on_hover_text(format!("Prints as L {:.0}  a {:.0}  b {:.0}", l[0], l[1], l[2]));
                }
                let lab = r.embed.is_some();
                if lab {
                    note(ui, "Order a 10 × 15 cm print and switch off every automatic image enhancement. Calibrate the print when it arrives.");
                }
                if if lab { primary(ui, true, "Save as PNG for the lab …") } else { ui.button("Save as PNG …").on_hover_text("Already in the colors of this printer and paper. Print it without color management.").clicked() } {
                    if let Some(p) = rfd::FileDialog::new().add_filter("PNG", &["png"]).set_file_name(format!("{}.png", if self.card { "GRAYCARD".into() } else { label(self.serial) })).save_file() {
                        self.status = match r.save_png(&p) {
                            Ok(()) => match r.chart.clone() { Some(c) => self.printed_chart(c, "PNG saved. "), None => "PNG saved".into() },
                            Err(e) => e,
                        };
                    }
                }
            }
            if let Some(r) = self.rendered.as_ref().filter(|r| r.embed.is_none() && self.set.printer.to_uppercase().contains("SELPHY")) {
                if ui.button("Save for memory card (matte) …").on_hover_text(HELP_MATTE).clicked() {
                    let mut d = rfd::FileDialog::new().add_filter("JPEG", &["jpg"]).set_file_name(format!("{}.jpg", if self.card { "GRAYCARD".into() } else { label(self.serial) }));
                    if let Some(c) = scene::memory_card() {
                        d = d.set_directory(c);
                    }
                    if let Some(p) = d.save_file() {
                        self.matte = true;
                        self.status = match chart::save_jpeg(&r.rgb, &p) {
                            Ok(()) => match r.chart.clone() { Some(c) => self.printed_chart(c, "Saved for the memory card. "), None => "Saved for the memory card".into() },
                            Err(e) => e,
                        };
                    }
                }
            }
            if self.rendered.as_ref().is_some_and(|r| r.embed.is_none()) && !self.confirm && primary(ui, !self.set.printer.is_empty(), "Print") {
                self.confirm = true;
            }
            if self.confirm {
                ui.colored_label(ACCENT, format!("Print 1 sheet on “{}”?", self.set.printer));
                ui.horizontal(|ui| {
                    if ui.button("Yes, print").clicked() {
                        self.confirm = false;
                        self.status = "Sending print job …".into();
                        if let Some(r) = &self.rendered {
                            let (im, p, d, t) = (r.rgb.clone(), self.set.printer.clone(), self.dev.clone(), if self.card { "Gray card".into() } else { label(self.serial) });
                            self.spawn(move |tx| {
                                let _ = tx.send(Msg::Printed(printing::print(&p, d.as_ref(), &im, &t)));
                            });
                        }
                    }
                    if ui.button("Cancel").clicked() {
                        self.confirm = false;
                    }
                });
            }
            ui.add_space(10.0);
note(ui, "Switch off color corrections in the printer driver, the profile has already been applied.");
        }));
        egui::CentralPanel::default().show_inside(ui, |ui| match &self.sheet {
            Some(t) => {
                note(ui, "Print file in device colors, not color-accurate on screen");
                ui.add(egui::Image::new(t).shrink_to_fit());
            }
            None => {
                ui.centered_and_justified(|ui| ui.weak("Choose an ICC profile to see the preview here"));
            }
        });
    }

    fn chart_list(&mut self, ui: &mut Ui) {
        head(ui, "My charts", HELP_LIST);
        if ui.add_sized([ui.available_width(), 34.0], egui::Button::new("New chart")).clicked() {
            self.step = Step::Print;
        }
        ui.add_space(6.0);
        egui::TopBottomPanel::bottom("backup").frame(egui::Frame::NONE).show_separator_line(false).show_inside(ui, |ui| {
            card(ui, |ui| self.sync_card(ui));
            ui.add_space(8.0);
        });
        let (mut again, mut gone) = (false, None);
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for c in self.charts.iter().rev() {
                let pass = chart::is_factory(c.serial);
                let on = self.shop_chart == c.serial;
                let state = if pass { "Needs no calibration".to_string() } else { match c.neutral_field() { None => "not calibrated".to_string(), Some((i, _)) => format!("calibrated  ·  neutral gray {}", c.patches[i].id) } };
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 58.0), egui::Sense::click());
                let p = ui.painter_at(rect);
                p.rect_filled(rect, 8.0, if on { Color32::from_rgb(52, 86, 136) } else if resp.hovered() { Color32::from_gray(52) } else { CARD });
                p.text(rect.min + egui::vec2(12.0, 10.0), egui::Align2::LEFT_TOP, chart_title(c.serial), egui::FontId::proportional(15.0), Color32::WHITE);
                p.text(egui::pos2(rect.right() - 12.0, rect.top() + 12.0), egui::Align2::RIGHT_TOP, if pass { "24 patches".into() } else { c.created.clone() }, egui::FontId::proportional(12.0), if on { Color32::from_gray(210) } else { DIM });
                p.text(rect.min + egui::vec2(12.0, 33.0), egui::Align2::LEFT_TOP, state, egui::FontId::proportional(12.0), if c.gray.is_empty() { WARN } else if on { Color32::from_gray(225) } else { DIM });
                if !pass {
                    resp.context_menu(|ui| {
                        if ui.button("Delete …").clicked() {
                            self.delete = Some(c.serial);
                            ui.close();
                        }
                    });
                }
                if self.delete == Some(c.serial) {
                    card(ui, |ui| {
                        ui.colored_label(WARN, format!("Delete {}?", label(c.serial)));
                        note(ui, "The number stays reserved, so that the old print is not mistaken for a new one. Calibration and photo move to the folder “deleted” in your library.");
                        ui.horizontal(|ui| {
                            if ui.add_enabled(!self.shop_busy, egui::Button::new("Yes, delete")).clicked() {
                                gone = self.delete;
                            }
                            if ui.button("Cancel").clicked() {
                                self.delete = None;
                            }
                        });
                    });
                } else if on && !pass && ui.link("Delete …").clicked() {
                    self.delete = Some(c.serial);
                }
                if resp.on_hover_text(&c.name).clicked() && !on {
                    self.delete = None;
                    self.shop_chart = c.serial;
                    again = matches!(&self.shop_corr, Some(Ok(k)) if k.seen.contains(&c.serial));
                    if !again {
                        // the photo belongs to the previously selected chart
                        (self.shop_photo, self.shop_tex, self.shop_corr) = (None, None, None);
                    }
                    self.step = if !c.gray.is_empty() { Step::Check } else if again { Step::Calibrate } else { Step::Shoot };
                }
            }
        });
        if let Some(n) = gone {
            self.delete = None;
            self.delete_chart(n);
        } else if let (true, Some(p)) = (again, self.shop_photo.clone()) {
            self.shop_open(p);
        }
    }

    /// Print, photograph, calibrate and check in one place.
    fn workshop(&mut self, ui: &mut Ui) {
        let c = self.charts.iter().find(|c| c.serial == self.shop_chart).cloned();
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            for (s, n) in [(Step::Print, "1  Print"), (Step::Shoot, "2  Photograph"), (Step::Calibrate, "3  Calibrate"), (Step::Check, "4  Check")] {
                // purchased charts are measured at the factory
                let on = !chart::is_factory(self.shop_chart) || matches!(s, Step::Print | Step::Check);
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
        if chart::is_factory(self.shop_chart) && self.step != Step::Print {
            self.step = Step::Check;
        }
        match self.step {
            Step::Print => self.print_tab(ui),
            Step::Shoot => self.shop_shoot(ui),
            Step::Calibrate => self.shop_calibrate(ui),
            Step::Check => self.shop_check(ui, c),
        }
    }
    /// What the print is calibrated against
    fn gauge_choice(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label("Calibrate with");
            ui.selectable_value(&mut self.gauge, Gauge::Gray, "Neutral gray (standard)").on_hover_text("One neutral surface next to the chart. Measures the color cast of the gray patches, the colors stay as predicted.");
            ui.selectable_value(&mut self.gauge, Gauge::Colors, "Color chart").on_hover_text("A purchased ColorChecker or SpyderCheckr next to the chart. Measures all 24 patches. No gray card needed.");
        });
        ui.add_space(6.0);
    }
    fn shop_shoot(&mut self, ui: &mut Ui) {
        let mut pick = false;
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.set_max_width(640.0);
            if self.matte {
                head(ui, "First print from the memory card", HELP_MATTE);
                ui.label(HELP_MATTE);
                if ui.button("Printed").clicked() {
                    self.matte = false;
                }
                ui.add_space(16.0);
            }
            head(ui, "Take the calibration photo", HELP_REF);
            ui.label("Once per print. After that, the color cast of this print is known.");
            ui.add_space(8.0);
            self.gauge_choice(ui);
            for (n, (t, d)) in SHOOT.iter().enumerate() {
                let (t, d) = match n {
                    1 if self.gauge == Gauge::Colors => &SHOOT_COLORS[0],
                    4 if self.gauge == Gauge::Colors => &SHOOT_COLORS[1],
                    _ => &(*t, *d),
                };
                ui.horizontal_top(|ui| {
                    ui.add_sized([26.0, 22.0], egui::Label::new(RichText::new(format!("{}", n + 1)).size(18.0).color(ACCENT)));
                    ui.vertical(|ui| {
                        ui.strong(*t);
                        ui.label(*d);
                    });
                });
                ui.add_space(6.0);
            }
            ui.scope(|ui| {
                ui.set_max_width(260.0);
                pick = primary(ui, true, "Open calibration photo …");
            });
            ui.add_space(16.0);
            let (title, help, rows): (_, _, &[_]) = if self.gauge == Gauge::Gray { ("What can serve as the neutral reference?", HELP_WHITE, &WHITES) } else { ("Which color charts can be used?", HELP_TARGET, &TARGETS) };
            card(ui, |ui| {
                head(ui, title, help);
                ui.add_space(4.0);
                egui::Grid::new(title).num_columns(2).spacing([16.0, 8.0]).show(ui, |ui| {
                    for &(what, rate, why) in rows {
                        ui.vertical(|ui| {
                            ui.set_width(210.0);
                            ui.strong(what);
                            ui.label(RichText::new(rate).color(if matches!(rate, "Avoid" | "Not suitable") { WARN } else { ACCENT }));
                        });
                        ui.vertical(|ui| {
                            ui.set_width(360.0);
                            ui.label(why);
                        });
                        ui.end_row();
                    }
                });
            });
        });
        if pick {
            self.shop_pick();
        }
    }
    fn shop_calibrate(&mut self, ui: &mut Ui) {
        let mut pick = false;
        ui.horizontal(|ui| {
            head(ui, "Calibrate", HELP_CAL);
            pick = ui.button("Another photo …").clicked();
            if let Some(p) = &self.shop_photo {
                ui.weak(p.file_name().unwrap_or_default().to_string_lossy());
            }
        });
        if pick {
            self.shop_pick();
        }
        self.gauge_choice(ui);
        let Some(p) = self.shop_photo.clone() else {
            note(ui, format!("Open a photo, or drop one here, that shows the chart and the {} side by side.", if self.gauge == Gauge::Gray { "neutral gray reference" } else { "ColorChecker or SpyderCheckr" }));
            return;
        };
        match &self.shop_corr {
            None => { ui.weak("Looking for the chart …"); return; }
            Some(Err(e)) => { ui.colored_label(WARN, e); }
            Some(Ok(k)) => {
                let known = self.charts.iter().any(|c| c.serial == k.serial && !c.gray.is_empty());
                let target = k.seen.iter().copied().find(|s| chart::is_factory(*s));
                let again = if known { " The existing calibration will be replaced." } else { "" };
                match (self.gauge, target) {
                    (Gauge::Gray, _) => ui.colored_label(ACCENT, format!("{} detected. Now click the middle of the neutral gray reference.{again}", label(k.serial))),
                    (Gauge::Colors, Some(f)) => ui.colored_label(ACCENT, format!("{} and {} detected.{again}", label(k.serial), chart_title(f))),
                    (Gauge::Colors, None) => ui.colored_label(WARN, format!("{} detected, but no ColorChecker or SpyderCheckr. It must lie next to the chart, completely visible, and fill at least one seventh of the photo width.", label(k.serial))),
                };
                if let Some((t, _)) = k.wb.filter(|w| w.0 < WARM) {
                    ui.colored_label(WARN, format!("Warm light, about {t} K. Printed and purchased colors shift differently under lamps. In daylight the calibration is more reliable."));
                }
                if k.seen.len() > 1 {
                    ui.weak(format!("The photo shows {}. {} will be calibrated, choose another in the list on the left.", k.seen.iter().map(|s| chart_title(*s)).collect::<Vec<_>>().join(", "), label(k.serial)));
                }
                if let (Gauge::Colors, Some(f)) = (self.gauge, target) {
                    let serial = k.serial;
                    let ready = !self.shop_busy;
                    let go = ui.scope(|ui| {
                        ui.set_max_width(420.0);
                        primary(ui, ready, &format!("Measure all 24 patches against the {}", chart_title(f)))
                    });
                    if go.inner {
                        let (charts, p) = (self.charts.clone(), p.clone());
                        self.shop_busy = true;
                        self.status = "Measuring …".into();
                        self.spawn(move |tx| {
                            let _ = tx.send(Msg::Calibrated(scene::remeasure(&p, &charts, serial).map(Box::new)));
                        });
                    }
                }
                if let Some(t) = &self.shop_tex {
                    let (a, s) = (ui.available_size(), t.size_vec2());
                    let r = ui.add(egui::Image::new((t.id(), s * (a.x / s.x).min(a.y / s.y))).sense(if self.gauge == Gauge::Gray { egui::Sense::click() } else { egui::Sense::hover() }));
                    let r = if self.gauge == Gauge::Gray { r.on_hover_cursor(egui::CursorIcon::Crosshair) } else { r };
                    let other = target.filter(|_| self.gauge == Gauge::Colors).map(|f| (f, "reference"));
                    mark_charts(ui, r.rect, k, &[Some((k.serial, "will be calibrated")), other].into_iter().flatten().collect::<Vec<_>>());
                    if let (true, false, Some(q)) = (r.clicked(), self.shop_busy, r.interact_pointer_pos()) {
                        let h = (q - r.rect.min) / r.rect.size();
                        let (charts, serial) = (self.charts.clone(), k.serial);
                        self.shop_busy = true;
                        self.status = "Calibrating …".into();
                        self.spawn(move |tx| {
                            let _ = tx.send(Msg::Calibrated(scene::calibrate(&p, f64::from(h.x), f64::from(h.y), &charts, serial).map(Box::new)));
                        });
                    }
                }
            }
        }
    }
    /// Photo behind the evaluation, small above the color fit. A click shows it large.
    fn shop_strip(&mut self, ui: &mut Ui, serial: u32) {
        let Some(p) = self.shop_photo.clone() else { return };
        let gauge = chart::gauge_photo(serial);
        let own = gauge.as_ref().is_some_and(|g| chart::is_gauge(&p, g));
        let (mut pick, mut back) = (false, false);
        ui.horizontal(|ui| {
            if let Some(t) = &self.shop_tex {
                let s = t.size_vec2();
                let r = ui.add(egui::Image::new((t.id(), s * (130.0 / s.y))).corner_radius(6.0).sense(egui::Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand);
                if let Some(Ok(k)) = &self.shop_corr {
                    mark_charts(ui, r.rect, k, &[(k.serial, "")]);
                }
                if r.on_hover_text(if self.shop_big { "Show color fit" } else { "Show photo large" }).clicked() {
                    self.shop_big = !self.shop_big;
                }
            }
            ui.vertical(|ui| {
                ui.strong(if own { "Calibration photo" } else { "Chart photo" });
                note(ui, chart::photo_name(&p));
                if own {
                    note(ui, "The chart was calibrated with this photo, so ΔE is small here by design. Another photo shows how accurate the chart really is.");
                }
                if self.shop_tex.is_some() && ui.link(if self.shop_big { "Show color fit" } else { "Enlarge" }).clicked() {
                    self.shop_big = !self.shop_big;
                }
                pick = ui.link("Another photo …").clicked();
                back = gauge.is_some() && !own && ui.link("To the calibration photo").clicked();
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
            ui.weak("No chart yet");
            return;
        };
        let best = c.neutral_field();
        let mut again = false;
        card(ui, |ui| {
            ui.horizontal(|ui| {
                match best {
                    None => { ui.colored_label(WARN, "Not calibrated yet. Continue with step 2."); }
                    Some((i, d)) => {
                        ui.label(RichText::new(format!("Neutral gray: {} {}", c.patches[i].id, (&c.patches[i].name).to_string())).size(18.0).strong());
                        info(ui, "Neutral gray of this chart", HELP_CHECK);
                        note(ui, format!("Color cast at most {} %. {}", num(d, 1), if d <= 2.0 { "Suitable for any white balance eyedropper." } else if d <= 3.5 { "Usable for the eyedropper." } else { "After using the eyedropper, enter the offset shown under Photos, Correction." }));
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| again = best.is_some() && !chart::is_factory(c.serial) && ui.button("Reprint corrected …").clicked());
            });
            if best.is_some() {
                ui.horizontal(|ui| {
                    for (i, p) in c.patches.iter().enumerate().skip(18) {
                        let Some(g) = c.gray.get(&p.id) else { continue };
                        let on = best.is_some_and(|b| b.0 == i);
                        ui.label(RichText::new(format!("{} {}", p.id, (&p.name).to_string())).size(12.0).color(if on { ACCENT } else { Color32::from_gray(225) }));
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
            // calibration photo, else the remembered photo, else one just loaded with this chart
            let known = self.set.shots.get(&c.serial).filter(|p| p.exists()).cloned();
            let open = || self.solved.iter().find(|(p, r)| matches!(r, Some(Ok(k)) if k.serial == c.serial) && p.exists()).map(|x| x.0.clone());
            if let Some(p) = chart::gauge_photo(c.serial).or(known).or_else(open) {
                self.shop_open(p);
            }
        }
        self.shop_strip(ui, c.serial);
        if let (true, Some(t)) = (self.shop_big, &self.shop_tex) {
            let (a, s) = (ui.available_size(), t.size_vec2());
            let r = ui.add(egui::Image::new((t.id(), s * (a.x / s.x).min(a.y / s.y))).sense(egui::Sense::click()));
            if let Some(Ok(k)) = &self.shop_corr {
                mark_charts(ui, r.rect, k, &[(k.serial, "in use")]);
            }
            if r.clicked() {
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
            note(ui, "Evaluating …");
        } else if self.shop_photo.is_none() && ui.button("Open chart photo, show color fit …").clicked() {
            self.shop_pick();
            self.step = Step::Check;
        }
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            note(ui, format!("{}   ·   {}   ·   {}", c.printer, c.profile, c.created.clone()));
            note(ui, format!("Color values: {}", (&c.reference).to_string()));
            ui.add_space(6.0);
            egui::Grid::new(c.serial).spacing([6.0, 6.0]).show(ui, |ui| {
                for (i, p) in c.patches.iter().enumerate() {
                    let rgb = core::lab_rgb(p.lab).map(|v| (core::encode(v) * 255.0) as u8);
                    let (r, _) = ui.allocate_exact_size(egui::vec2(128.0, 52.0), egui::Sense::hover());
                    ui.painter().rect_filled(r, 4.0, Color32::from_rgb(rgb[0], rgb[1], rgb[2]));
                    let ink = if p.lab[0] > 55.0 { Color32::BLACK } else { Color32::WHITE };
                    ui.painter().text(r.min + egui::vec2(6.0, 5.0), egui::Align2::LEFT_TOP, format!("{} {}\n{:.0} / {:.0} / {:.0}", p.id, (&p.name).to_string(), p.lab[0], p.lab[1].round() + 0.0, p.lab[2].round() + 0.0), egui::FontId::proportional(12.0), ink);
                    if best.is_some_and(|b| b.0 == i) {
                        ui.painter().rect_stroke(r, 4.0, egui::Stroke::new(3.0_f32, ACCENT), egui::StrokeKind::Outside);
                    }
                    if i % 6 == 5 {
                        ui.end_row();
                    }
                }
            });
            note(ui, "Values: L / a / b. Blue outline: recommended neutral gray.");
            if c.serial == chart::PASSPORT {
                ui.add_space(14.0);
                ui.label(RichText::new("What the patches are for").size(15.0).strong());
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

/// White balance as shown on the sliders
fn wb(c: &Correction) -> (u32, i32) {
    c.wb.unwrap_or((core::TEMP, core::TINT))
}

// ---------- evaluation ----------
const INK: Color32 = Color32::from_gray(225);
const LINE: Color32 = Color32::from_gray(62);
/// Red, green and blue as data series
const CH: [Color32; 3] = [Color32::from_rgb(240, 90, 80), Color32::from_rgb(90, 200, 100), Color32::from_rgb(100, 150, 255)];
const ORANGE: Color32 = Color32::from_rgb(230, 130, 50);
fn font(s: f32) -> egui::FontId {
    egui::FontId::proportional(s)
}
type Ticks = Vec<(f64, String)>;
fn ticks(a: i32, b: i32, step: usize) -> Ticks {
    (a..=b).step_by(step).map(|v| (f64::from(v), v.to_string())).collect()
}
/// Frame of a diagram: title, axes, grid lines. `map` maps values to the screen.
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
    /// Bar from 0 to `v`
    fn bar(&self, x: f64, w: f64, v: f64, col: Color32) {
        self.p.rect_filled(egui::Rect::from_two_pos(self.map(x - w / 2.0, 0.0), self.map(x + w / 2.0, v.clamp(self.y.0, self.y.1))), 2.0, col);
    }
    fn near(&self, pts: &[egui::Pos2]) -> Option<usize> {
        let h = self.resp.hover_pos()?;
        (0..pts.len()).min_by(|&a, &b| pts[a].distance(h).total_cmp(&pts[b].distance(h))).filter(|&n| pts[n].distance(h) < 16.0)
    }
    /// Bar under the mouse pointer at unit width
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
    let name = if chart::is_factory(c.serial) { c.chart_name.clone() } else { label(c.serial) };
    ui.label(RichText::new(format!("{}   ·   {name}   ·   ΔE mean {}   ·   worst patch {}   ·   cross-check {}", chart::photo_name(shot), num(c.mean(), 2), num(c.max(), 2), num(c.loo, 2))).size(13.0));
    note(ui, "Inside: target color, outside: photo after correction, number = ΔE. Blue outline: patch for the eyedropper");
    let full = ui.available_width();
    let mut hover: Option<usize> = None;
    // ---- Chart ----
    let s = tex.size_vec2();
    let k = (full / s.x).min(visible * 0.5 / s.y);
    let (r, resp) = ui.allocate_exact_size(s * k, egui::Sense::hover());
    let p = ui.painter_at(r.intersect(ui.clip_rect()));
    p.image(tex.id(), r, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
    let pass = chart::is_factory(c.serial);
    let pos = chart::positions();
    for (n, (_, soll, _)) in c.fields.iter().enumerate() {
        // center and half edge of the measured area in pixels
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
        let t = if c.ok[n] { num(c.de[n], 1) } else if c.odd.contains(&n) { "left out".into() } else { "too bright".into() };
        p.text(q.center(), egui::Align2::CENTER_CENTER, t, font((half * k * 0.9).clamp(9.0, 15.0)), edge);
    }
    ui.add_space(12.0);
    let w = (full - 28.0) / 2.0;
    // ---- color position and lightness ----
    ui.horizontal_top(|ui| {
        let a = Axes::new(ui, w, "Color position a (horizontal) / b: ring target, dot photo", (-60.0, 80.0, ticks(-60, 80, 20)), (-60.0, 80.0, ticks(-60, 80, 20)), true);
        ui.add_space(8.0);
        let b = Axes::new(ui, w, "Lightness L: target (horizontal) / photo", (0.0, 100.0, ticks(0, 100, 20)), (0.0, 100.0, ticks(0, 100, 20)), true);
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
            // label colored patches in the a/b plot and gray patches in the lightness plot, otherwise it gets too crowded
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
    // ---- deviations ----
    ui.horizontal_top(|ui| {
        let top = c.max().ceil().max(3.0);
        let a = Axes::new(ui, w, "Deviation ΔE per patch (below 1 barely visible)", (0.0, 24.0, (0..24).map(|n| (n as f64 + 0.5, if w > 420.0 || n % 2 == 0 { id(n) } else { String::new() })).collect()), (0.0, top, ticks(0, top as i32, (top as usize / 6).max(1))), false);
        hover = hover.or(a.column().filter(|n| *n < c.fields.len()));
        for n in 0..c.fields.len().min(24) {
            a.bar(n as f64 + 0.5, 0.7, c.de[n], if hover == Some(n) { INK } else if c.ok[n] { ACCENT } else { DIM });
        }
        ui.add_space(8.0);
        let d: Vec<(f64, f64)> = c.fields.iter().skip(18).map(|f| (f.2[1] - f.1[1], f.2[2] - f.1[2])).collect();
        let m = d.iter().fold(1.0f64, |m, v| m.max(v.0.abs()).max(v.1.abs())).ceil();
        let b = Axes::new(ui, w, "Color cast of the gray patches after correction", (0.0, 6.0, (0..6).map(|n| (n as f64 + 0.5, id(18 + n))).collect()), (-m, m * 1.35, ticks(-m as i32, m as i32, (m as usize / 3).max(1))), false);
        b.p.hline(b.r.x_range(), b.map(0.0, 0.0).y, egui::Stroke::new(1.0_f32, DIM));
        for (n, v) in d.iter().enumerate() {
            b.bar(n as f64 + 0.32, 0.3, v.0, ACCENT);
            b.bar(n as f64 + 0.68, 0.3, v.1, ORANGE);
        }
        b.legend(&[(ACCENT, "Δa, + reddish".into()), (ORANGE, "Δb, + yellowish".into())]);
        hover = hover.or(b.column().filter(|n| *n < d.len()).map(|n| n + 18));
    });
    ui.add_space(12.0);
    // ---- matrix fit ----
    let soll: Vec<core::V3> = c.fields.iter().map(|f| core::lab_rgb(f.1)).collect();
    let after: Vec<core::V3> = c.fields.iter().map(|f| core::lab_rgb(f.2)).collect();
    if let Some(back) = core::inv(&c.matrix) {
        // camera values only neutralized, brightness matched at the gray patches
        let cam: Vec<core::V3> = after.iter().map(|v| { let q = core::mv(&back, *v); std::array::from_fn(|i| q[i] / c.neutral[i]) }).collect();
        let g = |v: &[core::V3]| (18..v.len()).filter(|&i| c.ok[i]).map(|i| v[i][1]).sum::<f64>();
        let f = g(&soll) / g(&cam);
        let before: Vec<core::V3> = cam.iter().map(|v| v.map(|x| x * f)).collect();
        ui.horizontal_top(|ui| {
            for (title, v) in [("Fit before the color matrix: target (horizontal) / camera", &before), ("Fit after the color matrix: target (horizontal) / photo", &after)] {
                let t: Ticks = [(0.01, "0,01"), (0.03, "0,03"), (0.1, "0,1"), (0.3, "0,3"), (1.0, "1")].into_iter().map(|(v, l): (f64, &str)| (v.log10(), l.into())).collect();
                let a = Axes::new(ui, w, title, (-2.1, 0.1, t.clone()), (-2.1, 0.1, t), true);
                a.p.line_segment([a.map(-2.1, -2.1), a.map(0.1, 0.1)], egui::Stroke::new(1.0_f32, DIM));
                let mut l = vec![];
                for k in 0..3 {
                    let ok: Vec<usize> = (0..v.len()).filter(|&n| c.ok[n]).collect();
                    let mean = ok.iter().map(|&n| soll[n][k]).sum::<f64>() / ok.len().max(1) as f64;
                    let (e, t) = ok.iter().fold((0.0, 0.0), |(e, t), &n| (e + (v[n][k] - soll[n][k]).powi(2), t + (soll[n][k] - mean).powi(2)));
                    l.push((CH[k], format!("{} R² {}", ["R", "G", "B"][k], num(1.0 - e / t, 4))));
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
    // ---- light and exposure ----
    ui.horizontal_top(|ui| {
        let (r, resp) = ui.allocate_exact_size(egui::vec2(w, 240.0), egui::Sense::hover());
        let p = ui.painter_at(r.intersect(ui.clip_rect()));
        p.text(r.min, egui::Align2::LEFT_TOP, c.light.map_or("Illumination: not measurable here".into(), |l| format!("Light on the chart, {:.0} % difference (evened out)", l * 100.0)), font(13.0), INK);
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
            let a = Axes::new(ui, w, &format!("RAW exposure, patch {}: {}", id(n), if peak(v) < 0.97 { format!("{} stops headroom", num((0.97 / peak(v)).log2(), 1)) } else { "overexposed".into() }), (0.0, 3.0, (0..3).map(|k| (k as f64 + 0.5, ["Red", "Green", "Blue"][k].into())).collect()), (0.0, 100.0, ticks(0, 100, 20)), false);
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
            ui.strong((name).to_string());
            ui.label(format!("Target  L {}  a {}  b {}", num(s[0], 1), num(s[1], 1), num(s[2], 1)));
            ui.label(format!("Photo  L {}  a {}  b {}", num(m[0], 1), num(m[1], 1), num(m[2], 1)));
            ui.label(format!("ΔE {}", num(c.de[n], 2)));
        });
    }
}

// ---------- building blocks ----------
const CARD: Color32 = Color32::from_gray(42);
const DIM: Color32 = Color32::from_gray(160);
fn card<R>(ui: &mut Ui, f: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new().fill(CARD).corner_radius(8).inner_margin(12).show(ui, |ui| {
        ui.set_width(ui.available_width());
        f(ui)
    }).inner
}
/// Secondary text
fn note(ui: &mut Ui, t: impl Into<String>) -> egui::Response {
    ui.label(RichText::new(t).size(12.0).color(DIM))
}
/// Main action of a view
fn primary(ui: &mut Ui, on: bool, t: &str) -> bool {
    let b = egui::Button::new(RichText::new(t).size(15.0).strong().color(if on { Color32::from_gray(16) } else { DIM })).fill(if on { ACCENT } else { Color32::from_gray(56) });
    ui.add_enabled_ui(on, |ui| ui.add_sized([ui.available_width(), 36.0], b)).inner.clicked()
}
/// Number with a fixed number of decimals
/// Outlines charts in the photo shown at `r`, with name and purpose. Small photos get the outline only.
fn mark_charts(ui: &Ui, r: egui::Rect, c: &Correction, which: &[(u32, &str)]) {
    let (p, small) = (ui.painter_at(r), r.height() < 250.0);
    for &(serial, what) in which {
        let Some((_, q)) = c.frames.iter().find(|f| f.0 == serial) else { continue };
        let v = q.map(|a| r.min + r.size() * egui::vec2(a[0] as f32, a[1] as f32));
        // a little wider than the chart: the camera removes lens distortion from its preview, the corners come from the RAW data
        let mid = v.iter().fold(egui::Vec2::ZERO, |s, a| s + a.to_vec2()) / 4.0;
        let v = v.map(|a| (mid + (a.to_vec2() - mid) * 1.12).to_pos2());
        let all = egui::Rect::from_points(&v);
        for (w, col) in [(if small { 3.0f32 } else { 5.0 }, Color32::from_black_alpha(170)), (if small { 1.5 } else { 2.5 }, ACCENT)] {
            p.add(egui::Shape::closed_line(v.to_vec(), egui::Stroke::new(w, col)));
        }
        if small {
            continue;
        }
        let g = p.layout_no_wrap(format!("{}  ·  {what}", chart_title(serial)), font(13.0), Color32::WHITE);
        let size = g.size() + egui::vec2(12.0, 6.0);
        let at = egui::pos2(all.left(), (all.top() - size.y - 4.0).max(r.top()));
        p.rect_filled(egui::Rect::from_min_size(at, size), 4.0, Color32::from_black_alpha(190));
        p.galley(at + egui::vec2(6.0, 3.0), g, Color32::WHITE);
    }
}
fn chart_title(serial: u32) -> String {
    if serial == chart::PASSPORT { "ColorChecker".into() } else { label(serial) }
}
fn num(v: f64, n: usize) -> String {
    format!("{v:.n$}")
}
fn signed(v: f64) -> String {
    format!("{:+.1}", (v - 1.0) * 100.0).replace("+0.0", "0.0").replace("-0.0", "0.0").replace('-', "−")
}
const UV: egui::Rect = egui::Rect { min: egui::pos2(0.0, 0.0), max: egui::pos2(1.0, 1.0) };
/// Largest centered rectangle with the aspect ratio of `size`
fn fitted(size: egui::Vec2, r: egui::Rect) -> egui::Rect {
    egui::Rect::from_center_size(r.center(), size * (r.width() / size.x).min(r.height() / size.y).max(0.0))
}
/// Camera time
fn clock(t: Option<i64>) -> String {
    t.map_or("–".into(), |t| format!("{:02}:{:02}:{:02}", t.rem_euclid(86400) / 3600, t.rem_euclid(3600) / 60, t.rem_euclid(60)))
}
fn pause(s: i64) -> String {
    match s / 60 {
        m if m < 60 => format!("{m} min"),
        m if m < 1440 => format!("{} h {:02}", m / 60, m % 60),
        m => format!("{} days", (m + 720) / 1440),
    }
}
/// Approximate color of the light, for display only
fn light_color(k: f64) -> Color32 {
    let t = k.clamp(1500.0, 15000.0) / 100.0;
    let c = |v: f64| v.clamp(0.0, 255.0) as u8;
    let r = if t <= 66.0 { 255.0 } else { 329.7 * (t - 60.0).powf(-0.1332) };
    let g = if t <= 66.0 { 99.47 * t.ln() - 161.12 } else { 288.12 * (t - 60.0).powf(-0.0755) };
    let b = if t >= 66.0 { 255.0 } else if t <= 19.0 { 0.0 } else { 138.52 * (t - 10.0).ln() - 305.04 };
    Color32::from_rgb(c(r), c(g), c(b))
}
/// Window icon: four color patches
fn icon() -> egui::IconData {
    let im = image::load_from_memory(include_bytes!("../assets/farbtreu.png")).expect("embedded icon").to_rgba8();
    egui::IconData { width: im.width(), height: im.height(), rgba: im.into_raw() }
}

// ---------- help ----------
/// Small info button with an explanation to open.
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
    ("Let the print cool down", "Wait a few minutes and do not touch the patches."),
    ("Place a neutral gray reference next to it", "A gray card or white balance card, right next to the chart, not on top of it."),
    ("Even daylight", "At a window without direct sun, room lights off. Both in the same light, without shadows or reflections."),
    ("Shoot RAW", "Straight from above. The chart fills about half the width of the frame, all corner markers are visible."),
    ("Expose carefully", "Neither the white patch nor the neutral gray reference may clip."),
];
/// Replaces items 2 and 5 when calibrating with a color chart
const SHOOT_COLORS: [(&str, &str); 2] = [
    ("Place a color chart next to it", "A ColorChecker or SpyderCheckr, right next to your chart, in the same plane. No gray card needed."),
    ("Expose carefully", "No patch may clip on either chart, yellow and white are the first to do so."),
];
/// Color charts: what, how good, why
const TARGETS: [(&str, &str, &str); 5] = [
    ("ColorChecker Passport, Classic, Mini", "Suitable", "24 patches, made since November 2014. Older ones were made to slightly different values."),
    ("ColorChecker Nano, XL, Mega", "Suitable", "The same 24 colors, size does not matter. But both charts must each fill at least one seventh of the photo width, which is difficult with the Mega."),
    ("SpyderCheckr 24, SpyderCheckr, SpyderCheckr Photo", "Suitable", "Of the two larger ones, the right half with columns E to H."),
    ("ColorChecker Digital SG", "Not suitable", "140 patches in a different layout, Farbtreu does not know it."),
    ("Old or faded charts", "Not suitable", "Colors fade with light and age, yellow often first. The error would go into your chart."),
];
const HELP_TARGET: &str = "All 24 patches of your print are measured against the purchased chart. This also covers the gray patches, so no neutral gray reference is needed.\n\nThat is more accurate than neutral gray alone, as long as the light is daylight and the purchased chart is in good condition. Hue and saturation are measured, the overall lightness stays as it was.";
/// Neutral references: what, how good, why
const WHITES: [(&str, &str, &str); 5] = [
    ("White balance or gray card", "Best", "Made for this purpose. The large white target of a ColorChecker Passport works too."),
    ("White PTFE thread seal tape", "Very good", "Plumber's tape. Reflects all colors almost equally. Fold it until nothing shows through, at least as wide as a patch."),
    ("White polystyrene foam", "Good", "A clean, unprinted piece of packaging or a new foam cup. Almost as neutral as PTFE."),
    ("White plastic, e.g. an earbud case", "Only if nothing else is there", "Looks neutral, but the tint is unknown: the white pigment swallows some violet, some plastics are tinted bluish and old ones turn yellow. Gloss adds reflections."),
    ("Copy paper, white fabric, tissues", "Avoid", "Often contain optical brighteners. They glow bluish in daylight, and the photos then turn out too yellow."),
];
const HELP_WHITE: &str = "It does not have to be bright white, but it must reflect red, green and blue equally. The eye cannot judge that, it adapts.\n\nTo test a candidate, photograph it next to a reference you trust, in daylight, and compare both with the eyedropper of your raw editor. Similar temperature and tint mean it is suitable.\n\nThe calibration carries over to every later photo with this chart, so the better reference is worth the effort.";
const HELP_LIST: &str = "Every print has its own number. It is printed on the chart and encoded in the markers. That is how Farbtreu finds the right calibration in every photo.\n\nFor normal use, one calibrated chart is enough. There are 125 numbers. “Delete …” below the selected chart frees its number again.";
const HELP_SYNC: &str = "Farbtreu backs up your library to the chosen folder, ideally in the cloud: charts with their calibration, calibration photos, camera profiles and the settings of this computer. This happens at start-up, after every calibration and after every transfer. Your other photos are not included.\n\nChoose the same folder on another computer and Farbtreu fetches charts, calibration photos and camera profiles from there. If two versions differ, the newer one wins. Nothing is deleted in the backup.\n\n“Move …” moves the folder with everything in it. If you moved it yourself, Farbtreu looks for it nearby and suggests what it finds.";
const HELP_PRINT: &str = "1. Choose the ICC profile for your printer and paper. You get it from the printer or paper manufacturer.\n2. Under “Compensate color cast using”, choose a calibrated chart. Its measured color cast is compensated in advance. For the first print, choose “no compensation”.\n3. Print at actual size, without color enhancement in the driver.\n\nThe chart then appears in the list automatically.\n\nPhoto lab: choose the ICC profile of the lab for your paper, RGB or CMYK, and save the PNG. It is in Adobe RGB with the profile embedded. The profile of the lab is only used to predict the print, so do not convert the file.";
const HELP_REF: &str = "The neutral gray reference is the yardstick: a surface that reflects all colors of light equally. Every chart is measured against it, not against another chart. That is why a chart may have a color cast of its own, as long as it is known.\n\nA gray card from the same printer is not suitable, it may have the same color cast. White PTFE thread seal tape, folded several times, works as a substitute.";
const HELP_CAL: &str = "Farbtreu compares every gray patch with the surface you clicked and stores the deviation. From then on it is removed in every photo, and you no longer need the neutral gray reference.\n\nWith “Color chart”, all 24 patches are measured against a ColorChecker or SpyderCheckr next to your chart instead. The previous calibration is kept in the charts folder as .json.bak.";
const FIELDS: [(&str, &str); 6] = [
    ("Rows A and B", "Everyday colors: skin, sky, foliage, blossoms, plus strong mixed colors. They show how the camera renders typical subjects."),
    ("Row C", "The primaries blue, green, red and their opposites yellow, magenta, cyan. Camera errors show most clearly in these strong colors."),
    ("Row D", "Six gray steps from white to black for neutral point, lightness and exposure."),
    ("Creative target in the Passport", "Slightly tinted gray patches: clicking one with the eyedropper makes the image deliberately warmer or cooler. Plus colorful patches and very light and very dark steps for visual checks. Farbtreu does not evaluate them."),
    ("White balance target", "Large neutral area for white balance in the camera or with the eyedropper."),
    ("18 % gray card", "Only in the Passport Photo 2. For setting the exposure, also neutral."),
];
const HELP_HAND: &str = "For photos without a chart. Click something with the eyedropper that is gray or white in reality: a gray card, concrete, paper. Or enter temperature and tint.\n\nIf only another photo from the same light shows something neutral, measure it there. Then select the other photos and choose “Use … again”.\n\nThis removes the color cast, but unlike a chart it does not correct single hues. As soon as a chart applies to the photo, the chart counts.";
const HELP_PICK: &str = "Only needed if you set the white balance yourself with the eyedropper. The patch has a small, known color cast, and this change compensates it. If you use the values from Farbtreu, there is nothing to do.";
const HELP_CHECK: &str = "The blue outline marks the patch with the smallest color cast. Click it with the white balance eyedropper in other programs. White 95 and gray 20 are ruled out, they are too bright and too dark.\n\nR and B show how far red and blue deviate from the neutral gray reference. One photo measures this to about 1 %.\n\nFarbtreu itself uses all gray patches with their measured values. No reprint is needed for that.";
const HELP_SCENES: &str = "Every colored bar is a scene: photos in the same light. A chart photo applies to the photos shortly before and after it. Between two charts the nearer one counts. Numbers in parentheses have no chart yet.\n\nPlace a divider: click the bar or a pause. A new scene starts to its right.\nMove a divider: drag the handle sideways.\nRemove a divider: drag the handle up.\n\nA scene without a chart, but the same light as next door? Click the scene and take over the chart on the right, or drag a chart photo onto it.\n\nSeveral charts in one scene? The one with the smallest ΔE is used, on the right you can choose another.\n\nKeys: 1 to 9 scene, 0 no correction, A all automatic, D divider before the selected photo, arrows to browse, Shift+arrows to extend, Ctrl+Z undo.";
const HELP_LIGHT: &str = "The chart photo of the scene at the top, the values side by side below.\n\nCamera WB is the white balance the camera chose. If it was set to auto, a big jump means different light. Small differences are normal, auto white balance varies with the subject.\n\nLight value is the brightness from aperture, shutter speed and ISO. One step is one stop.";
const HELP_FIT: &str = "Every photo gets the correction of the nearest chart photo, before or after it. If none is close enough in time, it stays uncorrected. You can also choose the chart by hand.\n\nΔE is the color distance between target and photo after correction: below 1 barely visible, from 3 clearly visible. The cross-check measures patches that were left out of the calculation.";
const HELP_STEPS: &str = "These steps are everything Farbtreu sets. Cropping is not touched, the RAW file is never changed.\n\nFinishing is a matter of taste, not a correction: per photo it pulls the brightest areas to white and the darkest to black, plus contrast and sharpness. The preview shows an approximation.\n\nThe values are suggestions: after import, white balance, profile and lens correction are set on the sliders, take effect immediately, also on export, and can be changed there.\n\nThey are stored in an XMP file next to the RAW file and in a camera profile. “Show file contents” displays both.";
const HELP_MATTE: &str = "The SELPHY prints semi-gloss or satin only from a memory card or USB flash drive, not over Wi-Fi.\n\n1. Insert the card into the printer.\n2. Setup → Print settings: Print Finish “Satin” or “Semi-gloss”, Image Optimize off, Borders “Borderless”. Brightness, Color Adjustment, Filter and Smooth Skin stay neutral.\n3. Print one sheet.\n\nThe printer forgets these settings when it is switched off. Calibrate this print by itself, its colors can differ from a glossy one.";
const HELP_MOVE: &str = "1. Transfer the photos.\n2. Restart your raw editor so that it knows the camera profile.\n3. In the import dialog, set the develop settings to “None”, otherwise the preset overwrites all values. Then import.\n\nAlready imported? Select the photos and choose “Read Metadata from Files”.\n\nRAW and XMP files must stay together.";

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        let (full, max, small, rect) = ctx.input(|i| { let v = i.viewport(); (v.fullscreen == Some(true), v.maximized == Some(true), v.minimized == Some(true), v.inner_rect) });
        let w = &mut self.set.window;
        if small || std::env::var_os("FARBTREU_SHOT").is_some() {
            // nothing to remember
        } else if self.restore > 0 {
            self.restore -= 1;
            match self.restore {
                26 if w.fullscreen => ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true)),
                // after full screen, the window counts as maximized although it is not
                26 => ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false)),
                22 if !w.fullscreen => ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true)),
                0..18 if if w.fullscreen { full } else { max && !full } => self.restore = 0,
                _ => {}
            }
            ctx.request_repaint();
        } else {
            w.fullscreen = full;
            if !full {
                w.maximized = max;
                if let (false, Some(r)) = (max, rect) {
                    w.size = r.size().into();
                }
            }
        }
        if self.setup.is_some() {
            self.setup_view(ctx);
            self.self_shot(ctx);
            return;
        }
        self.receive();
        if ctx.input(|i| i.key_pressed(egui::Key::F11)) {
            let on = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
            if on && self.set.window.maximized {
                self.set.window.fullscreen = false;
                self.restore = 30;
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!on));
        }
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
        egui::TopBottomPanel::top("header").show(ctx, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                for (t, n) in [(Tab::Photos, "Photos"), (Tab::Charts, "Charts"), (Tab::Help, "Help")] {
                    ui.selectable_value(&mut self.tab, t, RichText::new(n).size(15.0));
                }
            });
            ui.add_space(4.0);
        });
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| note(ui, if self.status.is_empty() { "Ready" } else { &self.status }));
        match self.tab {
            Tab::Photos => {
                egui::TopBottomPanel::top("flow").show(ctx, |ui| { ui.add_space(4.0); self.flow_bar(ui); ui.add_space(4.0) });
                if !self.correct {
                    self.assign_view(ctx);
                    self.auto_dialog(ctx);
                    self.self_shot(ctx);
                    return;
                }
                egui::SidePanel::left("list").default_width(300.0).show(ctx, |ui| { ui.add_space(6.0); self.photo_list(ui) });
                egui::SidePanel::right("correction").exact_width(336.0).show(ctx, |ui| self.side(ui));
                egui::CentralPanel::default().show(ctx, |ui| self.preview(ui));
            }
            Tab::Charts => {
                egui::SidePanel::left("charts").exact_width(250.0).show(ctx, |ui| { ui.add_space(6.0); self.chart_list(ui) });
                egui::CentralPanel::default().show(ctx, |ui| self.workshop(ui));
            }
            Tab::Help => {
                egui::SidePanel::left("chapters").exact_width(250.0).show(ctx, |ui| {
                    ui.add_space(8.0);
                    ui.heading("Guide");
                    ui.add_space(6.0);
                    for (i, (t, _)) in guide::GUIDE.iter().enumerate() {
                        if ui.selectable_label(false, *t).clicked() {
                            self.jump = Some(i);
                        }
                    }
                    ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| { ui.add_space(8.0); if ui.link(concat!("About Farbtreu ", env!("CARGO_PKG_VERSION"))).clicked() { self.jump = Some(guide::GUIDE.len() - 1); } });
                });
                egui::CentralPanel::default().show(ctx, |ui| self.help(ui));
            }
        }
        self.self_shot(ctx);
    }
    fn raw_input_hook(&mut self, _: &egui::Context, raw: &mut egui::RawInput) {
        if self.shot.as_ref().is_some_and(|s| s.1 > 60) && self.busy() == 0 && !self.loading && self.dropper != Some(true) {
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
    /// First start: where the library lives, and optionally a backup folder.
    fn setup_view(&mut self, ctx: &egui::Context) {
        let Some(s) = &mut self.setup else { return };
        let mut go = false;
        let pick = |d: &Path| {
            let near = d.ancestors().find(|p| p.is_dir());
            near.map_or_else(rfd::FileDialog::new, |n| rfd::FileDialog::new().set_directory(n)).pick_folder()
        };
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.add_space((ui.available_height() * 0.5 - 210.0).max(12.0));
            let side = ((ui.available_width() - 560.0) / 2.0).max(0.0);
            ui.horizontal(|ui| { ui.add_space(side); ui.vertical(|ui| {
                ui.set_max_width(560.0);
                ui.label(RichText::new("Welcome to Farbtreu").size(24.0).strong());
                ui.add_space(6.0);
                ui.add(egui::Label::new("Where should Farbtreu keep its library? It holds your charts, calibrations, calibration photos and settings. Your own photos stay where they are.").wrap());
                ui.add_space(14.0);
                card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new("Library folder").strong());
                    ui.add(egui::Label::new(s.library.display().to_string()).wrap());
                    if s.library.join("charts").is_dir() {
                        note(ui, "There is already a library here, it will be used.");
                    }
                    if ui.button("Choose folder …").clicked() {
                        if let Some(p) = pick(&s.library) {
                            s.library = chart::library_in(&p);
                        }
                    }
                });
                ui.add_space(8.0);
                card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new("Backup folder (optional)").strong());
                    match &s.backup {
                        Some(p) => { ui.add(egui::Label::new(p.display().to_string()).wrap()); }
                        None => { note(ui, "For example in your cloud storage. Choose the same folder on another computer to share your charts. You can also set this up later."); }
                    }
                    if ui.button("Choose backup folder …").clicked() {
                        if let Some(p) = pick(s.backup.as_deref().unwrap_or(&s.library)) {
                            s.backup = Some(chart::shared_dir(&p));
                        }
                    }
                });
                ui.add_space(14.0);
                go = primary(ui, true, "Get started");
                if !s.error.is_empty() {
                    ui.colored_label(WARN, &s.error);
                }
            }) });
        });
        if !go {
            return;
        }
        if s.backup.as_ref().is_some_and(|b| b.starts_with(&s.library)) {
            s.error = "The backup folder must not be inside the library folder.".into();
            return;
        }
        if let Err(e) = chart::set_home(&s.library) {
            s.error = format!("This folder cannot be used: {e}");
            return;
        }
        let (backup, open) = (s.backup.take(), s.open.take());
        let shot = self.shot.take();
        *self = App::start(self.ctx.clone(), open);
        self.shot = shot;
        self.tab = Tab::Charts;
        if let Some(b) = backup {
            self.use_sync(&b);
        }
    }
    fn help(&mut self, ui: &mut Ui) {
        let jump = self.jump.take();
        egui::ScrollArea::vertical().id_salt("help").auto_shrink(false).show(ui, |ui| {
            ui.set_max_width(760.0);
            for (i, (title, lines)) in guide::GUIDE.iter().enumerate() {
                ui.add_space(8.0);
                let h = card(ui, |ui| {
                    if i == guide::GUIDE.len() - 1 {
                        ui.add(egui::Image::new((self.logo.id(), egui::Vec2::splat(72.0))));
                        ui.add_space(4.0);
                    }
                    ui.label(RichText::new(*title).size(18.0).strong());
                    ui.add_space(4.0);
                    for l in *lines {
                        // number or bullet in a column of its own, so that wrapped lines align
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
            // space so that the last chapter can also jump to the top
            ui.add_space(ui.clip_rect().height() * 0.5);
        });
    }
    /// Development only: FARBTREU_SHOT=file.png saves an image of the window and quits.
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
        // FARBTREU_SHOP=1..4: show a workshop step, FARBTREU_SHOP_PHOTO: with this photo
        if let (40, Some(k)) = (n, std::env::var("FARBTREU_SHOP").ok()) {
            (self.tab, self.step) = (Tab::Charts, match k.as_str() { "1" => Step::Print, "2" => Step::Shoot, "3" => Step::Calibrate, _ => Step::Check });
            if let Some(n) = std::env::var("FARBTREU_SHOP_CHART").ok().and_then(|v| v.parse().ok()) {
                self.shop_chart = n;
            }
            if let Some(p) = std::env::var_os("FARBTREU_SHOP_PHOTO") {
                self.shop_open(p.into());
            }
            if std::env::var_os("FARBTREU_GAUGE").is_some() {
                self.gauge = Gauge::Colors;
            }
        }
        // FARBTREU_HELP=chapter shows the help
        if let (40, Some(k)) = (n, std::env::var("FARBTREU_HELP").ok().and_then(|v| v.parse().ok())) {
            (self.tab, self.jump) = (Tab::Help, Some(k));
        }
        if n == 40 && !self.paths.is_empty() {
            self.cur = Some(std::env::var("FARBTREU_NR").ok().and_then(|n| n.parse().ok()).unwrap_or(0));
            self.sel = HashSet::from([self.cur.unwrap_or(0)]);
            // FARBTREU_PHASE=2 shows the "Correction" step
            self.correct = std::env::var_os("FARBTREU_PHASE").is_some();
        }
        if n > 60 && !self.loading && !self.job.running && self.dropper != Some(true) && !self.shop_busy && !self.shot_sent && self.busy() == 0 && self.script.is_empty() {
            self.shot_sent = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
        }
    }
}

/// FARBTREU_KEYS="X;2;c:120,300;d:120,300,60,200;m:120,300": keys (S+ Shift, C+ Ctrl), click (s: with Shift), drag (h: without releasing), hover, for test runs with FARBTREU_SHOT.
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
/// Neutral gray surroundings, so that the interface does not influence color judgment.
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
    /// Runs only with its own FARBTREU_HOME, so that real calibrations are never touched.
    #[test]
    fn numbers_of_deleted_charts_stay_reserved() {
        assert_eq!(chart::next_serial(&[0, 2, 3, 5], &[1, 4]), 6);
        assert_eq!(chart::next_serial(&[], &[]), 1);
        let all: Vec<u32> = (1..=chart::MAX_SERIAL).collect();
        assert_eq!(chart::next_serial(&all[1..], &[1]), 1);
    }
    #[test]
    fn sync_keeps_the_newer_file_and_a_backup() {
        if std::env::var_os("FARBTREU_HOME").is_none() {
            return println!("skipped: FARBTREU_HOME is not set");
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
        assert!(chart::sync(&d.join("missing")).is_err());
        // move, also to a place with an existing folder, and find it again after someone else moved it
        let (old, x, y) = (chart::shared_dir(&d), d.join("x"), d.join("y"));
        std::fs::create_dir_all(x.join("Farbtreu Charts")).and_then(|()| std::fs::create_dir_all(&y)).unwrap();
        let a = chart::move_shared(&old, &x).unwrap();
        assert!(a == x.join("Farbtreu Charts") && a.join("FT-0030.json").exists() && !old.exists());
        assert!(chart::move_shared(&a, &x).is_err());
        let b = chart::move_shared(&a, &y).unwrap();
        assert!(b.join("FT-0030.json").exists() && !a.exists());
        // backup: the calibration photo goes there and comes back, settings only go there
        let raw = d.join("DSC_1.NEF");
        std::fs::write(&raw, b"raw").unwrap();
        chart::keep_photo(30, &raw).unwrap();
        std::fs::write(chart::home().join("scenes.json"), "{}").unwrap();
        assert_eq!(chart::sync(&b).unwrap(), (0, 1));
        let photo = chart::gauge_photo(30).unwrap();
        assert!(b.join("Calibration photos/FT-0030 DSC_1.NEF").exists() && std::fs::read_dir(b.join("Settings")).unwrap().count() == 1);
        std::fs::remove_file(&photo).unwrap();
        assert_eq!((chart::sync(&b).unwrap(), chart::gauge_photo(30)), ((1, 0), Some(photo.clone())));
        std::fs::remove_file(photo).unwrap();
        assert_eq!((chart::shared_dir(&b), chart::find_shared(&a)), (b.clone(), Some(b)));
        // deleted here: gone from the backup too, also when an older copy turns up again; a new chart with the number stays
        let far = chart::shared_dir(&y);
        chart::keep_photo(30, &raw).unwrap();
        chart::sync(&far).unwrap();
        let older = std::fs::read(far.join("FT-0030.json")).unwrap();
        chart::delete(30).unwrap();
        chart::sync(&far).unwrap();
        let photos = |d: &Path| std::fs::read_dir(d).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("FT-0030")).count();
        assert!(!p.exists() && !far.join("FT-0030.json").exists() && chart::gauge_photo(30).is_none() && photos(&far.join("Calibration photos")) == 0);
        assert!(photos(&chart::home().join("deleted")) >= 2 && photos(&far.join("Deleted charts")) >= 2);
        std::fs::write(&p, older).unwrap();
        std::fs::File::options().write(true).open(&p).unwrap().set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(3600)).unwrap();
        chart::sync(&far).unwrap();
        assert!(!p.exists() && !far.join("FT-0030.json").exists());
        std::thread::sleep(std::time::Duration::from_millis(50));
        c.name = "new".into();
        c.save().unwrap();
        chart::sync(&far).unwrap();
        assert!(p.exists() && far.join("FT-0030.json").exists() && chart::gauge_photo(30).is_none());
        for e in std::fs::read_dir(chart::home().join("deleted")).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("FT-0030")) {
            let _ = std::fs::remove_file(e.path());
        }
        let _ = (std::fs::remove_file(&p), std::fs::remove_file(p.with_extension("json.bak")), std::fs::remove_dir_all(&d));
    }
}
