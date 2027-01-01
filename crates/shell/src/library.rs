use crate::{
    frame::label,
    jobs::{Link, Msg},
};
use serde_json::Value;
use std::{
    fs,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

pub struct Entry {
    pub added: Option<std::time::SystemTime>,
    pub path: PathBuf,
    pub title: String,
    pub preview: Option<String>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Control {
    Settings,
    Pause,
    Mute,
    Change(usize),
    Choose(usize, usize),
    Music(bool),
    Reset,
    Show,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    pub volume: u8,
    pub muted: bool,
    pub speed: i32,
    pub fps: i32,
}
pub fn key(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/").to_ascii_lowercase()
}
pub struct Player {
    pub music: Option<PathBuf>,
    pub can_music: bool,
    pub fields: Vec<FieldOption>,

    pub path: PathBuf,
    pub title: String,
    pub options: Options,
    pub paused: bool,
    pub supports_speed: bool,
    pub supports_fps: bool,
}
use serde_json::json;
use std::io::{BufRead, Write};
use std::sync::mpsc::{channel, Sender};

const HASH: &str = "caba6ac305571621c2f1ac612ebb7ea0510f52b23709d2ad5f995189647605e4";
pub const DEFAULT_REPO: &str = "https://github.com/CactusInHawaii/smooth-plugins";
pub fn plugin_source(input: &str) -> Option<(String, String)> {
    let url = if input.trim().is_empty() { DEFAULT_REPO } else { input.trim().trim_end_matches('/') };
    let parts: Vec<_> = url.strip_prefix("https://github.com/")?.split('/').collect();
    let (owner, repo, tag) = match parts.as_slice() {
        [owner, repo] => (*owner, *repo, "frame-rust-v3.9.0-1"),
        [owner, repo, "releases", "tag", tag] => (*owner, *repo, *tag),
        _ => return None,
    };
    for part in [owner, repo, tag] {
        if part.is_empty() || matches!(part, "." | "..") || !part.bytes().all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c)) {
            return None;
        }
    }
    let base = format!("https://github.com/{owner}/{repo}/releases");
    Some((format!("{base}/tag/{tag}"), format!("{base}/download/{tag}/smooth-frame-plugin.exe")))
}
#[test]
fn github_plugin_urls() {
    assert_eq!(plugin_source(""), plugin_source(DEFAULT_REPO));
    assert_eq!(plugin_source("https://github.com/me/fork/releases/tag/v2").unwrap().1, "https://github.com/me/fork/releases/download/v2/smooth-frame-plugin.exe");
    for url in ["https://github.com.evil/a/b", "http://github.com/me/fork", "https://github.com/a/..", "https://github.com/me/fork?x"] {
        assert!(plugin_source(url).is_none());
    }
}
fn bridge_path() -> PathBuf {
    smooth_platform::util::data_dir().join("Bridge").join(HASH).join("frame-ui.exe")
}
pub fn bridge_present() -> bool {
    HASH.len() == 64 && bridge_path().is_file()
}
fn bridge_exe() -> Result<PathBuf, String> {
    let exe = bridge_path();
    if bridge_present() && fs::read(&exe).is_ok_and(|b| smooth_platform::util::sha256(&b) == HASH) {
        return Ok(exe);
    }
    Err(label("Установите плагин в настройках Smooth", "Install the plugin in Smooth settings", "Zainstaluj wtyczkę w ustawieniach Smooth").into())
}
pub fn install_bridge(source: &str) -> Result<(), String> {
    if HASH.len() != 64 {
        return Err("Missing plugin digest".into());
    }
    if bridge_exe().is_ok() {
        return Ok(());
    }
    let (_, url) = plugin_source(source).ok_or("Invalid GitHub URL")?;
    let bytes = smooth_platform::web::fetch(&url, 64 * 1024 * 1024, |_| {}).map_err(|e| e.to_string())?;
    if smooth_platform::util::sha256(&bytes) != HASH {
        return Err("Plugin SHA-256 mismatch".into());
    }
    let exe = bridge_path();
    let dir = exe.parent().unwrap();
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let stage = dir.join(format!("{}-{}.tmp", std::process::id(), smooth_platform::util::now()));
    let mut f = fs::File::create_new(&stage).map_err(|e| e.to_string())?;
    let result = f.write_all(&bytes).and_then(|_| {
        drop(f);
        fs::rename(&stage, &exe)
    });
    if let Err(e) = result {
        let _ = fs::remove_file(stage);
        return Err(e.to_string());
    }
    bridge_exe().map(|_| ())
}
fn run_bridge(root: PathBuf, rx: std::sync::mpsc::Receiver<Value>, id: u64, link: &Link) -> Result<(), String> {
    if crate::frame::version(&root) != Some(crate::frame::STABLE) {
        return Err(label("Для связи нужен Frame Rust 3.9.0", "Requires Frame Rust 3.9.0", "Wymagany Frame Rust 3.9.0").into());
    }
    let mut child = Command::new(bridge_exe()?)
        .args(["--smooth-bridge", "--minimized", "--no-resume"])
        .current_dir(&root)
        .env("SMOOTH_FRAME_TOOLS", root.join("bin/frame-tools.exe"))
        .creation_flags(0x08000000)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut stdin = child.stdin.take();
    let mut rx = Some(rx);
    let mut ready = false;
    for line in std::io::BufReader::new(child.stdout.take().unwrap()).lines().map_while(Result::ok) {
        let Some(s) = line.strip_prefix("SMOOTH ") else { continue };
        let Ok(v) = serde_json::from_str::<Value>(s) else { continue };
        if !ready {
            ready = true;
            let mut pipe = stdin.take().unwrap();
            let commands = rx.take().unwrap();
            smooth_platform::util::thread("frame commands", move || {
                for msg in commands {
                    if writeln!(pipe, "{msg}").is_err() {
                        break;
                    }
                }
            });
        }
        if let Some(err) = v["error"].as_str() {
            link.send(Msg::FrameError(id, err.to_string()));
            continue;
        }
        link.send(Msg::Playback(id, player_from(&v)));
    }
    let _ = child.wait();
    if !ready {
        return Err(label(
            "Если Frame Rust открыт, выйдите из него через трей и повторите выбор обоев.",
            "Exit Frame Rust from its tray and try again.",
            "Zamknij Frame Rust w zasobniku i spróbuj ponownie.",
        )
        .into());
    }
    Ok(())
}
fn player_from(v: &Value) -> Option<Player> {
    let path = PathBuf::from(v["path"].as_str()?);
    let project = json(&path.join("project.json")).unwrap_or_default();
    let ty = v["kind"].as_str().or(project["type"].as_str()).unwrap_or("video").to_ascii_lowercase();
    let title = v["title"].as_str().or(project["title"].as_str()).map(str::to_owned).unwrap_or_else(|| path.file_stem().unwrap_or_default().to_string_lossy().into_owned());
    let options = Options {
        volume: v["volume"].as_u64().unwrap_or(50).min(100) as u8,
        muted: v["muted"].as_bool().unwrap_or(false),
        fps: v["fps"].as_i64().unwrap_or(60) as i32,
        speed: (v["display"]["playback_speed"].as_f64().unwrap_or(1.) * 100.).round() as i32,
    };
    let cfg = json!({"kind":ty,"definitions":v["definitions"],"wallpaper_display":{"active":v["display"]},"wallpaper_properties":{"active":v["properties"]}});
    Some(Player {
        music: v["music"].as_str().map(PathBuf::from),
        can_music: v["canMusic"] == true,
        fields: field_options(&project, &cfg, "active"),
        path,
        title,
        options,
        paused: v["paused"].as_bool().unwrap_or(false),
        supports_speed: true,
        supports_fps: ty != "video",
    })
}
#[derive(Default)]
pub struct Library {
    pub expanded: std::collections::BTreeSet<usize>,
    tx: Option<Sender<Value>>,
    pub editing: bool,
    pub sounding: bool,
    pub entries: Vec<Entry>,
    pub status: String,
    pub scan_id: u64,
    pub request: u64,
    pub player: Option<Player>,
    pub settings: bool,
    pub preferences: bool,
    pub favorites_only: bool,
    pub draft: Option<Options>,
}
impl Library {
    fn connect(&mut self, root: &Path, link: &Link) {
        if self.tx.is_some() {
            return;
        }
        self.request += 1;
        let id = self.request;
        let (tx, rx) = channel();
        self.tx = Some(tx);
        let root = root.to_owned();
        let link = link.clone();
        smooth_platform::util::thread("frame manager", move || {
            let result = run_bridge(root, rx, id, &link);
            link.send(Msg::FrameClosed(id, result.err()));
        })
    }
    fn send(&self, msg: Value) -> Result<(), String> {
        self.tx.as_ref().ok_or("Frame Rust disconnected")?.send(msg).map_err(|e| e.to_string())
    }
    pub fn control(&mut self, action: Control, root: &Path, link: &Link) -> Result<(), String> {
        use Control::*;
        if action == Show {
            self.connect(root, link);
            return self.send(json!({"cmd":"show"}));
        }
        let Some(p) = self.player.as_mut() else { return Ok(()) };
        let d = self.draft.get_or_insert(p.options);
        match action {
            Settings => self.settings = !self.settings,
            Pause => return self.send(json!({"cmd":"pause"})),
            Mute => {
                p.options.muted = !p.options.muted;
                self.sounding = true
            }
            Music(pick) => {
                let cmd = json!({"cmd":if pick{"music"}else{"clearMusic"},"path":p.path});
                return self.send(cmd);
            }
            Choose(i, n) => {
                if let Some(field) = p.fields.get_mut(i) {
                    if let Some((_, value)) = field.choices.get(n) {
                        field.value = value.clone();
                        self.editing = true;
                    }
                }
            }
            Change(i) => {
                if let Some(field) = p.fields.get_mut(i) {
                    field.next();
                    self.editing = true
                }
            }
            Reset => {
                d.speed = 100;
                d.fps = 60;
                for f in &mut p.fields {
                    f.value = f.default.clone()
                }
                self.editing = true
            }
            Show => {}
        }
        self.flush()
    }
    pub fn flush(&mut self) -> Result<(), String> {
        let Some(p) = &self.player else { return Ok(()) };
        if std::mem::take(&mut self.sounding) {
            self.send(json!({"cmd":"sound","path":p.path,"volume":p.options.volume,"muted":p.options.muted}))?;
        }
        if std::mem::take(&mut self.editing) {
            let mut msg = json!({"cmd":"edit","path":p.path,"display":{},"properties":{}});
            let d = self.draft.unwrap_or(p.options);
            if d.fps != p.options.fps {
                msg["fps"] = d.fps.into()
            }
            if d.speed != p.options.speed {
                msg["display"]["playback_speed"] = json!(d.speed as f64 / 100.)
            }
            for f in &p.fields {
                if f.kind != "text" && f.value != f.applied {
                    msg[if f.group == 2 { "properties" } else { "display" }][&f.id] = f.value.clone()
                }
            }
            self.send(msg)?;
        }
        Ok(())
    }
    pub fn reset(&mut self) {
        self.tx = None;
        self.editing = false;
        self.sounding = false;
        self.request += 1;
        self.scan_id += 1;
        self.entries.clear();
        self.settings = false;
        self.preferences = false;
        self.draft = None;
        self.expanded.clear();
        self.player = None;
    }
    pub fn load(&mut self, root: Option<PathBuf>, link: &Link) {
        self.settings = false;
        self.preferences = false;
        self.scan_id += 1;
        let id = self.scan_id;
        self.entries.clear();
        let Some(root) = root else {
            self.status = label("Укажите папку Frame Rust в плагинах", "Choose Frame Rust in Plugins", "Wybierz Frame Rust we wtyczkach").into();
            return;
        };
        self.status = label("Загрузка…", "Loading…", "Wczytywanie…").into();
        let link = link.clone();
        smooth_platform::util::thread("frame library", move || link.send(Msg::Library(id, scan(&root))));
    }
    pub fn play(&mut self, path: &Path, root: &Path, link: &Link) -> Result<(), String> {
        if !self.entries.iter().any(|e| e.path == path) || entry(path.to_owned()).is_none() {
            return Err("Wallpaper unavailable".into());
        }
        self.flush()?;
        self.connect(root, link);
        self.send(json!({"cmd":"play","path":path}))
    }
}
fn tool(root: &Path) -> Command {
    let mut c = Command::new(root.join("bin/frame-tools.exe"));
    c.current_dir(root.join("bin")).creation_flags(0x08000000);
    c
}
fn json(p: &Path) -> Option<Value> {
    serde_json::from_slice(&fs::read(p).ok()?).ok()
}
fn entry(path: PathBuf) -> Option<Entry> {
    if !path.is_absolute() || !path.exists() {
        return None;
    }
    let mut title = path.file_stem()?.to_string_lossy().into_owned();
    let mut preview = None;
    if path.is_dir() {
        let project = json(&path.join("project.json"))?;
        if !matches!(project["type"].as_str()?.to_ascii_lowercase().as_str(), "video" | "scene" | "web" | "live2d") {
            return None;
        }
        if let Some(t) = project["title"].as_str().filter(|s| !s.trim().is_empty()) {
            title = t.to_owned()
        }
        if let Some(p) = project["preview"].as_str().filter(|s| !s.is_empty() && Path::new(s).components().all(|c| matches!(c, std::path::Component::Normal(_)))) {
            let file = path.join(p);
            if file.is_file() {
                preview = Some(file.to_string_lossy().into_owned())
            }
        }
    } else {
        match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "png" | "jpg" | "jpeg" | "bmp" | "gif" | "webp" => preview = Some(path.to_string_lossy().into_owned()),
            "mp4" | "webm" | "mkv" | "avi" | "mov" | "m4v" | "html" | "htm" | "pkg" => (),
            _ => return None,
        }
    }
    Some(Entry { added: path.metadata().ok().and_then(|m| m.created().ok()), path, title, preview })
}
fn scan(root: &Path) -> Result<Vec<Entry>, String> {
    let out = tool(root).arg("list-library").output().map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stdout);
    if !out.status.success() || !text.contains("Scanned roots (") {
        return Err("Frame Rust library unavailable".into());
    }
    let cfg = std::env::var_os("APPDATA").map(PathBuf::from).and_then(|d| json(&d.join("frame-rust/settings.json"))).unwrap_or_default();
    let mut paths = Vec::new();
    for dir in text.lines().take_while(|l| !l.starts_with("Wallpapers:")).filter_map(|l| l.strip_prefix("  - ")).map(PathBuf::from).filter(|p| p.is_absolute()) {
        if dir.join("project.json").is_file() {
            paths.push(dir);
            continue;
        }
        if let Ok(files) = fs::read_dir(dir) {
            paths.extend(files.flatten().map(|f| f.path()).filter(|p| p.is_dir()));
        }
    }
    paths.extend(cfg["imported_wallpapers"].as_array().into_iter().flatten().filter_map(Value::as_str).map(PathBuf::from));
    let mut seen: std::collections::HashSet<String> = cfg["hidden_wallpapers"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect();
    let mut items: Vec<_> = paths.into_iter().filter(|p| seen.insert(p.to_string_lossy().replace('\\', "/").to_ascii_lowercase())).filter_map(entry).collect();
    items.sort_by_cached_key(|e| e.title.to_lowercase());
    Ok(items)
}
#[test]
#[ignore]
fn installed_library() {
    let root = PathBuf::from(std::env::var_os("FRAME_TEST_ROOT").unwrap());
    let list = scan(&root).unwrap();
    println!("{} projects, {} previews", list.len(), list.iter().filter(|e| e.preview.is_some()).count());
    assert!(!list.is_empty());
    assert!(entry(root.join("frame-rust.exe")).is_none());
}

