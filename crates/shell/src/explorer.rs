//! Change just the three Explorer Styler settings that make up the glass.
use smooth_core::i18n::tr;
use smooth_platform::util;
use std::{fs, os::windows::process::CommandExt, path::Path, process::Command, sync::atomic::{AtomicBool, Ordering}};
use windows::{core::*, Win32::{Foundation::CloseHandle, System::Threading::*, UI::{Shell::*, WindowsAndMessaging::*}}};

const MOD: &str = "windows-11-file-explorer-styler";
const KEYS: [&str; 3] = ["theme", "backgroundTranslucentEffect", "backgroundTranslucentEffectRegion"];
const GLASS: [&str; 3] = ["Translucent Explorer11", "acrylic", ""];
type Profile = [String; 3];

fn read(cli: &Path) -> Option<Profile> {
    let out = Command::new(cli).args(["mod", "settings", "get", MOD, "--json"])
        .creation_flags(CREATE_NO_WINDOW.0).output().ok()?;
    if !out.status.success() { return None }
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    let settings = &json["data"]["settings"];
    Some(KEYS.map(|k| settings[k].as_str().unwrap_or_default().to_owned())).filter(|_| settings.is_object())
}

fn parameters(profile: &Profile) -> Option<String> {
    let mut args = format!("mod settings set {MOD}");
    for (key, value) in KEYS.iter().zip(profile) {
        // Only pass literal setting values, even when reading a local backup.
        if value.contains(['"', '\\']) || value.chars().any(char::is_control) { return None }
        args.push_str(&format!(" \"{key}={value}\""));
    }
    Some(args)
}

fn write(cli: &Path, profile: &Profile) -> Option<()> {
    let file = HSTRING::from(cli.as_os_str());
    let args = HSTRING::from(parameters(profile)?);
    unsafe {
        let mut info = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
            lpVerb: w!("runas"),
            lpFile: PCWSTR(file.as_ptr()),
            lpParameters: PCWSTR(args.as_ptr()),
            nShow: SW_HIDE.0,
            ..Default::default()
        };
        ShellExecuteExW(&mut info).ok()?;
        let process = info.hProcess;
        if process.is_invalid() { return None }
        let result = WaitForSingleObject(process, 30000);
        let _ = CloseHandle(process);
        if result != windows::Win32::Foundation::WAIT_OBJECT_0 { return None }
    }
    (read(cli)? == *profile).then_some(())
}

fn dialog(message: &'static str, flags: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    unsafe { MessageBoxW(None, &HSTRING::from(tr(message)), w!("Smooth · Windhawk"), flags | MB_SETFOREGROUND) }
}

fn configure() -> Option<()> {
    let root = unsafe { SHGetKnownFolderPath(&FOLDERID_ProgramFiles, KF_FLAG_DEFAULT, None).ok().map(util::take)? };
    let cli = Path::new(&root).join(r"Windhawk\windhawk-cli.exe");
    let Some(current) = read(&cli) else {
        dialog("Install Windhawk in Program Files and enable Windows 11 File Explorer Styler.", MB_ICONINFORMATION);
        return Some(())
    };
    let backup = util::data_dir().join("explorer-glass.json");
    let restore = current == GLASS;
    let target = if restore {
        if !backup.exists() {
            dialog("Explorer already uses acrylic.", MB_ICONINFORMATION);
            return Some(())
        }
        serde_json::from_slice::<Profile>(&fs::read(&backup).ok()?).ok()?
    } else {
        parameters(&current)?;
        GLASS.map(String::from)
    };
    let prompt = if restore {
        "Restore the previous File Explorer theme?"
    } else {
        "Apply acrylic to all File Explorer windows? Windhawk will keep the theme after Smooth quits."
    };
    if dialog(prompt, MB_YESNO | MB_ICONQUESTION) != IDYES { return Some(()) }
    if read(&cli)? != current { return None }
    if !restore {
        fs::create_dir_all(util::data_dir()).ok()?;
        fs::write(&backup, serde_json::to_vec(&current).ok()?).ok()?;
    }
    write(&cli, &target)?;
    if restore { let _ = fs::remove_file(backup); }
    dialog("Theme saved. Reopen File Explorer windows to see the change.", MB_ICONINFORMATION);
    Some(())
}

pub fn show() {
    static BUSY: AtomicBool = AtomicBool::new(false);
    if BUSY.swap(true, Ordering::Relaxed) { return }
    std::thread::spawn(|| {
        if configure().is_none() {
            dialog("Could not confirm the change. Check File Explorer Styler in Windhawk.", MB_ICONWARNING);
        }
        BUSY.store(false, Ordering::Relaxed);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_window_and_literal_theme_names() {
        assert_eq!(parameters(&GLASS.map(String::from)).unwrap(),
            r#"mod settings set windows-11-file-explorer-styler "theme=Translucent Explorer11" "backgroundTranslucentEffect=acrylic" "backgroundTranslucentEffectRegion=""#);
        assert!(parameters(&["x\" --other".into(), String::new(), String::new()]).is_none());
    }
}
