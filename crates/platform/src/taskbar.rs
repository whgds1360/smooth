//! Hiding the Windows taskbar, and always being able to bring it back.
//!
//! Before anything is hidden the original state is written to a file. As long as that file
//! exists the taskbar is ours to restore: on exit, by the guard process, or on the next start.
use crate::util::data_dir;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Threading::{GetCurrentProcessId, CREATE_NO_WINDOW};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

fn note() -> PathBuf {
    data_dir().join("taskbar.txt")
}

/// Explorer's taskbars. The tray host of this app has the same class name and must not be touched.
pub fn explorer_bars() -> Vec<HWND> {
    let mut out = vec![];
    unsafe {
        // The desktop owner can be identified even when querying its executable path fails.
        // Keep the path check for secondary bars owned by a different Explorer process.
        let mut shell = 0;
        GetWindowThreadProcessId(GetShellWindow(), Some(&mut shell));
        for class in [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")] {
            let mut after = None;
            while let Ok(h) = FindWindowExW(None, after, class, None) {
                let mut pid = 0;
                GetWindowThreadProcessId(h, Some(&mut pid));
                if pid != 0 && pid != GetCurrentProcessId() && (pid == shell || crate::util::process_path(pid).is_some_and(|p| p.to_lowercase().ends_with("\\explorer.exe"))) {
                    out.push(h);
                }
                after = Some(h);
            }
        }
    }
    out
}

fn data(h: HWND) -> APPBARDATA {
    APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: h, ..Default::default() }
}
fn set_state(state: u32) -> bool {
    if let Some(h) = explorer_bars().first() {
        let mut d = data(*h);
        d.lParam = LPARAM(state as isize);
        unsafe { SHAppBarMessage(ABM_SETSTATE, &mut d) != 0 }
    } else {
        false
    }
}

/// Whoever asks Explorer for something waits for its answer, and on some computers that takes very long. So a thread
/// of its own does the asking, one thing after the other, and the interface never stands still for it.
fn ask(what: impl FnOnce() + Send + 'static) {
    type Job = Box<dyn FnOnce() + Send>;
    static ASKER: OnceLock<Sender<Job>> = OnceLock::new();
    let asker = ASKER.get_or_init(|| {
        let (tx, rx) = channel::<Job>();
        crate::util::thread("taskbar", move || rx.into_iter().for_each(|job| job()));
        tx
    });
    let _ = asker.send(Box::new(what));
}
/// Wait until all that was asked so far is done, but not for longer than that.
pub fn finish(time: Duration) -> bool {
    let (tx, rx) = channel();
    ask(move || {
        let _ = tx.send(());
    });
    let since = Instant::now();
    loop {
        match rx.recv_timeout(Duration::from_millis(5)) {
            Ok(()) => return true,
            Err(RecvTimeoutError::Timeout) if since.elapsed() < time => unsafe {
                // Explorer may be waiting for one of our windows itself. This lets them answer, and nothing else.
                let _ = PeekMessageW(&mut MSG::default(), None, 0, 0, PM_NOREMOVE | PM_QS_SENDMESSAGE);
            },
            Err(_) => return false,
        }
    }
}

/// It is being given back, so nobody may hide it again.
static RETURNED: AtomicBool = AtomicBool::new(true);

pub fn hidden() -> bool {
    note().exists()
}
fn current_state() -> u32 {
    unsafe { SHAppBarMessage(ABM_GETSTATE, &mut data(HWND::default())) as u32 }
}

// Hiding Shell_TrayWnd alone leaves its full height in rcWork. In overlay
// mode let Explorer release the edge, with the window already masked.
fn replacement_state(state: u32, reserve: bool) -> u32 {
    if reserve { state & !ABS_AUTOHIDE } else { state | ABS_AUTOHIDE }
}

fn suppress(state: u32, reserve: bool) {
    mask_bars();
    let target = replacement_state(state, reserve);
    if target != state {
        set_state(target);
    }
    // Changing the mode can show the taskbar again, so hide it last.
    cover();
}

