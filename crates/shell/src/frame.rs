use crate::jobs::{Link, Msg};
use smooth_core::{release::Version, store};
use smooth_platform::{util, web};
use std::{
    fs,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
};

pub fn label(ru: &'static str, en: &'static str, pl: &'static str) -> &'static str {
    match smooth_core::i18n::language_code() {
        "ru" => ru,
        "pl" => pl,
        _ => en,
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    InstallBridge,
    Choose,
    Details,
    Expand,
    Ask(Version, bool),
    Cancel,
    Confirm,
    Catalog,
    Toggle,
    Updates,
    Check,
    Auto,
}
pub enum Event {
    Bridge(Result<(), String>),
    Progress(usize),
    Done(Action, Result<Option<PathBuf>, String>),
    Checked(Action, Result<Version, String>),
}
#[derive(Clone, Debug)]
pub struct Plugin {
    pub source: String,
    pub ready: bool,
    pub enabled: bool,
    pub updates: bool,
    pub busy: bool,
    pub path: Option<PathBuf>,
    pub message: Option<String>,
    pub version: Option<Version>,
    pub newer: Option<Version>,
    pub details: bool,
    pub expanded: bool,
    pub pending: Option<(Version, bool)>,
    pub latest: Option<Version>,
    pub checked: Option<i64>,
    pub copies: Vec<Version>,
    previous: Option<Version>,
}
fn root() -> PathBuf {
    util::data_dir().join("Modules").join("FrameRust")
}
fn valid(p: &Path) -> bool {
    p.join("frame-rust.exe").is_file() && p.join("bin/libmpv-2.dll").is_file()
}
pub fn version(p: &Path) -> Option<Version> {
    use windows::{
        core::{w, HSTRING},
        Win32::Storage::FileSystem::*,
    };
    unsafe {
        let path = HSTRING::from(p.join("frame-rust.exe").as_os_str());
        let size = GetFileVersionInfoSizeW(&path, None);
        if size == 0 || size > 8388608 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(&path, None, size, data.as_mut_ptr().cast()).ok()?;
        let (mut ptr, mut len) = (std::ptr::null_mut(), 0);
        if !VerQueryValueW(data.as_ptr().cast(), w!("\\"), &mut ptr, &mut len).as_bool() || ptr.is_null() || len < std::mem::size_of::<VS_FIXEDFILEINFO>() as u32 {
            return None;
        }
        let info = ptr.cast::<VS_FIXEDFILEINFO>().read_unaligned();
        let (a, b) = (info.dwFileVersionMS, info.dwFileVersionLS);
        Some(Version(a >> 16, a & 65535, b >> 16, b & 65535))
    }
}
// Compatibility is pinned by Smooth, never inferred from the upstream latest tag.
pub const STABLE: Version = Version(3, 9, 0, 0);
fn managed(v: Version) -> PathBuf {
    root().join(v.to_string())
}
fn installed(v: Version) -> bool {
    let p = managed(v);
    valid(&p) && p.join("bin/frame-tools.exe").is_file() && version(&p) == Some(v)
}
fn check_files(dir: &Path) -> Result<(), String> {
    use std::os::windows::fs::OpenOptionsExt;
    for (base, allowed) in [(dir.to_owned(), &["frame-rust.exe", "LICENSE", "THIRD_PARTY_NOTICES.txt"][..]), (dir.join("bin"), &["frame-tools.exe", "libmpv-2.dll"][..])] {
        for item in fs::read_dir(&base).map_err(|e| e.to_string())? {
            let item = item.map_err(|e| e.to_string())?;
            let kind = item.file_type().map_err(|e| e.to_string())?;
            if base == dir && item.file_name() == "bin" && kind.is_dir() {
                continue;
            }
            if !kind.is_file() || !allowed.contains(&item.file_name().to_str().unwrap_or("")) {
                return Err(label("В папке есть другие файлы. Удаление отменено.", "Unexpected files. Removal cancelled.", "Dodatkowe pliki. Anulowano.").into());
            }
            fs::OpenOptions::new()
                .read(true)
                .access_mode(0x10000)
                .share_mode(0)
                .open(item.path())
                .map_err(|_| label("Закройте Frame Rust и повторите попытку.", "Close Frame Rust and try again.", "Zamknij Frame Rust i spróbuj ponownie.").to_string())?;
        }
    }
    Ok(())
}
fn remove(v: Version) -> Result<(), String> {
    use std::os::windows::fs::MetadataExt;
    let dir = managed(v);
    for p in [root(), dir.clone(), dir.join("bin")] {
        if fs::symlink_metadata(p).map_err(|e| e.to_string())?.file_attributes() & 0x400 != 0 {
            return Err("Frame Rust: linked directory".into());
        }
    }
    if !installed(v) {
        return Err("Frame Rust: invalid installation".into());
    }
    check_files(&dir)?;
    let trash = root().join(format!(".remove-{}-{}", std::process::id(), util::now()));
    fs::rename(&dir, &trash).map_err(|e| e.to_string())?;
    if let Err(e) = fs::remove_dir_all(&trash) {
        let _ = fs::rename(&trash, dir);
        return Err(e.to_string());
    }
    Ok(())
}
impl Plugin {
    pub fn active(&self, v: Version) -> bool {
        self.path.as_ref() == Some(&managed(v))
    }
    pub fn versions(&self) -> Vec<Version> {
        let mut out = vec![STABLE];
        for v in self.latest.iter().chain(self.copies.iter()) {
            if !out.contains(v) {
                out.push(*v)
            }
        }
        out
    }
    pub fn load() -> Self {
        let v: serde_json::Value = store::load(&crate::app::file("frame-rust.json"));
        let path = v["path"].as_str().map(PathBuf::from).filter(|p| p.is_absolute() && valid(p)).or_else(|| {
            let mut dirs = vec![root()];
            for key in ["ProgramFiles", "LOCALAPPDATA"] {
                if let Some(base) = std::env::var_os(key) {
                    dirs.push(PathBuf::from(&base).join("Frame Rust"));
                    dirs.push(PathBuf::from(base).join("Programs/Frame Rust"));
                }
            }
            dirs.into_iter().find(|p| valid(p))
        });
        let mut copies: Vec<_> = v["copies"].as_array().into_iter().flatten().filter_map(|s| Version::parse(s.as_str()?)).filter(|&x| installed(x)).collect();
        let current = path.as_deref().and_then(version);
        if let Some(x) = current.filter(|&x| v.get("copies").is_none() && path.as_ref() == Some(&managed(x)) && installed(x) && !copies.contains(&x)) {
            copies.push(x)
        }
        let previous = v["verified"].as_str().and_then(Version::parse).or_else(|| copies.contains(&Version(3, 9, 0, 0)).then_some(Version(3, 9, 0, 0)));
        Self {
            ready: crate::library::bridge_present(),
            source: v["source"].as_str().unwrap_or_default().into(),
            enabled: v["enabled"].as_bool().unwrap_or(true),
            updates: v["updates"].as_bool().unwrap_or(true),
            busy: false,
            version: path.as_deref().and_then(version),
            path,
            message: None,
            newer: None,
            details: false,
            expanded: false,
            pending: None,
            latest: None,
            checked: None,
            copies,
            previous,
        }
    }
    pub fn save(&mut self) {
        let data = serde_json::json!({"source":self.source,"path":self.path,"enabled":self.enabled,"updates":self.updates,"verified":self.previous.map(|x|x.to_string()),"copies":self.copies.iter().map(ToString::to_string).collect::<Vec<_>>()});
        if let Err(e) = store::save(&crate::app::file("frame-rust.json"), &data) {
            self.message = Some(e.to_string());
        }
    }
    pub fn start(&mut self, mut a: Action, link: &Link) {
        use Action::*;
        if a == Details {
            self.details = self.enabled && !self.details;
            self.expanded = false;
            self.pending = None;
            return;
        }
        if self.busy && !matches!(a, Updates) {
            return;
        }
        match a {
            Toggle => {
                self.enabled = !self.enabled;
                self.details = false;
                self.pending = None;
                self.save();
                return;
            }
            Updates => {
                self.updates = !self.updates;
                self.save();
                return;
            }
            Expand => {
                self.expanded = !self.expanded;
                self.pending = None;
                if !self.expanded || self.latest.is_some() {
                    return;
                }
                a = Catalog
            }
            Ask(v, delete) => {
                self.pending = Some((v, delete));
                return;
            }
            Cancel => {
                self.pending = None;
                return;
            }
            Confirm => {
                let Some((v, delete)) = self.pending.take() else { return };
                if delete {
                    if !self.copies.contains(&v) {
                        return;
                    }
                    self.message = remove(v).err();
                    if self.message.is_none() {
                        self.copies.retain(|&x| x != v);
                        if self.active(v) {
                            self.path = None;
                            self.version = None;
                            self.newer = None
                        }
                        self.save()
                    }
                    return;
                }
                a = Ask(v, false);
            }
            Auto if !self.enabled || !self.updates || self.path.is_none() => return,
            _ => {}
        }
        self.pending = None;
        self.busy = true;
        self.message = Some(
            match a {
                InstallBridge => label("Установка плагина…", "Installing plugin…", "Instalacja wtyczki…"),
                Choose => label("Выберите папку", "Choose folder", "Wybierz folder"),
                Ask(..) => label("Подключение…", "Connecting…", "Łączenie…"),
                _ => label("Проверка версии…", "Checking version…", "Sprawdzanie wersji…"),
            }
            .into(),
        );
        let source = self.source.clone();
        let link = link.clone();
        util::thread("frame-plugin", move || {
            let event = match a {
                InstallBridge => Event::Bridge(crate::library::install_bridge(&source)),
                Choose => Event::Done(a, choose()),
                Ask(v, false) => Event::Done(a, install(&link, v).map(Some)),
                Catalog => Event::Checked(a, latest().map(|r| r.version)),
                _ => Event::Checked(a, release(STABLE).map(|r| r.version)),
            };
            link.send(Msg::Frame(event));
        });
    }
    pub fn receive(&mut self, e: Event) -> Option<String> {
        self.busy = matches!(e, Event::Progress(_));
        self.message = None;
        match e {
            Event::Bridge(Err(e)) => self.message = Some(e),
            Event::Bridge(Ok(())) => {
                self.ready = true;
                if self.path.is_none() {
                    self.pending = Some((STABLE, false));
                    self.details = true;
                    return Some(label("Плагин установлен. Скачать Frame Rust?", "Plugin installed. Download Frame Rust?", "Wtyczka zainstalowana. Pobrać Frame Rust?").into());
                }
            }
            Event::Progress(n) => self.message = Some(format!("Frame Rust · {n}%")),
            Event::Done(_, Err(s)) | Event::Checked(_, Err(s)) => self.message = Some(s),
            Event::Done(_, Ok(None)) => {}
            Event::Done(action, Ok(Some(p))) => {
                self.version = version(&p);
                self.path = Some(p);
                self.newer = None;
                self.checked = None;
                let mut cleanup = None;
                if let Action::Ask(v, false) = action {
                    if !self.copies.contains(&v) {
                        self.copies.push(v)
                    }
                    if v == STABLE {
                        cleanup = self.previous.filter(|old| *old < v && self.copies.contains(old));
                        self.previous = Some(v)
                    }
                }
                self.save();
                if self.message.is_none() {
                    if let Some(old) = cleanup {
                        match remove(old) {
                            Ok(()) => {
                                self.copies.retain(|&x| x != old);
                                self.save()
                            }
                            Err(e) => self.message = Some(e),
                        }
                    }
                }
            }
            Event::Checked(Action::Catalog, Ok(v)) => self.latest = Some(v),
            Event::Checked(action, Ok(v)) => {
                self.checked = Some(util::local_now());
                self.newer = self.version.filter(|old| v > *old).map(|_| v);
                if self.newer.is_some() && action == Action::Auto && self.enabled && self.updates {
                    return Some(format!("{} {v}", label("Доступна проверенная версия", "Verified version available", "Dostępna sprawdzona wersja")));
                }
            }
        }
        None
    }
}
fn choose() -> Result<Option<PathBuf>, String> {
    use windows::Win32::{Foundation::ERROR_CANCELLED, System::Com::*, UI::Shell::*};
    let select = || unsafe {
        CoUninitialize();
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL)?;
        d.SetOptions(d.GetOptions()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST)?;
        d.Show(None)?;
        Ok::<_, windows::core::Error>(PathBuf::from(util::take(d.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?)))
    };
    match select() {
        Ok(p) if valid(&p) => Ok(Some(p)),
        Ok(_) => Err(label("Не найдены frame-rust.exe или bin/libmpv-2.dll", "Missing frame-rust.exe or bin/libmpv-2.dll", "Brak frame-rust.exe lub bin/libmpv-2.dll").into()),
        Err(e) if e.code() == ERROR_CANCELLED.to_hresult() => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}
const LIMIT: usize = 256 << 20;
struct Release {
    version: Version,
    url: String,
    size: usize,
    hash: String,
}
fn latest() -> Result<Release, String> {
    let s = web::get("https://api.github.com/repos/aliumutidiz/frame-rust/releases/latest").map_err(|e| e.to_string())?;
    parse(&s).ok_or_else(|| label("Не найден проверяемый ZIP", "No verifiable ZIP found", "Brak poprawnego ZIP").into())
}
fn parse(s: &str) -> Option<Release> {
    let v: serde_json::Value = serde_json::from_str(s).ok()?;
    let version = Version::parse(v["tag_name"].as_str()?)?;
    let name = format!("frame-rust-v{version}-win64-portable.zip");
    let asset = v["assets"].as_array()?.iter().find(|a| a["name"] == name)?;
    let url = format!("https://github.com/aliumutidiz/frame-rust/releases/download/v{version}/{name}");
    let size = usize::try_from(asset["size"].as_u64()?).ok()?;
    let hash = asset["digest"].as_str()?.strip_prefix("sha256:")?;
    if asset["browser_download_url"] != url || !(1..=LIMIT).contains(&size) || hash.len() != 64 || !hash.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    Some(Release { version, url, size, hash: hash.to_lowercase() })
}
fn release(v: Version) -> Result<Release, String> {
    let body = web::get(&format!("https://api.github.com/repos/aliumutidiz/frame-rust/releases/tags/v{v}")).map_err(|e| e.to_string())?;
    parse(&body).filter(|r| r.version == v).ok_or_else(|| "Frame Rust: ZIP unavailable".into())
}
fn install(link: &Link, v: Version) -> Result<PathBuf, String> {
    if installed(v) {
        return Ok(managed(v));
    }
    let r = release(v)?;
    let base = root();
    let dest = base.join(r.version.to_string());

    if dest.exists() {
        return Err(label("Проверьте папку установленной версии", "Check existing installation", "Sprawdź instalację").into());
    }
    let mut last = 0;
    let bytes = web::fetch(&r.url, r.size, |n| {
        let percent = (n * 100 / r.size).min(100);
        if percent >= last + 2 {
            last = percent;
            link.send(Msg::Frame(Event::Progress(percent)));
        }
    })
    .map_err(|e| e.to_string())?;
    unpack(&base, &r, &bytes).map_err(|e| e.to_string())
}
fn unpack(base: &Path, r: &Release, bytes: &[u8]) -> std::io::Result<PathBuf> {
    use std::io::Error;
    if bytes.len() != r.size || util::sha256(bytes) != r.hash {
        return Err(Error::other("Frame Rust: SHA-256 mismatch"));
    }
    fs::create_dir_all(base)?;
    let stage = base.join(format!(".tmp-{}-{}", std::process::id(), util::now()));
    fs::create_dir(&stage)?;
    let result = (|| {
        fs::write(stage.join("frame.zip"), bytes)?;
        let out = stage.join("engine");
        let ps = PathBuf::from(std::env::var_os("SystemRoot").ok_or_else(|| Error::other("SystemRoot"))?).join("System32/WindowsPowerShell/v1.0/powershell.exe");
        let status=Command::new(ps).creation_flags(0x08000000).current_dir(&stage)
            .args(["-NoProfile","-NonInteractive","-Command",r#"$ErrorActionPreference='Stop'; Add-Type -AssemblyName System.IO.Compression.FileSystem; [IO.Compression.ZipFile]::ExtractToDirectory((Join-Path $PWD 'frame.zip'),(Join-Path $PWD 'engine'))"#]).status()?;
        if !status.success() || !valid(&out) || !out.join("bin/frame-tools.exe").is_file() || version(&out) != Some(r.version) {
            return Err(Error::other("Frame Rust: invalid installation"));
        }
        let dest = base.join(r.version.to_string());
        fs::rename(out, &dest)?;
        Ok(dest)
    })();
    let _ = fs::remove_dir_all(stage);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_official_zip_with_digest() {
        let data = serde_json::json!({"tag_name":"v3.9.0","assets":[{
            "name":"frame-rust-v3.9.0-win64-portable.zip","size":58091101,
            "browser_download_url":"https://github.com/aliumutidiz/frame-rust/releases/download/v3.9.0/frame-rust-v3.9.0-win64-portable.zip",
            "digest":format!("sha256:{}","a".repeat(64))
        }]})
        .to_string();
        assert!(parse(&data).is_some());
        assert!(parse(&data.replace("github.com", "example.org")).is_none());
        assert!(parse(&data.replace("sha256:", "")).is_none());
        assert!(parse(&data.replace("58091101", "0")).is_none());
    }
    #[test]
    #[ignore = "requires official ZIP in FRAME_TEST_ZIP"]
    fn portable_archive() {
        let bytes = fs::read(std::env::var_os("FRAME_TEST_ZIP").unwrap()).unwrap();
        let base = std::env::temp_dir().join(format!("smooth-frame-test-{}", std::process::id()));
        fs::create_dir(&base).unwrap();
        let r = Release { version: Version(3, 9, 0, 0), url: String::new(), size: 58091101, hash: "31b09373703be401c4b5111b7d9045f947a0f84a18c148a32492f97aa64c23f0".into() };
        let path = unpack(&base, &r, &bytes).unwrap();
        assert!(valid(&path));
        assert_eq!(version(&path), Some(r.version));
        assert!(unpack(&base, &r, &bytes[..100]).is_err());
        assert!(valid(&path));
        fs::remove_dir_all(&base).unwrap();
    }
}

#[test]
#[ignore = "network smoke test, no engine launch"]
fn official_download() {
    let release = latest().unwrap();
    let data = web::fetch(&release.url, release.size, |_| {}).unwrap();
    assert_eq!(data.len(), release.size);
    assert_eq!(util::sha256(&data), release.hash);
}

#[test]
fn same_release_is_listed_once() {
    let mut p = Plugin::load();
    p.latest = Some(STABLE);
    p.copies = vec![STABLE];
    assert_eq!(p.versions(), vec![STABLE]);
    let next = Version(3, 10, 0, 0);
    p.receive(Event::Checked(Action::Catalog, Ok(next)));
    assert_eq!(p.versions(), vec![STABLE, next]);
    assert!(p.newer.is_none());
    p.version = Some(next);
    assert!(p.receive(Event::Checked(Action::Auto, Ok(STABLE))).is_none());
    assert!(p.newer.is_none());
}
#[test]
fn protect_extra_files() {
    let base = std::env::temp_dir().join(format!("smooth-copy-check-{}", std::process::id()));
    fs::create_dir(&base).unwrap();
    let bin = base.join("bin");
    fs::create_dir(&bin).unwrap();
    let path = bin.join("frame-tools.exe");
    fs::write(&path, b"test").unwrap();
    assert!(check_files(&base).is_ok());
    fs::remove_file(path).unwrap();
    let extra = bin.join("custom.txt");
    fs::write(&extra, b"test").unwrap();
    assert!(check_files(&base).is_err());
    fs::remove_file(extra).unwrap();
    fs::remove_dir(bin).unwrap();
    fs::remove_dir(base).unwrap();
}
