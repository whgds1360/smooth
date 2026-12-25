use crate::util::{reg_delete, reg_set_u32, reg_u32};
use std::path::PathBuf;
use windows::Win32::System::Registry::HKEY_CURRENT_USER as USER;

const CMD: &str = r"Console\%SystemRoot%_system32_cmd.exe";

fn fragment(rgb: u32) -> String {
    format!(r##"{{"profiles":[{{"updates":"{{0caa0dad-35be-5f56-a8ff-afceeeaa6101}}","foreground":"#{:06x}"}}]}}"##, rgb.swap_bytes() >> 8)
}

fn path() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(r"Microsoft\Windows Terminal\Fragments\Smooth\cmd.json"))
}

#[derive(Default)]
pub(super) struct CommandColour {
    applied: Option<u32>,
    previous: Option<(String, Option<u32>)>,
}

impl CommandColour {
    pub fn sync(&mut self, next: Option<u32>) {
        if self.applied == next {
            return;
        }
        if let Some(path) = path() {
            let existing = std::fs::read_to_string(&path).ok();
            if existing.is_none() || existing == self.applied.map(fragment) {
                if let Some(rgb) = next {
                    let _ = smooth_core::store::write_atomic(&path, fragment(rgb).as_bytes());
                } else {
                    let _ = std::fs::remove_file(path);
                }
            }
        }
        // Classic conhost uses the foreground nibble to index the palette.
        if self.applied.is_none() {
            let attr = reg_u32(USER, CMD, "ScreenColors").or_else(|| reg_u32(USER, "Console", "ScreenColors")).unwrap_or(7);
            let key = format!("ColorTable{:02}", attr & 15);
            self.previous = Some((key.clone(), reg_u32(USER, CMD, &key)));
        }
        if let Some((key, original)) = &self.previous {
            if reg_u32(USER, CMD, key) == self.applied.or(*original) {
                match next.or(*original) {
                    Some(value) => { let _ = reg_set_u32(USER, CMD, key, value); }
                    None => reg_delete(USER, CMD, key),
                }
            }
        }
        self.applied = next;
    }
}

impl Drop for CommandColour {
    fn drop(&mut self) {
        self.sync(None);
    }
}

#[test]
fn terminal_uses_rgb_and_only_changes_command_prompt() {
    assert_eq!(fragment(0xf7a27a), r##"{"profiles":[{"updates":"{0caa0dad-35be-5f56-a8ff-afceeeaa6101}","foreground":"#7aa2f7"}]}"##);
}
