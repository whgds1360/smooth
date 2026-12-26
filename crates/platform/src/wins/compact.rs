//! The Windows 11 header combines tabs, navigation and commands in one
//! XAML island. Clip the command row before expanding the folder view.
//! Changing the view alone leaves XAML drawing over the first files.
use super::*;

#[derive(Default)]
pub struct CompactFolders(HashMap<isize, Layout>);

const BRIDGE: PCWSTR = w!("Microsoft.UI.Content.DesktopChildSiteBridge");
const TAB: PCWSTR = w!("ShellTabWindowClass");
const CLIP_OWNER: PCWSTR = w!("Smooth.CommandRow.Owner");

struct Layout {
    bridge: isize,
    tab: isize,
    clip: RECT,
    owner: u32,
    applied: i32,
    original: i32,
}

fn bounds(parent: HWND, child: HWND) -> Option<RECT> {
    unsafe {
        let mut r = RECT::default();
        GetWindowRect(child, &mut r).ok()?;
        let mut pts = [POINT { x: r.left, y: r.top }, POINT { x: r.right, y: r.bottom }];
        MapWindowPoints(None, Some(parent), &mut pts);
        Some(RECT { left: pts[0].x, top: pts[0].y, right: pts[1].x, bottom: pts[1].y })
    }
}

fn row(header: RECT, tab: RECT, dpi: u32) -> Option<i32> {
    let px = |n: i32| (n * dpi as i32 + 48) / 96;
    // Do not touch legacy ribbons, full screen or a partial XAML flyout.
    if dpi == 0 || header.right <= header.left || !(px(126)..=px(148)).contains(&(header.bottom - header.top))
        || (header.left - tab.left).abs() > 2 || (header.right - tab.right).abs() > 2
        || tab.bottom <= header.bottom {
        return None;
    }
    Some(header.bottom - px(48))
}

fn position(h: HWND, r: RECT, top: i32) -> bool {
    unsafe {
        SetWindowPos(h, None, r.left, top, r.right - r.left, r.bottom - top, SWP_NOZORDER | SWP_NOACTIVATE).is_ok()
    }
}

fn clip_of(bridge: HWND) -> Option<RECT> {
    let mut r = RECT::default();
    match unsafe { GetWindowRgnBox(bridge, &mut r) } {
        SIMPLEREGION => Some(r),
        RGN_ERROR => None,
        // A complex or empty region belongs to somebody else.
        _ => Some(RECT::default()),
    }
}

fn owned(bridge: HWND, process: u32) -> bool {
    unsafe { GetPropW(bridge, CLIP_OWNER).0 as usize == process as usize }
}

fn clip_header(bridge: HWND, clip: RECT) -> bool {
    unsafe {
        if clip_of(bridge).is_some() || !GetPropW(bridge, CLIP_OWNER).is_invalid() {
            return false;
        }
        let region = CreateRectRgn(0, 0, clip.right, clip.bottom);
        if region.is_invalid() { return false; }
        if SetPropW(bridge, CLIP_OWNER, Some(HANDLE(GetCurrentProcessId() as usize as _))).is_err() {
            let _ = DeleteObject(region.into());
            return false;
        }
        if SetWindowRgn(bridge, Some(region), true) == 0 {
            let _ = RemovePropW(bridge, CLIP_OWNER);
            let _ = DeleteObject(region.into());
            return false;
        }
        // A successful call transfers ownership to Windows. Only move the
        // list once the actual visible region has the expected lower edge.
        if clip_of(bridge) == Some(clip) { return true; }
        let _ = SetWindowRgn(bridge, None, true);
        let _ = RemovePropW(bridge, CLIP_OWNER);
        false
    }
}

fn release(bridge: HWND, expected: RECT, process: u32) {
    unsafe {
        if !owned(bridge, process) { return; }
        if clip_of(bridge) == Some(expected) && SetWindowRgn(bridge, None, true) == 0 { return; }
        let _ = RemovePropW(bridge, CLIP_OWNER);
    }
}

fn child_of(child: HWND, parent: HWND, owner: u32) -> bool {
    pid(child) == owner && unsafe { GetParent(child) }.ok() == Some(parent)
}

