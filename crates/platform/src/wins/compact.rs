//! The Windows 11 header combines tabs, navigation and commands in one
//! XAML island. Extend the folder view over just the last row.
use super::*;

#[derive(Default)]
pub struct CompactFolders(HashMap<isize, Layout>);

struct Layout {
    root: isize,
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
    if dpi == 0 || !(px(130)..=px(142)).contains(&(header.bottom - header.top))
        || (header.left - tab.left).abs() > 2 || (header.right - tab.right).abs() > 2
        || tab.bottom <= header.bottom {
        return None;
    }
    Some(header.bottom - px(48))
}

fn position(h: HWND, r: RECT, top: i32) -> bool {
    unsafe {
        SetWindowPos(h, None, r.left, top, r.right - r.left, r.bottom - top,
            SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS).is_ok()
    }
}

impl Layout {
    fn restore(&self, tab: HWND) {
        let root = hwnd(self.root);
        if pid(tab) != self.owner || unsafe { GetParent(tab) }.ok() != Some(root) { return; }
        if let Some(r) = bounds(root, tab) {
            if r.top == self.applied && r.bottom > self.original {
                position(tab, r, self.original);
            }
        }
    }
}

impl CompactFolders {
    fn arrange(&mut self, root: HWND, bridge: HWND, tab: HWND) -> bool {
        let (Some(header), Some(r)) = (bounds(root, bridge), bounds(root, tab)) else { return false };
        let Some(top) = row(header, r, unsafe { GetDpiForWindow(root) }) else { return false };
        if let Some(old) = self.0.get(&id(tab)) {
            if old.root == id(root) && old.owner == pid(tab) && r.top == old.applied {
                return old.applied == top;
            }
        }
        if r.top != header.bottom || !position(tab, r, top) { return false; }
        self.0.insert(id(tab), Layout { root: id(root), owner: pid(tab), applied: top, original: r.top });
        true
    }

    pub fn sync(&mut self, enabled: bool) {
        let mut keep = Vec::new();
        if enabled {
            unsafe {
                let mut after = None;
                while let Ok(root) = FindWindowExW(None, after, w!("CabinetWClass"), None) {
                    after = Some(root);
                    if !IsWindowVisible(root).as_bool() || IsIconic(root).as_bool() { continue; }
                    let Ok(bridge) = FindWindowExW(Some(root), None, w!("Microsoft.UI.Content.DesktopChildSiteBridge"), None) else { continue };
                    if !IsWindowVisible(bridge).as_bool() { continue; }
                    let mut prev = None;
                    while let Ok(tab) = FindWindowExW(Some(root), prev, w!("ShellTabWindowClass"), None) {
                        prev = Some(tab);
                        if IsWindowVisible(tab).as_bool() && self.arrange(root, bridge, tab) {
                            keep.push(id(tab));
                        }
                    }
                }
            }
        }
        self.0.retain(|&key, old| {
            if keep.contains(&key) { return true; }
            old.restore(hwnd(key));
            false
        });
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
        for scale in [1, 2, 3] {
            let header = RECT { top: 2 * scale, bottom: 136 * scale, left: 0, right: 1123 };
            let tab = RECT { top: header.bottom, bottom: 700, ..header };
            assert_eq!(row(header, tab, 96 * scale as u32), Some(88 * scale));
            assert_eq!(row(RECT { bottom: 88 * scale, ..header }, tab, 96 * scale as u32), None);
        }
    }

    #[test]
    fn moving_the_view_keeps_navigation_and_restores_the_original_bounds() {
        unsafe {
            let root = CreateWindowExW(WS_EX_TOOLWINDOW, w!("STATIC"), None, WS_POPUP, -30000, -30000, 1123, 674, None, None, None, None).unwrap();
            let dpi = GetDpiForWindow(root) as i32;
            let height = (134 * dpi + 48) / 96;
            let child = |top, size| CreateWindowExW(Default::default(), w!("STATIC"), None, WS_CHILD | WS_VISIBLE, 0, top, 1123, size, Some(root), None, None, None).unwrap();
            let bridge = child(2, height);
            let tab = child(height + 2, 674 - height - 2);
            let mut folders = CompactFolders::default();
            let original = bounds(root, tab).unwrap();
            for _ in 0..3 {
                assert!(folders.arrange(root, bridge, tab));
                assert_eq!(bounds(root, tab), Some(RECT { top: original.top - (48 * dpi + 48) / 96, ..original }));
            }
            folders.sync(false);
            assert_eq!(bounds(root, tab), Some(original));
            DestroyWindow(root).unwrap();
        }
    }
}
