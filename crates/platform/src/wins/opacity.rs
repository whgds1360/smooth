//! Keep the original attributes for as long as Smooth owns the change.
use super::*;

const ALPHA: u8 = 218;

fn layer(h: HWND, enable: bool) -> bool {
    unsafe {
        let style = GetWindowLongW(h, GWL_EXSTYLE);
        let bit = WS_EX_LAYERED.0 as i32;
        if (style & bit != 0) != enable {
            SetWindowLongW(h, GWL_EXSTYLE, if enable { style | bit } else { style & !bit });
            if (GetWindowLongW(h, GWL_EXSTYLE) & bit != 0) != enable {
                return false;
            }
            let flags = SWP_FRAMECHANGED | SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
            let _ = SetWindowPos(h, None, 0, 0, 0, 0, flags);
        }
        true
    }
}

pub(super) fn wanted(name: &str, explorer: bool, console: bool) -> bool {
    match name {
        "CabinetWClass" | "ExploreWClass" => explorer,
        "ConsoleWindowClass" | "CASCADIA_HOSTING_WINDOW_CLASS" => console,
        _ => false,
    }
}

struct Original {
    pid: u32,
    target: u8,
    key: COLORREF,
    alpha: u8,
    flags: LAYERED_WINDOW_ATTRIBUTES_FLAGS,
}

impl Original {
    // Explorer can rebuild its frame without replacing the HWND. Keep the
    // original attributes for restoration even when it resets our alpha.
    fn refresh(&self, h: HWND) {
        unsafe {
            if GetWindowLongW(h, GWL_EXSTYLE) & WS_EX_LAYERED.0 as i32 == 0 {
                if layer(h, true) && SetLayeredWindowAttributes(h, self.key, self.target, self.flags | LWA_ALPHA).is_err() {
                    layer(h, false);
                }
                return;
            }
            let (mut alpha, mut key, mut flags) = (255, COLORREF(0), LAYERED_WINDOW_ATTRIBUTES_FLAGS::default());
            if GetLayeredWindowAttributes(h, Some(&mut key), Some(&mut alpha), Some(&mut flags)).is_ok() && (!flags.contains(LWA_ALPHA) || alpha > self.target) {
                let _ = SetLayeredWindowAttributes(h, key, self.target, flags | LWA_ALPHA);
            }
        }
    }

    fn apply(h: HWND, target: u8) -> Option<Self> {
        unsafe {
            let style = GetWindowLongW(h, GWL_EXSTYLE);
            let mut old = Self { pid: pid(h), target, key: COLORREF(0), alpha: 255, flags: Default::default() };
            if style & WS_EX_LAYERED.0 as i32 != 0 {
                // Leave per-pixel surfaces and windows already more transparent alone.
                GetLayeredWindowAttributes(h, Some(&mut old.key), Some(&mut old.alpha), Some(&mut old.flags)).ok()?;
                if old.flags.contains(LWA_ALPHA) && old.alpha <= target {
                    return None;
                }
            } else if !layer(h, true) {
                return None;
            }
            if SetLayeredWindowAttributes(h, old.key, target, old.flags | LWA_ALPHA).is_err() {
                if old.flags.0 == 0 {
                    layer(h, false);
                }
                return None;
            }
            Some(old)
        }
    }

    fn restore(&self, h: HWND) {
        unsafe {
            let (mut alpha, mut key, mut flags) = (0, COLORREF(0), LAYERED_WINDOW_ATTRIBUTES_FLAGS::default());
            if pid(h) != self.pid || GetLayeredWindowAttributes(h, Some(&mut key), Some(&mut alpha), Some(&mut flags)).is_err() {
                return;
            }
            // A frame reset can race the off switch. Leave any new translucency
            // and colour key alone, including one set after our last refresh.
            if !flags.contains(LWA_ALPHA) || (alpha != self.target && alpha != 255) {
                return;
            }
            let restore = (flags & LWA_COLORKEY) | (self.flags & LWA_ALPHA);
            if restore.0 == 0 {
                layer(h, false);
                let _ = RedrawWindow(Some(h), None, None, RDW_INVALIDATE | RDW_FRAME | RDW_ALLCHILDREN);
            } else {
                let _ = SetLayeredWindowAttributes(h, key, self.alpha, restore);
            }
        }
    }
}

#[derive(Default)]
pub struct Opacity {
    layers: HashMap<isize, Original>,
    frames: HashMap<isize, Backdrop>,
}