impl Layout {
    fn restore(&self, root: HWND) {
        let tab = hwnd(self.tab);
        let bridge = hwnd(self.bridge);
        // Return the view first, so no file is covered during teardown.
        if child_of(tab, root, self.owner) {
            if let Some(r) = bounds(root, tab) {
                if r.top == self.applied && r.bottom > self.original {
                    position(tab, r, self.original);
                }
            }
        }
        if child_of(bridge, root, self.owner) {
            release(bridge, self.clip, std::process::id());
        }
    }
}

fn children(root: HWND, name: PCWSTR) -> impl Iterator<Item = HWND> {
    let mut after = None;
    std::iter::from_fn(move || {
        let h = unsafe { FindWindowExW(Some(root), after, name, None) }.ok()?;
        after = Some(h);
        Some(h)
    })
}

impl CompactFolders {
    fn arrange(&mut self, root: HWND, bridge: HWND, tab: HWND) -> bool {
        let key = id(root);
        let owner = pid(root);
        if !child_of(tab, root, owner) || !child_of(bridge, root, owner) { return false; }
        // One XAML header is shared by every tab. Release the previous tab
        // before clipping the shared header for another.
        if let Some(old) = self.0.get(&key) {
            if old.owner != owner || old.tab != id(tab) || old.bridge != id(bridge) {
                self.0.remove(&key).unwrap().restore(root);
            }
        }
        let (Some(header), Some(r)) = (bounds(root, bridge), bounds(root, tab)) else { return false };
        let Some(top) = row(header, r, unsafe { GetDpiForWindow(root) }) else { return false };
        let clip = RECT { left: 0, top: 0, right: header.right - header.left, bottom: top - header.top };
        if let Some(old) = self.0.get(&key) {
            if old.clip == clip && old.applied == top && owned(bridge, std::process::id()) && clip_of(bridge) == Some(clip) {
                if r.top == top { return true; }
                if r.top == old.original && position(tab, r, top) && bounds(root, tab).is_some_and(|v| v.top == top) {
                    return true;
                }
            }
            self.0.remove(&key).unwrap().restore(root);
        }
        let Some(r) = bounds(root, tab) else { return false };
        if (r.top - header.bottom).abs() > 1 || !clip_header(bridge, clip) { return false; }
        let layout = Layout { bridge: id(bridge), tab: id(tab), owner, clip, applied: top, original: r.top };
        if !position(tab, r, top) || !bounds(root, tab).is_some_and(|v| v.top == top) || clip_of(bridge) != Some(clip) {
            layout.restore(root);
            return false;
        }
        self.0.insert(key, layout);
        true
    }

    pub fn sync(&mut self, enabled: bool) {
        let mut keep = Vec::new();
        if enabled {
            unsafe {
                let mut after = None;
                while let Ok(root) = FindWindowExW(None, after, w!("CabinetWClass"), None) {
                    after = Some(root);
                    if !IsWindowVisible(root).as_bool() || IsIconic(root).as_bool() || IsHungAppWindow(root).as_bool() { continue; }
                    let Some(tab) = children(root, TAB).find(|&h| IsWindowVisible(h).as_bool()) else { continue };
                    // A flyout may precede the real header in z-order.
                    let Some(view) = bounds(root, tab) else { continue };
                    let dpi = GetDpiForWindow(root);
                    let Some(bridge) = children(root, BRIDGE).find(|&h| {
                        IsWindowVisible(h).as_bool() && bounds(root, h).and_then(|r| row(r, view, dpi)).is_some()
                    }) else { continue };
                    if self.arrange(root, bridge, tab) { keep.push(id(root)); }
                }
            }
        }
        self.0.retain(|&key, old| {
            if keep.contains(&key) { return true; }
            old.restore(hwnd(key));
            false
        });
    }

    /// The shell process can outlive Smooth. Only undo a clip marked by
    /// the process the guard was watching.
    pub fn recover(process: u32) {
        if process == 0 { return; }
        let mut after = None;
        while let Ok(root) = unsafe { FindWindowExW(None, after, w!("CabinetWClass"), None) } {
            after = Some(root);
            for bridge in children(root, BRIDGE).filter(|&h| owned(h, process)) {
                if let (Some(header), Some(clip)) = (bounds(root, bridge), clip_of(bridge)) {
                    for tab in children(root, TAB) {
                        if let Some(r) = bounds(root, tab) {
                            if r.top == header.top + clip.bottom && r.bottom > header.bottom {
                                position(tab, r, header.bottom);
                            }
                        }
                    }
                    release(bridge, clip, process);
                }
            }
        }
    }
}