#[test]
fn frame_snapshot() {
    let p = player_from(&json!({"path":"demo","fps":30,"volume":22,"display":{"playback_speed":1.5}})).unwrap();
    assert_eq!(p.options.speed, 150);
    assert_eq!(p.options.volume, 22);
    assert!(player_from(&json!({"path":null})).is_none());
}
#[derive(Clone)]
pub struct FieldOption {
    pub kind: String,
    pub id: String,
    pub title: String,
    pub group: usize,
    pub value: Value,
    default: Value,
    applied: Value,
    pub range: Option<(f64, f64, f64)>,
    pub choices: Vec<(String, Value)>,
}
impl FieldOption {
    pub fn is_input(&self) -> bool {
        self.group == 2 && !matches!(self.kind.as_str(), "text" | "color" | "bool") && self.range.is_none() && self.choices.is_empty()
    }
    pub fn height(&self) -> f32 {
        if self.kind == "text" {
            32.
        } else if self.kind == "color" {
            106.
        } else if self.is_input() || (self.group == 2 && !self.choices.is_empty()) {
            62.
        } else {
            48.
        }
    }
    pub fn rgb(&self) -> [f32; 3] {
        let mut rgb = [1.; 3];
        for (c, x) in rgb.iter_mut().zip(self.value.as_str().unwrap_or("").split_whitespace()) {
            *c = x.parse::<f32>().unwrap_or(1.).clamp(0., 1.);
        }
        rgb
    }
    pub fn channel(&mut self, n: usize, v: f32) {
        let mut rgb = self.rgb();
        rgb[n] = v.clamp(0., 1.);
        let [r, g, b] = rgb;
        self.value = format!("{r:.6} {g:.6} {b:.6}").into();
    }
    fn next(&mut self) {
        if let Some(b) = self.value.as_bool() {
            self.value = Value::Bool(!b)
        } else if !self.choices.is_empty() {
            let n = self.choices.iter().position(|(_, v)| v == &self.value).map_or(0, |i| (i + 1) % self.choices.len());
            self.value = self.choices[n].1.clone();
        }
    }
    pub fn slide(&mut self, v: f32) {
        if let Some((lo, hi, step)) = self.range {
            let n = (lo + ((hi - lo) * v.clamp(0., 1.) as f64 / step).round() * step).clamp(lo, hi);
            self.value = serde_json::json!((n * 10000.).round() / 10000.)
        }
    }
}
fn field_options(project: &Value, cfg: &Value, k: &str) -> Vec<FieldOption> {
    let mut out = vec![];
    let mut add = |id: &str, title: &str, group: usize, default: Value, range: Option<(f64, f64, f64)>, choices: Vec<(String, Value)>| {
        let section = if group == 2 { "wallpaper_properties" } else { "wallpaper_display" };
        let fits = |v: &Value| {
            if let Some((lo, hi, _)) = range {
                v.as_f64().is_some_and(|x| x >= lo && x <= hi)
            } else if default.is_boolean() {
                v.is_boolean()
            } else {
                choices.iter().any(|(_, x)| x == v)
            }
        };
        let value = [&cfg[section][k][id]].into_iter().find(|v| fits(v)).cloned().unwrap_or_else(|| default.clone());
        out.push(FieldOption { kind: String::new(), id: id.into(), title: title.into(), group, applied: value.clone(), value, default, range, choices });
    };
    add(
        "alignment",
        label("Расположение", "Alignment", "Układ"),
        0,
        "cover".into(),
        None,
        vec![
            (label("Заполнить", "Cover", "Wypełnij").into(), "cover".into()),
            (label("Вписать", "Fit", "Dopasuj").into(), "contain".into()),
            (label("Растянуть", "Stretch", "Rozciągnij").into(), "stretch".into()),
            (label("По центру", "Center", "Środek").into(), "center".into()),
        ],
    );
    for (id, name, group, def, min, max, step) in [
        ("zoom", label("Масштаб", "Zoom", "Skala"), 0, 1., 1., 3., 0.05),
        ("position_x", label("По горизонтали", "Horizontal", "Poziomo"), 0, 0.5, 0., 1., 0.01),
        ("position_y", label("По вертикали", "Vertical", "Pionowo"), 0, 0.5, 0., 1., 0.01),
        ("brightness", label("Яркость", "Brightness", "Jasność"), 1, 1., 0., 2., 0.01),
        ("contrast", label("Контраст", "Contrast", "Kontrast"), 1, 1., 0., 2., 0.01),
        ("saturation", label("Насыщенность", "Saturation", "Nasycenie"), 1, 1., 0., 2., 0.01),
        ("hue", label("Оттенок", "Hue", "Odcień"), 1, 0., -180., 180., 1.),
        ("gamma", label("Гамма", "Gamma", "Gamma"), 1, 1., 0.25, 2.5, 0.01),
    ] {
        add(id, name, group, serde_json::json!(def), Some((min, max, step)), vec![]);
    }
    add("flip_x", label("Отразить по горизонтали", "Flip horizontal", "Odbij poziomo"), 0, false.into(), None, vec![]);
    add("flip_y", label("Отразить по вертикали", "Flip vertical", "Odbij pionowo"), 0, false.into(), None, vec![]);
    if cfg["kind"] == "video" {
        let mut modes = vec![(label("По кругу", "Loop", "W pętli").into(), Value::Null), (label("Один раз", "Once", "Raz").into(), json!(0))];
        let saved = cfg["wallpaper_display"][k]["stop_after"].as_u64();
        for n in [5, 10, 30, 60].into_iter().chain(saved).filter(|n| *n > 0) {
            if !modes.iter().any(|(_, v)| v == &json!(n)) {
                modes.push((format!("{n} {}", label("с", "s", "s")), json!(n)));
            }
        }
        add("stop_after", label("Повтор", "Repeat", "Powtarzanie"), 3, Value::Null, None, modes);
    }
    let raw;
    let defs = if let Some(items) = cfg["definitions"].as_array() {
        items
    } else {
        raw = project["general"]["properties"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(key, p)| {
                let mut item = p.clone();
                if !item.is_object() {
                    return Value::Null;
                }
                item["key"] = json!(key);
                item["label"] = p["text"].clone();
                item["propType"] = p["type"].clone();
                item["defaultValue"] = p["value"].clone();
                item
            })
            .collect::<Vec<_>>();
        &raw
    };
    for p in defs {
        let Some(id) = p["key"].as_str() else { continue };
        let kind = p["propType"].as_str().unwrap_or("textinput").to_lowercase();
        let title = p["label"].as_str().filter(|s| !s.trim().is_empty() && !s.contains('<')).unwrap_or(id);
        let default = p["defaultValue"].clone();
        let saved = &cfg["wallpaper_properties"][k][id];
        let value = if saved.is_null() { default.clone() } else { saved.clone() };
        let mut range = None;
        let mut choices = vec![];
        if kind == "slider" {
            let lo = p["min"].as_f64().unwrap_or(0.);
            let hi = p["max"].as_f64().unwrap_or(100.);
            if hi > lo {
                range = Some((lo, hi, p["step"].as_f64().filter(|x| *x > 0.).unwrap_or(1.)))
            }
        } else if kind == "combo" {
            choices = p["options"].as_array().into_iter().flatten().map(|o| (o["label"].as_str().unwrap_or("…").into(), o["value"].clone())).collect();
        }
        out.push(FieldOption { kind, id: id.into(), title: title.into(), group: 2, default, applied: value.clone(), value, range, choices });
    }
    out
}