const MICA: u32 = DWMSBT_MAINWINDOW.0 as u32;

struct Backdrop {
    pid: u32,
    before: u32,
}

impl Backdrop {
    fn apply(h: HWND) -> Option<Self> {
        // Skip unsupported versions and never overwrite an unreadable setting.
        let before = accent::get(h, DWMWA_SYSTEMBACKDROP_TYPE)?;
        let pid = pid(h);
        (before != MICA && accent::set(h, DWMWA_SYSTEMBACKDROP_TYPE, MICA)).then_some(Self { pid, before })
    }

    fn restore(&self, h: HWND) {
        if self.pid == pid(h) && accent::get(h, DWMWA_SYSTEMBACKDROP_TYPE) == Some(MICA) {
            accent::set(h, DWMWA_SYSTEMBACKDROP_TYPE, self.before);
        }
    }
}

fn explorer_alpha(percent: u8) -> u8 {
    match percent {
        0 => 255,
        25 => 191,
        15 => ALPHA,
        _ => 232,
    }
}

impl Opacity {
    pub fn sync(&mut self, list: &[Win], look: &smooth_core::config::Look) {
        let explorer = look.transparent_explorer;
        let console = look.transparent_console;
        let mica = explorer && look.explorer_mica;
        let target = explorer_alpha(look.explorer_transparency);
        self.frames.retain(|&id, frame| {
            let h = hwnd(id);
            if !mica || pid(h) != frame.pid || !wanted(&class(h), true, false) {
                frame.restore(h);
                return false;
            }
            if accent::get(h, DWMWA_SYSTEMBACKDROP_TYPE) == Some(frame.before) {
                accent::set(h, DWMWA_SYSTEMBACKDROP_TYPE, MICA);
            }
            true
        });
        self.layers.retain(|&id, old| {
            let h = hwnd(id);
            if pid(h) != old.pid {
                return false;
            }
            let name = class(h);
            let alpha = if wanted(&name, true, false) { target } else { ALPHA };
            if wanted(&name, explorer, console) && old.target == alpha {
                old.refresh(h);
                return true;
            }
            old.restore(h);
            false
        });
        if !explorer && !console {
            return;
        }
        // A folder window can still have an empty title or an owner when
        // the shell sends its creation event, so it may be absent from list.
        if explorer {
            for name in [w!("CabinetWClass"), w!("ExploreWClass")] {
                let mut after = None;
                while let Ok(h) = unsafe { FindWindowExW(None, after, name, None) } {
                    after = Some(h);
                    if unsafe { IsWindowVisible(h).as_bool() } {
                        if target != 255 {
                            self.track(h, target);
                        }
                        if mica {
                            if let std::collections::hash_map::Entry::Vacant(slot) = self.frames.entry(id(h)) {
                                if let Some(frame) = Backdrop::apply(h) {
                                    slot.insert(frame);
                                }
                            }
                        }
                    }
                }
            }
        }
        if console {
            for w in list {
                let h = hwnd(w.hwnd);
                if wanted(&class(h), false, true) {
                    self.track(h, ALPHA);
                }
            }
        }
    }

    fn track(&mut self, h: HWND, target: u8) {
        if let std::collections::hash_map::Entry::Vacant(slot) = self.layers.entry(id(h)) {
            if let Some(old) = Original::apply(h, target) {
                slot.insert(old);
            }
        }
    }
}

