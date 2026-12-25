//! Explorer paints its capacity bars as part of the folder view. Only
//! recolour a blue run followed by the empty track, never a low-space warning.
use super::*;
use smooth_core::color::Color;

fn blue(p: u32) -> bool {
    let [b, g, r, _] = p.to_le_bytes();
    b >= 160 && g >= 75 && b.saturating_sub(g) >= 24 && g.saturating_sub(r) >= 35
}

fn track(p: u32) -> bool {
    let [b, g, r, _] = p.to_le_bytes();
    r.abs_diff(g) <= 10 && g.abs_diff(b) <= 10
}

fn bars(data: &[u32], width: usize, scale: usize) -> Vec<RECT> {
    let mut result = Vec::new();
    let height = data.len() / width;
    for y in (0..height).step_by(4) {
        let row = &data[y * width..][..width];
        let mut x = 0;
        while x < width {
            if !blue(row[x]) {
                x += 5;
                continue;
            }
            let mut left = x;
            while left > 0 && blue(row[left-1]) { left -= 1; }
            while x < width && blue(row[x]) { x += 1; }
            if !(6..=240 * scale).contains(&(x - left)) || x + 8 >= width || !row[x..x+8].iter().all(|&p| track(p)) {
                continue;
            }
            let solid = |i: usize| {
                let r = &data[i * width..][..width];
                blue(r[left]) && blue(r[x-1]) && !blue(r[x]) && blue(r[(left+x)/2])
            };
            if y >= 4 && solid(y-4) { continue; }
            let mut top = y;
            let mut end = y+1;
            while top > 0 && solid(top-1) { top -= 1; }
            while end < height && solid(end) { end += 1; }
            if (5..=18 * scale).contains(&(end-top)) && x-left >= end-top && top > 0 && end < height &&
                (left..x).all(|i| !blue(data[(top-1)*width+i]) && !blue(data[end*width+i])) {
                result.push(RECT { left: left as _, right: x as _, top: top as _, bottom: end as _ });
            }
        }
    }
    result
}

fn view() -> Option<HWND> {
    let id = foreground();
    let h = hwnd(id);
    if class(h) != "CabinetWClass" || !["This PC", "Этот компьютер", "Ten komputer"].iter().any(|name| title(id).starts_with(name)) {
        return None;
    }
    unsafe extern "system" fn find(child: HWND, param: LPARAM) -> BOOL {
        if class(child) == "DirectUIHWND" && unsafe { IsWindowVisible(child).as_bool() } {
            let mut p = unsafe { GetParent(child) };
            while let Ok(parent) = p {
                if class(parent) == "SHELLDLL_DefView" {
                    unsafe { *(param.0 as *mut HWND) = child };
                    return false.into();
                }
                p = unsafe { GetParent(parent) };
            }
        }
        true.into()
    }
    let mut child = HWND::default();
    unsafe { let _ = EnumChildWindows(Some(h), Some(find), LPARAM(&mut child as *mut _ as isize)); }
    (!child.is_invalid()).then_some(child)
}

#[derive(Default)]
pub struct DriveBars(Option<(HWND, u32)>);

impl DriveBars {
    pub fn update(&mut self, colour: Option<Color>) {
        let next = colour.and_then(|c| view().map(|h| (h, accent::colours(c)[0])));
        if self.0 != next {
            if let Some((h, _)) = self.0.take() {
                unsafe { let _ = InvalidateRect(Some(h), None, false); }
            }
            self.0 = next;
        }
        let Some((h, rgb)) = next else { return };
        unsafe {
            let mut rect = RECT::default();
            if GetClientRect(h, &mut rect).is_err() { return; }
            let (w, height) = (rect.right, rect.bottom);
            if w < 100 || height < 20 || w.saturating_mul(height) > 12_000_000 { return; }
            let dc = GetDC(Some(h));
            if dc.is_invalid() { return; }
            let mem = CreateCompatibleDC(Some(dc));
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as _, biWidth: w, biHeight: -height,
                    biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            if let Ok(bitmap) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
                let old = SelectObject(mem, bitmap.into());
                if BitBlt(mem, 0, 0, w, height, Some(dc), 0, 0, SRCCOPY).is_ok() && GdiFlush().as_bool() {
                    let pixels = std::slice::from_raw_parts(bits.cast::<u32>(), (w * height) as usize);
                    let brush = CreateSolidBrush(COLORREF(rgb));
                    for r in bars(pixels, w as usize, GetDpiForWindow(h).div_ceil(96).max(1) as usize) {
                        FillRect(dc, &r, brush);
                    }
                    let _ = DeleteObject(brush.into());
                }
                SelectObject(mem, old);
                let _ = DeleteObject(bitmap.into());
            }
            let _ = DeleteDC(mem);
            ReleaseDC(Some(h), dc);
        }
    }
}

impl Drop for DriveBars {
    fn drop(&mut self) { self.update(None); }
}

#[test]
fn keep_the_empty_track_and_low_space_warning() {
    let mut data = vec![0xeeeeee; 200 * 64];
    for y in 5..14 {
        data[y*200+10..y*200+120].fill(0x0078d7);
        data[(y+30)*200+10..(y+30)*200+190].fill(0xd02020);
    }
    let found = bars(&data, 200, 1);
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].left, found[0].right, found[0].top, found[0].bottom), (10,120,5,14));
}