#[test]
fn editor_respects_author_ranges_and_choices() {
    let project = serde_json::json!({"general":{"properties":{
    "snow":{"type":"bool","value":true},
    "amount":{"type":"slider","value":10,"min":5,"max":25,"step":5},
    "mode":{"type":"combo","value":0,"options":[{"label":"A","value":0},{"label":"B","value":1}]}
    }}});
    let mut fields = field_options(&project, &serde_json::json!({}), "test-widget-no-path");
    let amount = fields.iter_mut().find(|f| f.id == "amount").unwrap();
    amount.slide(0.51);
    assert_eq!(amount.value.as_f64(), Some(15.));
    amount.slide(2.);
    assert_eq!(amount.value.as_f64(), Some(25.));
    let snow = fields.iter_mut().find(|f| f.id == "snow").unwrap();
    snow.next();
    assert_eq!(snow.value, false);
    let mode = fields.iter_mut().find(|f| f.id == "mode").unwrap();
    mode.next();
    assert_eq!(mode.value, 1);
}

#[test]
fn commands_follow_the_active_project() {
    let (tx, rx) = channel();
    let mut lib = Library { tx: Some(tx), player: player_from(&json!({"path":"forest","fps":60,"display":{"playback_speed":1.0,"brightness":1.0}})), ..Default::default() };
    let p = lib.player.as_mut().unwrap();
    p.fields.iter_mut().find(|f| f.id == "brightness").unwrap().slide(0.75);
    p.options.volume = 27;
    lib.sounding = true;
    lib.editing = true;
    lib.flush().unwrap();
    let sound = rx.try_recv().unwrap();
    assert_eq!(sound["volume"], 27);
    let edit = rx.try_recv().unwrap();
    assert_eq!(edit["path"], "forest");
    assert_eq!(edit["display"], json!({"brightness":1.5}));
    lib.flush().unwrap();
    assert!(rx.try_recv().is_err());
    lib.reset();
    assert!(lib.player.is_none() && lib.tx.is_none());
}