pub fn hide(reserve: bool) {
    ask(move || {
        let state = current_state();
        if !hidden() && smooth_core::store::write_atomic(&note(), state.to_string().as_bytes()).is_err() {
            return;
        }
        RETURNED.store(false, SeqCst);
        suppress(state, reserve);
    });
}
/// Explorer can slide an already visible auto-hide window back on screen.
/// Only change visibility, never its position, activation or z-order.
fn conceal(h: HWND) {
    let flags = SWP_HIDEWINDOW | SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_ASYNCWINDOWPOS;
    unsafe {
        if SetWindowPos(h, None, 0, 0, 0, 0, flags).is_err() {
            let _ = ShowWindowAsync(h, SW_HIDE);
        }
    }
}

// Explorer can show an existing taskbar during folder activation. Keep its
// drawing and hit-test region empty even between that show and our next hide.
// The property belongs to the window, so the guard can undo it after a crash.
const MASK: PCWSTR = w!("Smooth.Taskbar.EmptyRegion.1");
const NO_REGION: usize = 1;
const FULL_REGION: usize = 2;
static MASK_PENDING: AtomicBool = AtomicBool::new(false);

fn bounds(h: HWND) -> Option<RECT> {
    let mut r = RECT::default();
    unsafe { GetWindowRect(h, &mut r).ok()? };
    Some(RECT { left: 0, top: 0, right: r.right - r.left, bottom: r.bottom - r.top })
}

fn mask(h: HWND) {
    unsafe {
        // A full rectangle is equivalent to no clipping. Leave all other
        // regions alone, including one another program put in our place.
        let mut r = RECT::default();
        let prior = match GetWindowRgnBox(h, &mut r) {
            RGN_ERROR => NO_REGION,
            SIMPLEREGION if bounds(h) == Some(r) => FULL_REGION,
            _ => return,
        };
        let empty = CreateRectRgn(0, 0, 0, 0);
        if empty.is_invalid() {
            return;
        }
        if SetPropW(h, MASK, Some(HANDLE(prior as _))).is_err() {
            let _ = DeleteObject(empty.into());
        } else if SetWindowRgn(h, Some(empty), true) == 0 {
            let _ = RemovePropW(h, MASK);
            let _ = DeleteObject(empty.into());
        }
    }
}

fn unmask(h: HWND) -> bool {
    unsafe {
        let prior = GetPropW(h, MASK).0 as usize;
        if !matches!(prior, NO_REGION | FULL_REGION) {
            return true;
        }
        if GetWindowRgnBox(h, &mut RECT::default()) == NULLREGION {
            // The monitor or its DPI may have changed since we took over.
            let full = if prior == FULL_REGION {
                let Some(r) = bounds(h) else { return !IsWindow(Some(h)).as_bool() };
                let region = CreateRectRgn(0, 0, r.right, r.bottom);
                if region.is_invalid() {
                    return false;
                }
                Some(region)
            } else {
                None
            };
            if SetWindowRgn(h, full, true) == 0 {
                if let Some(region) = full {
                    let _ = DeleteObject(region.into());
                }
                return !IsWindow(Some(h)).as_bool();
            }
        }
        let _ = RemovePropW(h, MASK);
        true
    }
}

// Explorer replaces the taskbar region during the edge animation. Keep
// its composition surface hidden too, including the WinUI child visuals.
// Record ownership on the HWND so the recovery process can undo it.
const CLOAK: PCWSTR = w!("Smooth.Taskbar.Cloak.1");

