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

// Terminal and Explorer can create an owned window before it has a title
// or a taskbar button. Discover both directly, including on a later retry.
pub(super) fn targets(explorer: bool, console: bool) -> Vec<HWND> {
    let mut windows = Vec::new();
    for (enabled, name) in [
        (explorer, w!("CabinetWClass")),
        (explorer, w!("ExploreWClass")),
        (console, w!("ConsoleWindowClass")),
        (console, w!("CASCADIA_HOSTING_WINDOW_CLASS")),
    ] {
        if !enabled { continue; }
        let mut after = None;
        while let Ok(h) = unsafe { FindWindowExW(None, after, name, None) } {
            after = Some(h);
            if unsafe { IsWindowVisible(h).as_bool() && !IsHungAppWindow(h).as_bool() } {
                windows.push(h);
            }
        }
    }
    windows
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
                // Keep an existing opacity and still supply its missing blur.
                // This also handles a terminal that already uses a translucent profile.
                if old.flags.contains(LWA_ALPHA) && old.alpha <= target {
                    return Some(old);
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

use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::UI::Composition::{CompositionEffectSourceParameter, Compositor, Desktop::DesktopWindowTarget};
use smooth_compose::effect::Effect;

#[derive(Default)]
pub struct Opacity(HashMap<isize, (Original, Glass)>);

// A host backdrop samples what is below its own window. Keep that window
// directly below the application, never above its text or in the task list.
struct Glass {
    window: HWND,
    target: Option<DesktopWindowTarget>,
    native: Option<(HWND, u32, u32)>,
}

impl Drop for Glass {
    fn drop(&mut self) {
        if let Some((h, owner, before)) = self.native {
            if pid(h) == owner && accent::get(h, DWMWA_SYSTEMBACKDROP_TYPE) == Some(DWMSBT_NONE.0 as u32) {
                accent::set(h, DWMWA_SYSTEMBACKDROP_TYPE, before);
            }
        }
        self.target.take();
        unsafe { let _ = DestroyWindow(self.window); }
    }
}

unsafe extern "system" fn glass_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(h, m, w, l) }
}

impl Glass {
    fn new(c: &Compositor, explorer: bool) -> Result<Self> {
        unsafe {
            let hi = windows::Win32::System::LibraryLoader::GetModuleHandleW(None)?;
            let name = w!("Smooth.Glass");
            let wc = WNDCLASSW { lpfnWndProc: Some(glass_proc), hInstance: hi.into(), lpszClassName: name, ..Default::default() };
            RegisterClassW(&wc);
            let flags = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_NOREDIRECTIONBITMAP | WS_EX_LAYERED;
            let h = CreateWindowExW(flags, name, None, WS_POPUP, 0, 0, 1, 1, None, None, Some(hi.into()), None)?;
            let mut glass = Self { window: h, target: None, native: None };
            SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA)?;
            let on = BOOL(1);
            DwmSetWindowAttribute(h, DWMWA_USE_HOSTBACKDROPBRUSH, &on as *const _ as _, 4)?;
            let target = c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(h, false)?;
            let sprite = c.CreateSpriteVisual()?;
            let behind = c.CreateHostBackdropBrush()?;
            if explorer {
                // Only the pixels behind the folder lose their hue. Explorer draws
                // its icons, thumbnails and selection above this visual.
                let source = CompositionEffectSourceParameter::Create(h!("behind"))?;
                let fx = Effect::saturation(source.cast()?, 0.0);
                let grey = c.CreateEffectFactory(&fx).and_then(|factory| factory.CreateBrush()).and_then(|brush| {
                    brush.SetSourceParameter(h!("behind"), &behind)?;
                    sprite.SetBrush(&brush)
                });
                if grey.is_err() {
                    // A driver can reject the colour effect but still support live blur.
                    sprite.SetBrush(&behind)?;
                }
            } else {
                sprite.SetBrush(&behind)?;
            }
            sprite.SetRelativeSizeAdjustment(windows_numerics::Vector2 { X: 1.0, Y: 1.0 })?;
            target.SetRoot(&sprite)?;
            glass.target = Some(target);
            Ok(glass)
        }
    }

    // Explorer can reinstate its wallpaper tint when activated. Keep the
    // latest requested material for teardown, including changes on focus.
    fn neutralise(&mut self, h: HWND) {
        let Some(current) = accent::get(h, DWMWA_SYSTEMBACKDROP_TYPE) else { return };
        let none = DWMSBT_NONE.0 as u32;
        if current == none {
            return;
        }
        if accent::set(h, DWMWA_SYSTEMBACKDROP_TYPE, none) {
            self.native = Some((h, pid(h), current));
        }
    }

    fn place(&self, h: HWND) -> bool {
        unsafe {
            if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() || cloaked(h)
                || GetWindowLongW(h, GWL_EXSTYLE) & WS_EX_TOPMOST.0 as i32 != 0 {
                return false;
            }
            let mut r = RECT::default();
            if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, size_of::<RECT>() as u32).is_err()
                || r.right <= r.left || r.bottom <= r.top {
                return false;
            }
            let mut old = RECT::default();
            if GetWindow(h, GW_HWNDNEXT).ok() == Some(self.window) && GetWindowRect(self.window, &mut old).is_ok() && old == r && IsWindowVisible(self.window).as_bool() {
                return true;
            }
            SetWindowPos(self.window, Some(h), r.left, r.top, r.right - r.left, r.bottom - r.top,
                SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW).is_ok()
        }
    }
}

fn explorer_alpha(percent: u8) -> u8 {
    match percent {
        25 => 191,
        9 => 232,
        _ => ALPHA,
    }
}