#[test]
fn frame_inspector_round_trip() {
    let mut p = player_from(&json!({"path":"demo","kind":"Video","display":{"stop_after":30},"definitions":[
        {"key":"heading","propType":"text","label":"Sky"},
        {"key":"sky","propType":"color","label":"Color","defaultValue":"1 1 1"},
        {"key":"message","propType":"textinput","label":"Caption","defaultValue":"original"},
        {"key":"style","propType":"combo","label":"Mode","defaultValue":0,"options":[{"label":"A","value":0},{"label":"B","value":1}]}
    ],"properties":{"sky":"0.5 0 1","message":"saved"}}))
    .unwrap();
    let stop = p.fields.iter_mut().find(|f| f.id == "stop_after").unwrap();
    assert_eq!(stop.value, 30);
    stop.value = stop.choices[0].1.clone();
    let mut props = p.fields.iter_mut().filter(|f| f.group == 2);
    assert_eq!(props.next().unwrap().kind, "text");
    let sky = props.next().unwrap();
    assert_eq!(sky.rgb(), [0.5, 0., 1.]);
    sky.channel(1, 0.75);
    let text = props.next().unwrap();
    assert!(text.is_input());
    assert_eq!(text.value, "saved");
    text.value = "new".into();
    props.next().unwrap().next();
    let (tx, rx) = channel();
    let mut lib = Library { tx: Some(tx), player: Some(p), editing: true, ..Default::default() };
    lib.flush().unwrap();
    let edit = rx.try_recv().unwrap();
    assert_eq!(edit["display"], json!({"stop_after":null}));
    assert_eq!(edit["properties"], json!({"sky":"0.500000 0.750000 1.000000","message":"new","style":1}));
}

#[cfg(test)]
pub(crate) fn test_player(definitions: Vec<Value>) -> Player {
    player_from(&json!({"path":"demo","kind":"Video","definitions":definitions})).unwrap()
}