impl Drop for CompactFolders {
    fn drop(&mut self) { self.sync(false); }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_last_row_is_removed_at_each_scale() {
        for (dpi, bottom, expected) in [(96, 136, 88), (120, 170, 110), (144, 204, 132), (168, 238, 154), (192, 272, 176), (288, 408, 264)] {
            let header = RECT { top: (dpi as i32 + 24) / 48, bottom, left: 0, right: 1123 };
            let tab = RECT { top: header.bottom, bottom: 700, ..header };
            assert_eq!(row(header, tab, dpi), Some(expected));
            assert_eq!(row(RECT { bottom: expected, ..header }, tab, dpi), None);
        }
    }

    #[test]
    fn recognise_the_windows_11_header_with_and_without_frame_insets() {
        for (inset, height) in [(2, 134), (0, 128), (2, 144)] {
            let header = RECT { top: inset, bottom: inset + height, left: 0, right: 1123 };
            let tab = RECT { top: header.bottom, bottom: 674, ..header };
            assert_eq!(row(header, tab, 96), Some(header.bottom - 48));
            assert_eq!(row(RECT { right: 500, ..header }, tab, 96), None);
        }
    }

    #[test]
    fn moving_the_view_keeps_navigation_and_restores_the_original_bounds() {
        unsafe {
            let root = CreateWindowExW(WS_EX_TOOLWINDOW, w!("STATIC"), None, WS_POPUP, -30000, -30000, 1123, 674, None, None, None, None).unwrap();
            let dpi = GetDpiForWindow(root) as i32;
            let height = (134 * dpi + 48) / 96;
            let child = |top, size| CreateWindowExW(Default::default(), w!("STATIC"), None, WS_CHILD | WS_VISIBLE, 0, top, 1123, size, Some(root), None, None, None).unwrap();
            let tab = child(height + 2, 674 - height - 2);
            let bridge = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP, w!("STATIC"), None, WS_CHILD | WS_VISIBLE, 0, 2, 1123, height, Some(root), None, None, None).unwrap();
            let mut folders = CompactFolders::default();
            let original = bounds(root, tab).unwrap();
            let visible = RECT { left: 0, top: 0, right: 1123, bottom: height - (48 * dpi + 48) / 96 };
            for _ in 0..3 {
                assert!(folders.arrange(root, bridge, tab));
                assert_eq!(clip_of(bridge), Some(visible));
                assert_eq!(bounds(root, tab), Some(RECT { top: original.top - (48 * dpi + 48) / 96, ..original }));
            }
            for width in [820, 1200, 1123] {
                let flags = SWP_NOZORDER | SWP_NOACTIVATE;
                SetWindowPos(bridge, None, 0, 2, width, height, flags).unwrap();
                SetWindowPos(tab, None, 0, original.top, width, 674 - original.top, flags).unwrap();
                assert!(folders.arrange(root, bridge, tab));
                assert_eq!(clip_of(bridge), Some(RECT { right: width, ..visible }));
                assert_eq!(bounds(root, tab).unwrap().top, 2 + visible.bottom);
            }
            // Explorer may re-create the region without moving the file list.
            assert_ne!(SetWindowRgn(bridge, None, false), 0);
            assert!(folders.arrange(root, bridge, tab));
            assert_eq!(clip_of(bridge), Some(visible));

            let second = child(height + 2, 674 - height - 2);
            assert!(folders.arrange(root, bridge, second));
            assert_eq!(bounds(root, tab), Some(original));
            assert_eq!(clip_of(bridge), Some(visible));
            folders.sync(false);
            assert_eq!(bounds(root, second), Some(original));
            assert_eq!(clip_of(bridge), None);
            assert!(!owned(bridge, std::process::id()));

            // An existing region must not be replaced or overlapped.
            assert_ne!(SetWindowRgn(bridge, Some(CreateRectRgn(0, 0, 900, height)), false), 0);
            assert!(!folders.arrange(root, bridge, tab));
            assert_eq!(bounds(root, tab), Some(original));
            assert_eq!(clip_of(bridge).unwrap().right, 900);
            DestroyWindow(root).unwrap();
        }
    }
}