fn cloak(h: HWND, hide: bool) -> bool {
    unsafe {
        let ours = !GetPropW(h, CLOAK).is_invalid();
        if !hide && !ours {
            return true;
        }
        let mut flags = 0u32;
        let size = size_of::<u32>() as u32;
        if DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut flags as *mut _ as _, size).is_ok() {
            if hide && flags & DWM_CLOAKED_APP != 0 {
                return true;
            }
        } else if hide {
            return false;
        }
        if hide && !ours && SetPropW(h, CLOAK, Some(HANDLE(1usize as _))).is_err() {
            return false;
        }
        let value = BOOL::from(hide);
        let ok = DwmSetWindowAttribute(h, DWMWA_CLOAK, &value as *const _ as _, size).is_ok();
        if (hide && !ours && !ok) || (!hide && ok) {
            let _ = RemovePropW(h, CLOAK);
        }
        ok || !IsWindow(Some(h)).as_bool()
    }
}

fn mask_bars() {
    if RETURNED.load(SeqCst) || !hidden() {
        return;
    }
    for h in explorer_bars() {
        if RETURNED.load(SeqCst) {
            break;
        }
        if crate::util::win11() {
            cloak(h, true);
        }
        mask(h);
    }
}

/// Keep synchronous window messages on the taskbar worker.
pub fn cover() {
    if RETURNED.load(SeqCst) {
        return;
    }
    if !MASK_PENDING.swap(true, SeqCst) {
        ask(|| {
            mask_bars();
            MASK_PENDING.store(false, SeqCst);
        });
    }
    for h in explorer_bars() {
        if unsafe { IsWindowVisible(h).as_bool() } && hidden() && !RETURNED.load(SeqCst) {
            conceal(h);
        }
    }
}
/// After Explorer restarted: its new taskbar knows nothing of the old one.
pub fn cover_again(reserve: bool) {
    cover();
    ask(move || {
        if !RETURNED.load(SeqCst) && hidden() {
            suppress(current_state(), reserve);
        }
    });
}
/// Put everything back, without waiting for Explorer longer than that. The guard does what is not done by then.
pub fn give_back(time: Duration) {
    RETURNED.store(true, SeqCst);
    ask(restore);
    if !time.is_zero() {
        finish(time);
    }
}
/// Put everything back. Safe to call at any time, from any process, but it waits for Explorer.
pub fn restore() {
    RETURNED.store(true, SeqCst);
    let Ok(t) = std::fs::read_to_string(note()) else { return };
    let bars = explorer_bars();
    if bars.is_empty() {
        // Explorer is not running; it will start with a visible taskbar and the note stays for later.
        return;
    }
    let mut restored = true;
    for &h in &bars {
        restored &= unmask(h);
        restored &= cloak(h, false);
    }
    let show = || {
        for h in &bars {
            unsafe {
                let _ = ShowWindowAsync(*h, SW_SHOWNA);
            }
        }
    };
    show();
    // A busy Explorer can reject a second change. Leave the recovery note
    // for the guard if the original mode could not be restored.
    restored &= set_state(t.trim().parse().unwrap_or(ABS_ALWAYSONTOP));
    // Not before Explorer has answered. If it never does, there still is something for the guard to go by.
    if restored {
        let _ = std::fs::remove_file(note());
    }
    // Another copy that is still running may have hidden it in the meantime.
    show();
}

/// A taskbar that hides itself can come back stuck in view, until the pointer passes over it.
/// Called once things have calmed down after `restore`.
pub fn settle() {
    let stuck = || unsafe {
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        explorer_bars().into_iter().any(|h| {
            let mut r = RECT::default();
            let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let ok = IsWindowVisible(h).as_bool() && GetWindowRect(h, &mut r).is_ok() && GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut m).as_bool();
            let s = m.rcMonitor;
            let inside = (r.right.min(s.right) - r.left.max(s.left)).max(0) * (r.bottom.min(s.bottom) - r.top.max(s.top)).max(0);
            // In use, or meant to be there: not stuck.
            ok && inside * 2 > (r.right - r.left) * (r.bottom - r.top) && !PtInRect(&r, p).as_bool()
        })
    };
    let state = current_state();
    if state & ABS_AUTOHIDE != 0 && !hidden() && stuck() {
        set_state(ABS_ALWAYSONTOP);
        set_state(state);
    }
}

