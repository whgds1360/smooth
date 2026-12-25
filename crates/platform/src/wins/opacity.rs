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
                if layer(h, true) && SetLayeredWindowAttributes(h, self.key, ALPHA, self.flags | LWA_ALPHA).is_err() {
                    layer(h, false);
                }
                return;
            }
            let (mut alpha, mut key, mut flags) = (255, COLORREF(0), LAYERED_WINDOW_ATTRIBUTES_FLAGS::default());
            if GetLayeredWindowAttributes(h, Some(&mut key), Some(&mut alpha), Some(&mut flags)).is_ok() && (!flags.contains(LWA_ALPHA) || alpha > ALPHA) {
                let _ = SetLayeredWindowAttributes(h, key, ALPHA, flags | LWA_ALPHA);
            }
        }
    }

    fn apply(h: HWND) -> Option<Self> {
        unsafe {
            let style = GetWindowLongW(h, GWL_EXSTYLE);
            let mut old = Self { pid: pid(h), key: COLORREF(0), alpha: 255, flags: Default::default() };
            if style & WS_EX_LAYERED.0 as i32 != 0 {
                // Leave per-pixel surfaces and windows already more transparent alone.
                GetLayeredWindowAttributes(h, Some(&mut old.key), Some(&mut old.alpha), Some(&mut old.flags)).ok()?;
                if old.flags.contains(LWA_ALPHA) && old.alpha <= ALPHA {
                    return None;
                }
            } else if !layer(h, true) {
                return None;
            }
            if SetLayeredWindowAttributes(h, old.key, ALPHA, old.flags | LWA_ALPHA).is_err() {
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
            if !flags.contains(LWA_ALPHA) || !matches!(alpha, ALPHA | 255) {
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
pub struct Opacity(HashMap<isize, Original>);

impl Opacity {
    pub fn sync(&mut self, list: &[Win], explorer: bool, console: bool) {
        self.0.retain(|&id, old| {
            let h = hwnd(id);
            if pid(h) != old.pid {
                return false;
            }
            if wanted(&class(h), explorer, console) {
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
                        self.track(h);
                    }
                }
            }
        }
        if console {
            for w in list {
                let h = hwnd(w.hwnd);
                if wanted(&class(h), false, true) {
                    self.track(h);
                }
            }
        }
    }

    fn track(&mut self, h: HWND) {
        if let std::collections::hash_map::Entry::Vacant(slot) = self.0.entry(id(h)) {
            if let Some(old) = Original::apply(h) {
                slot.insert(old);
            }
        }
    }
}

impl Drop for Opacity {
    fn drop(&mut self) {
        for (&id, old) in &self.0 {
            old.restore(hwnd(id));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switching_off_during_a_frame_reset_removes_only_our_layer() {
        unsafe {
            let h = CreateWindowExW(WS_EX_TOOLWINDOW, w!("STATIC"), None, WS_POPUP, 0, 0, 80, 80, None, None, None, None).unwrap();
            let style = GetWindowLongW(h, GWL_EXSTYLE);
            let old = Original::apply(h).unwrap();
            SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA).unwrap();
            old.restore(h);
            assert_eq!(GetWindowLongW(h, GWL_EXSTYLE), style);
            let old = Original::apply(h).unwrap();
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
            let old = Original::apply(h).unwrap();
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
            let old = Original::apply(h).unwrap();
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
            Original::apply(h).unwrap().restore(h);
            GetLayeredWindowAttributes(h, None, Some(&mut alpha), None).unwrap();
            assert_eq!(alpha, 240);
            DestroyWindow(h).unwrap();
        }
    }
}
