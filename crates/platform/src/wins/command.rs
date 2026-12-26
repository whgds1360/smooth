use crate::util::{reg_delete, reg_set_u32, reg_u32};
use std::path::PathBuf;
use windows::Win32::System::Registry::HKEY_CURRENT_USER as USER;

const CMD: &str = r"Console\%SystemRoot%_system32_cmd.exe";

fn fragment(rgb: Option<u32>, acrylic: bool) -> Option<String> {
    if rgb.is_none() && !acrylic { return None; }
    let mut profile = String::from(r#"{"profiles":[{"updates":"{0caa0dad-35be-5f56-a8ff-afceeeaa6101}""#);
    if let Some(rgb) = rgb {
        profile.push_str(&format!(r##","foreground":"#{:06x}""##, rgb.swap_bytes() >> 8));
    }
    if acrylic {
        profile.push_str(r#","useAcrylic":true,"opacity":85"#);
    }
    profile.push_str("}]}");
    Some(profile)
}

// Only replace our own last write. Never overwrite an edited or unreadable file.
fn update(path: &std::path::Path, old: Option<&str>, next: Option<&str>) -> bool {
    let current = match std::fs::read_to_string(path) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(_) => return false,
    };
    if current.as_deref() == next { return true; }
    if current.is_some() && current.as_deref() != old { return false; }
    match next {
        Some(text) => smooth_core::store::write_atomic(path, text.as_bytes()).is_ok(),
        None => std::fs::remove_file(path).is_ok(),
    }
}

fn path() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(r"Microsoft\Windows Terminal\Fragments\Smooth\cmd.json"))
}

#[derive(Default)]
pub(super) struct CommandColour {
    applied: Option<u32>,
    written: Option<String>,
    previous: Option<(String, Option<u32>)>,
}

impl CommandColour {
    pub fn sync(&mut self, next: Option<u32>, acrylic: bool) {
        let target = fragment(next, acrylic);
        if self.written != target {
            if let Some(path) = path() {
                if update(&path, self.written.as_deref(), target.as_deref()) {
                    self.written = target;
                }
            }
        }
        if self.applied == next { return; }
        // Classic conhost uses the foreground nibble to index the palette.
        if self.applied.is_none() {
            let attr = reg_u32(USER, CMD, "ScreenColors").or_else(|| reg_u32(USER, "Console", "ScreenColors")).unwrap_or(7);
            let key = format!("ColorTable{:02}", attr & 15);
            self.previous = Some((key.clone(), reg_u32(USER, CMD, &key)));
        }
        if let Some((key, original)) = &self.previous {
            if reg_u32(USER, CMD, key) == self.applied.or(*original) {
                match next.or(*original) {
                    Some(value) => if reg_set_u32(USER, CMD, key, value).is_err() { return; },
                    None => reg_delete(USER, CMD, key),
                }
            }
        }
        self.applied = next;
    }
}

impl Drop for CommandColour {
    fn drop(&mut self) {
        self.sync(None, false);
    }
}

#[test]
fn terminal_uses_rgb_and_only_changes_command_prompt() {
    assert_eq!(fragment(Some(0xf7a27a), false).unwrap(), r##"{"profiles":[{"updates":"{0caa0dad-35be-5f56-a8ff-afceeeaa6101}","foreground":"#7aa2f7"}]}"##);
}

#[test]
fn terminal_switches_are_independent_and_preserve_user_edits() {
    let file = std::env::temp_dir().join(format!("smooth-cmd-{}.json", std::process::id()));
    let glass = fragment(None, true).unwrap();
    let both = fragment(Some(0xfa8ba7), true).unwrap();
    assert!(glass.contains(r#""useAcrylic":true,"opacity":85"#));
    assert!(!glass.contains("foreground"));
    assert!(both.contains("#a78bfa"));
    assert!(fragment(None, false).is_none());
    assert!(update(&file, None, Some(&glass)));
    assert!(update(&file, Some(&glass), Some(&both)));
    assert!(update(&file, Some(&both), None));
    assert!(!file.exists());
    std::fs::write(&file, "{}").unwrap();
    assert!(!update(&file, Some(&both), None));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "{}");
    std::fs::remove_file(file).unwrap();
}