/// Reserves a strip along the screen edge, so maximised windows do not go under the bar.
pub struct Strip {
    hwnd: isize,
}
impl Strip {
    pub fn new(hwnd: isize, message: u32) -> Strip {
        ask(move || {
            let mut d = data(crate::util::hwnd(hwnd));
            d.uCallbackMessage = message;
            unsafe { SHAppBarMessage(ABM_NEW, &mut d) };
        });
        Strip { hwnd }
    }
    pub fn set(&self, m: &crate::util::Monitor, top: bool, height: i32) {
        let (from, to) = if top { (m.y, m.y + height) } else { (m.y + m.h - height, m.y + m.h) };
        let edge = if top { ABE_TOP } else { ABE_BOTTOM };
        let strip = [self.hwnd as i64, edge as i64, m.x as i64, from as i64, (m.x + m.w) as i64, to as i64];
        ask(move || send_out(strip));
    }
}
impl Drop for Strip {
    fn drop(&mut self) {
        let h = self.hwnd;
        ask(move || {
            unsafe { SHAppBarMessage(ABM_REMOVE, &mut data(crate::util::hwnd(h))) };
        });
    }
}

/// How a second copy of the program is told to place a strip, see `place`.
pub const PLACE: &str = "--strip";

/// Windows gives the rectangle of a strip to the process that owns `Shell_TrayWnd`, in shared memory. But where our tray
/// host is in front that is ourselves, and to its own process it gives a mere address, which means nothing to Explorer when
/// the host passes it on. So another process has to ask.
fn send_out(strip: [i64; 6]) {
    let Ok(exe) = std::env::current_exe() else { return };
    let Ok(mut child) = Command::new(exe).arg(PLACE).args(strip.map(|n| n.to_string())).creation_flags(CREATE_NO_WINDOW.0).spawn() else { return };
    // If Explorer hangs, so does whoever asks it, and the next request must not wait for that.
    let since = Instant::now();
    while matches!(child.try_wait(), Ok(None)) {
        if since.elapsed() > Duration::from_secs(3) {
            let _ = child.kill();
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}
/// The other process: window, edge, left, top, right, bottom. The window must have its `Strip` already.
pub fn place(args: &[String]) {
    let n: Vec<i64> = args.iter().filter_map(|a| a.parse().ok()).collect();
    let [h, edge, left, top, right, bottom] = n[..] else { return };
    let mut d = data(crate::util::hwnd(h as isize));
    d.uEdge = edge as u32;
    d.rc = RECT { left: left as i32, top: top as i32, right: right as i32, bottom: bottom as i32 };
    // No ABM_QUERYPOS: the bar's place is fixed, only the reservation matters.
    unsafe { SHAppBarMessage(ABM_SETPOS, &mut d) };
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_guard_only_uncloaks_a_surface_we_took_over() {
        unsafe {
            let h = CreateWindowExW(WS_EX_TOOLWINDOW, w!("STATIC"), None, WS_POPUP, -30000, -30000, 320, 48, None, None, None, None).unwrap();
            assert!(cloak(h, true));
            assert!(cloak(h, true));
            assert!(!GetPropW(h, CLOAK).is_invalid());
            assert!(cloak(h, false));
            assert!(GetPropW(h, CLOAK).is_invalid());
            assert!(cloak(h, false));
            DestroyWindow(h).unwrap();
        }
    }

    #[test]
    fn a_full_window_region_survives_repeated_masking_and_an_explorer_redraw() {
        unsafe {
            let h = CreateWindowExW(WS_EX_TOOLWINDOW, w!("STATIC"), None, WS_POPUP, -30000, -30000, 320, 48, None, None, None, None).unwrap();
            let full = || CreateRectRgn(0, 0, 320, 48);
            let mut bounds = RECT::default();
            assert_ne!(SetWindowRgn(h, Some(full()), false), 0);
            mask(h);
            mask(h);
            assert_eq!(GetWindowRgnBox(h, &mut bounds), NULLREGION);
            assert!(unmask(h));
            assert_eq!(GetWindowRgnBox(h, &mut bounds), SIMPLEREGION);
            assert_eq!((bounds.left, bounds.top, bounds.right, bounds.bottom), (0, 0, 320, 48));
            mask(h);
            assert_ne!(SetWindowRgn(h, Some(CreateRectRgn(5, 4, 140, 25)), false), 0);
            mask(h);
            assert!(unmask(h));
            assert_eq!(GetWindowRgnBox(h, &mut bounds), SIMPLEREGION);
            assert_eq!((bounds.left, bounds.top, bounds.right, bounds.bottom), (5, 4, 140, 25));
            assert!(GetPropW(h, MASK).is_invalid());
            DestroyWindow(h).unwrap();
        }
    }

    #[test]
    fn explorer_can_show_the_window_but_not_its_contents_until_restore() {
        unsafe {
            let h = CreateWindowExW(WS_EX_TOOLWINDOW, w!("STATIC"), None, WS_POPUP, -30000, -30000, 300, 40, None, None, None, None).unwrap();
            let region = || GetWindowRgnBox(h, &mut RECT::default());
            mask(h);
            let _ = ShowWindow(h, SW_SHOWNA);
            assert_eq!(region(), NULLREGION);
            SetWindowRgn(h, None, false);
            mask(h);
            assert_eq!(region(), NULLREGION);
            assert!(unmask(h));
            assert_eq!(region(), RGN_ERROR);
            assert!(GetPropW(h, MASK).is_invalid());
            SetWindowRgn(h, Some(CreateRectRgn(0, 0, 100, 20)), false);
            mask(h);
            assert!(unmask(h));
            assert_eq!(region(), SIMPLEREGION);
            DestroyWindow(h).unwrap();
        }
    }

    #[test]
    fn overlay_releases_explorers_strip_without_losing_other_flags() {
        for initial in [0, ABS_AUTOHIDE, ABS_ALWAYSONTOP, ABS_AUTOHIDE | ABS_ALWAYSONTOP] {
            let mut state = initial;
            for reserve in [false, false, true, true, false] {
                state = replacement_state(state, reserve);
                assert_eq!(state & ABS_AUTOHIDE != 0, !reserve);
                assert_eq!(state & !ABS_AUTOHIDE, initial & !ABS_AUTOHIDE);
                assert_eq!(replacement_state(state, reserve), state);
            }
        }
    }

    #[test]
    fn a_sliding_window_can_be_hidden_repeatedly_without_moving_it() {
        // Exercise the Win32 path on our own off-screen window, never on Explorer.
        unsafe {
            let style = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            let h = CreateWindowExW(style, w!("STATIC"), None, WS_POPUP, -30000, -30000, 320, 40, None, None, None, None).unwrap();
            for y in [-30000, -29980] {
                SetWindowPos(h, None, -30000, y, 320, 40, SWP_SHOWWINDOW | SWP_NOACTIVATE | SWP_NOZORDER).unwrap();
                assert!(IsWindowVisible(h).as_bool());
                let mut before = RECT::default();
                GetWindowRect(h, &mut before).unwrap();
                conceal(h);
                assert!(!IsWindowVisible(h).as_bool());
                let mut after = RECT::default();
                GetWindowRect(h, &mut after).unwrap();
                assert_eq!(before, after);
            }
            DestroyWindow(h).unwrap();
        }
    }

    #[test]
    fn nobody_waits_for_an_explorer_that_does_not_answer() {
        let (tx, rx) = channel::<()>();
        let (done, order) = channel();
        let first = done.clone();
        ask(move || {
            let _ = rx.recv();
            let _ = first.send(1);
        });
        ask(move || {
            let _ = done.send(2);
        });
        assert!(!finish(Duration::from_millis(30)), "it is still busy, and we go on");
        drop(tx);
        assert!(finish(Duration::from_secs(5)));
        assert_eq!(order.iter().collect::<Vec<_>>(), [1, 2]);
    }
}