impl Opacity {
    pub fn active(&self) -> bool {
        !self.0.is_empty()
    }

    pub fn follow(&mut self) -> bool {
        self.0.retain(|&id, (old, glass)| {
            let h = hwnd(id);
            if pid(h) != old.pid { return false; }
            if glass.place(h) { return true; }
            old.restore(h);
            false
        });
        self.active()
    }

    pub fn sync(&mut self, look: &smooth_core::config::Look, c: &Compositor, enabled: bool) {
        let explorer = enabled && look.transparent_explorer;
        let console = enabled && look.transparent_console;
        let target = explorer_alpha(look.explorer_transparency);
        self.0.retain(|&id, (old, glass)| {
            let h = hwnd(id);
            if pid(h) != old.pid {
                return false;
            }
            let name = class(h);
            let alpha = if wanted(&name, true, false) { target } else { ALPHA };
            if wanted(&name, explorer, console) && old.target == alpha && glass.place(h) {
                old.refresh(h);
                if wanted(&name, true, false) {
                    glass.neutralise(h);
                }
                return true;
            }
            old.restore(h);
            false
        });
        if !explorer && !console {
            return;
        }
        for h in targets(explorer, console) {
            let folder = wanted(&class(h), true, false);
            self.track(h, if folder { target } else { ALPHA }, c, folder);
        }
    }

    fn track(&mut self, h: HWND, target: u8, c: &Compositor, explorer: bool) {
        if let std::collections::hash_map::Entry::Vacant(slot) = self.0.entry(id(h)) {
            if unsafe { IsIconic(h).as_bool() } || cloaked(h) { return; }
            let Ok(mut glass) = Glass::new(c, explorer) else { return };
            if let Some(old) = Original::apply(h, target) {
                if glass.place(h) {
                    if explorer {
                        glass.neutralise(h);
                    }
                    slot.insert((old, glass));
                } else {
                    old.restore(h);
                }
            }
        }
    }
}

impl Drop for Opacity {
    fn drop(&mut self) {
        for (&id, (old, _)) in &self.0 {
            old.restore(hwnd(id));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glass_follows_an_application_and_leaves_with_it() {
        use windows::Win32::System::WinRT::*;
        unsafe {
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            let _queue = CreateDispatcherQueueController(DispatcherQueueOptions {
                dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA,
            }).unwrap();
            let c = Compositor::new().unwrap();
            let h = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("STATIC"), None, WS_POPUP, -30000, -30000, 160, 80, None, None, None, None).unwrap();
            let style = GetWindowLongW(h, GWL_EXSTYLE);
            let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            let mut effect = Opacity::default();
            let original = accent::get(h, DWMWA_SYSTEMBACKDROP_TYPE);
            effect.track(h, ALPHA, &c, true);
            assert!(effect.active());
            let sheet = effect.0[&id(h)].1.window;
            if let Some(before) = original {
                let none = DWMSBT_NONE.0 as u32;
                assert_eq!(accent::get(h, DWMWA_SYSTEMBACKDROP_TYPE), Some(none));
                for material in [DWMSBT_TABBEDWINDOW.0 as u32, before] {
                    assert!(accent::set(h, DWMWA_SYSTEMBACKDROP_TYPE, material));
                    effect.0.get_mut(&id(h)).unwrap().1.neutralise(h);
                    assert_eq!(accent::get(h, DWMWA_SYSTEMBACKDROP_TYPE), Some(none));
                }
            }
            SetWindowPos(h, None, -29900, -29900, 250, 140, SWP_NOZORDER | SWP_NOACTIVATE).unwrap();
            assert!(effect.follow());
            assert_eq!(GetWindow(h, GW_HWNDNEXT).unwrap(), sheet);
            let mut r = RECT::default();
            GetWindowRect(sheet, &mut r).unwrap();
            assert_eq!((r.right - r.left, r.bottom - r.top), (250, 140));
            let _ = ShowWindow(h, SW_HIDE);
            assert!(!effect.follow());
            assert!(!IsWindow(Some(sheet)).as_bool());
            assert_eq!(accent::get(h, DWMWA_SYSTEMBACKDROP_TYPE), original);
            assert_eq!(GetWindowLongW(h, GWL_EXSTYLE), style);
            DestroyWindow(h).unwrap();
        }
    }

    #[test]
    fn legacy_zero_uses_the_default_glass_strength() {
        assert_eq!(explorer_alpha(0), ALPHA);
    }

    #[test]
    fn explorer_levels_restore_the_original_style() {
        unsafe {
            let h = CreateWindowExW(WS_EX_TOOLWINDOW, w!("STATIC"), None, WS_POPUP, 0, 0, 80, 80, None, None, None, None).unwrap();
            let style = GetWindowLongW(h, GWL_EXSTYLE);
            let before = accent::get(h, DWMWA_SYSTEMBACKDROP_TYPE);
            for (level, expected) in [(9, 232), (15, 218), (25, 191)] {
                let old = Original::apply(h, explorer_alpha(level)).unwrap();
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
    fn existing_terminal_opacity_survives_the_backdrop() {
        unsafe {
            let h = CreateWindowExW(WS_EX_LAYERED, w!("STATIC"), None, WS_POPUP, -30000, -30000, 80, 80, None, None, None, None).unwrap();
            SetLayeredWindowAttributes(h, COLORREF(0), 180, LWA_ALPHA).unwrap();
            let old = Original::apply(h, ALPHA).unwrap();
            old.refresh(h);
            old.restore(h);
            let mut alpha = 0;
            GetLayeredWindowAttributes(h, None, Some(&mut alpha), None).unwrap();
            assert_eq!(alpha, 180);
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