impl Drop for Opacity {
    fn drop(&mut self) {
        for (&id, frame) in &self.frames {
            frame.restore(hwnd(id));
        }
        for (&id, old) in &self.layers {
            old.restore(hwnd(id));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_opacity_skips_the_layer() {
        assert_eq!(explorer_alpha(0), 255);
    }

    #[test]
    fn explorer_levels_restore_the_original_style() {
        unsafe {
            let h = CreateWindowExW(WS_EX_TOOLWINDOW, w!("STATIC"), None, WS_POPUP, 0, 0, 80, 80, None, None, None, None).unwrap();
            let style = GetWindowLongW(h, GWL_EXSTYLE);
            let before = accent::get(h, DWMWA_SYSTEMBACKDROP_TYPE);
            for (level, expected) in [(9, 232), (15, 218), (25, 191)] {
                let old = Original::apply(h, explorer_alpha(level)).unwrap();
                if let Some(frame) = Backdrop::apply(h) {
                    assert_eq!(accent::get(h, DWMWA_SYSTEMBACKDROP_TYPE), Some(MICA));
                    frame.restore(h);
                }
                old.refresh(h);
                let mut alpha = 0;
                GetLayeredWindowAttributes(h, None, Some(&mut alpha), None).unwrap();
                assert_eq!(alpha, expected);
                old.restore(h);
                assert_eq!(GetWindowLongW(h, GWL_EXSTYLE), style);
                assert_eq!(accent::get(h, DWMWA_SYSTEMBACKDROP_TYPE), before);
            }
            DestroyWindow(h).unwrap();
        }
    }

    #[test]
    fn switching_off_during_a_frame_reset_removes_only_our_layer() {
        unsafe {
            let h = CreateWindowExW(WS_EX_TOOLWINDOW, w!("STATIC"), None, WS_POPUP, 0, 0, 80, 80, None, None, None, None).unwrap();
            let style = GetWindowLongW(h, GWL_EXSTYLE);
            let old = Original::apply(h, ALPHA).unwrap();
            SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA).unwrap();
            old.restore(h);
            assert_eq!(GetWindowLongW(h, GWL_EXSTYLE), style);
            let old = Original::apply(h, ALPHA).unwrap();
            SetLayeredWindowAttributes(h, COLORREF(0), 160, LWA_ALPHA).unwrap();
            old.refresh(h);
            old.restore(h);
            let mut alpha = 0;
            GetLayeredWindowAttributes(h, None, Some(&mut alpha), None).unwrap();
            assert_eq!(alpha, 160);
            DestroyWindow(h).unwrap();
        }
    }

    #[test]
    fn disabling_transparency_preserves_a_new_colour_key() {
        unsafe {
            let h = CreateWindowExW(WS_EX_LAYERED, w!("STATIC"), None, WS_POPUP, 0, 0, 80, 80, None, None, None, None).unwrap();
            SetLayeredWindowAttributes(h, COLORREF(1), 240, LWA_ALPHA | LWA_COLORKEY).unwrap();
            let old = Original::apply(h, ALPHA).unwrap();
            SetLayeredWindowAttributes(h, COLORREF(2), 255, LWA_ALPHA | LWA_COLORKEY).unwrap();
            old.refresh(h);
            old.restore(h);
            let (mut key, mut alpha) = (COLORREF(0), 0);
            GetLayeredWindowAttributes(h, Some(&mut key), Some(&mut alpha), None).unwrap();
            assert_eq!((key.0, alpha), (2, 240));
            DestroyWindow(h).unwrap();
        }
    }

    #[test]
    fn separate_switches_leave_the_desktop_alone() {
        assert!(wanted("CabinetWClass", true, false));
        assert!(!wanted("CabinetWClass", false, true));
        assert!(!wanted("Shell_TrayWnd", true, true));
        assert!(!wanted("Progman", true, true));
        for name in ["ConsoleWindowClass", "CASCADIA_HOSTING_WINDOW_CLASS"] {
            assert!(wanted(name, false, true));
            assert!(!wanted(name, true, false));
        }
    }

    #[test]
    fn round_trip_window_styles() {
        unsafe {
            let h = CreateWindowExW(Default::default(), w!("STATIC"), w!(""), WS_POPUP, 0, 0, 80, 80, None, None, None, None).unwrap();
            let style = GetWindowLongW(h, GWL_EXSTYLE);
            let old = Original::apply(h, ALPHA).unwrap();
            let mut alpha = 0;
            GetLayeredWindowAttributes(h, None, Some(&mut alpha), None).unwrap();
            assert_eq!(alpha, ALPHA);
            SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA).unwrap();
            old.refresh(h);
            GetLayeredWindowAttributes(h, None, Some(&mut alpha), None).unwrap();
            assert_eq!(alpha, ALPHA);
            SetWindowLongW(h, GWL_EXSTYLE, style);
            old.refresh(h);
            GetLayeredWindowAttributes(h, None, Some(&mut alpha), None).unwrap();
            assert_eq!(alpha, ALPHA);
            old.restore(h);
            assert_eq!(GetWindowLongW(h, GWL_EXSTYLE), style);
            SetWindowLongW(h, GWL_EXSTYLE, style | WS_EX_LAYERED.0 as i32);
            SetLayeredWindowAttributes(h, COLORREF(0), 240, LWA_ALPHA).unwrap();
            Original::apply(h, ALPHA).unwrap().restore(h);
            GetLayeredWindowAttributes(h, None, Some(&mut alpha), None).unwrap();
            assert_eq!(alpha, 240);
            DestroyWindow(h).unwrap();
        }
    }
}
