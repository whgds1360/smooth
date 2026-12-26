use super::*;
use smooth_core::color::Color;
use smooth_core::config::Look;

const PARTS: [DWMWINDOWATTRIBUTE; 3] = [DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR];
const SELECTION: [SYS_COLOR_INDEX; 2] = [COLOR_HIGHLIGHT, COLOR_HOTLIGHT];

pub(super) fn colours(c: Color) -> [u32; 3] {
    let byte = |v: f32| (v * 255.0).round() as u32;
    let rgb = byte(c.r) | byte(c.g) << 8 | byte(c.b) << 16;
    [rgb, rgb, if c.luminance() > 0.179 { 0 } else { 0xffffff }]
}

pub(super) fn get(h: HWND, part: DWMWINDOWATTRIBUTE) -> Option<u32> {
    let mut value = 0u32;
    unsafe { DwmGetWindowAttribute(h, part, &mut value as *mut _ as _, 4).ok()? };
    Some(value)
}

pub(super) fn set(h: HWND, part: DWMWINDOWATTRIBUTE, value: u32) -> bool {
    unsafe { DwmSetWindowAttribute(h, part, &value as *const _ as _, 4).is_ok() }
}

struct Frame {
    pid: u32,
    before: [Option<u32>; 3],
    applied: [u32; 3],
}

impl Frame {
    fn restore(&self, h: HWND) {
        for (i, part) in PARTS.into_iter().enumerate() {
            if let Some(old) = self.before[i] {
                if get(h, part).is_none_or(|v| v == self.applied[i]) {
                    set(h, part, old);
                }
            }
        }
    }
}

#[derive(Default)]
pub struct Accents {
    command: command::CommandColour,
    frames: HashMap<isize, Frame>,
    selection: Option<([u32; 2], u32)>,
}

pub fn explorer_colour(look: &Look, fallback: Color) -> Color {
    if let Some(chosen) = Color::parse(&look.accent) {
        return chosen;
    }
    let mut argb = 0;
    let mut opaque = BOOL::default();
    if unsafe { DwmGetColorizationColor(&mut argb, &mut opaque) }.is_ok() {
        smooth_core::color::rgb(argb & 0x00ffffff)
    } else {
        fallback
    }
}

impl Accents {
    fn selection(&mut self, next: Option<u32>) {
        if self.selection.map(|(_, applied)| applied) == next {
            return;
        }
        let current = SELECTION.map(|index| unsafe { GetSysColor(index) });
        let mut original = current;
        if let Some((saved, applied)) = self.selection {
            for i in 0..2 {
                if current[i] == applied {
                    original[i] = saved[i];
                }
            }
        }
        let target = next.map_or(original, |v| [v; 2]);
        let indices = SELECTION.map(|index| index.0);
        if current == target || unsafe { SetSysColors(2, indices.as_ptr(), target.map(COLORREF).as_ptr()).is_ok() } {
            self.selection = next.map(|v| (original, v));
        }
    }

    pub fn sync(&mut self, look: &Look, wallpaper: Color, transparency: bool) {
        let accent = Color::parse(&look.accent).unwrap_or(wallpaper);
        let values = colours(accent);
        // Let Windows draw the title and its text over the native backdrop.
        let explorer = [colours(explorer_colour(look, wallpaper))[0], DWMWA_COLOR_DEFAULT, DWMWA_COLOR_DEFAULT];
        let frame_colours = |h| if opacity::wanted(&class(h), true, false) { explorer } else { values };
        self.selection(look.accent_selection.then_some(values[0]));
        self.command.sync(look.accent_console.then_some(values[0]), transparency && look.transparent_console);
        let wanted = |h| opacity::wanted(&class(h), look.accent_explorer, look.accent_console);
        self.frames.retain(|&id, frame| {
            let h = hwnd(id);
            if pid(h) != frame.pid {
                return false;
            }
            if wanted(h) && frame.applied == frame_colours(h) {
                // A new tab can reset the caption without replacing its HWND.
                for (i, part) in PARTS.into_iter().enumerate() {
                    if frame.before[i].is_some() && get(h, part) == Some(DWMWA_COLOR_DEFAULT) {
                        set(h, part, frame.applied[i]);
                    }
                }
                return true;
            }
            frame.restore(h);
            false
        });
        if !look.accent_explorer && !look.accent_console {
            return;
        }
        for h in opacity::targets(look.accent_explorer, look.accent_console) {
            if self.frames.contains_key(&id(h)) || !wanted(h) {
                continue;
            }
            let values = frame_colours(h);
            let mut before = [None; 3];
            for (i, part) in PARTS.into_iter().enumerate() {
                if values[i] == DWMWA_COLOR_DEFAULT || (i == 2 && before[1].is_none()) {
                    continue;
                }
                let old = get(h, part).unwrap_or(DWMWA_COLOR_DEFAULT);
                if set(h, part, values[i]) {
                    before[i] = Some(old);
                }
            }
            self.frames.insert(id(h), Frame { pid: pid(h), before, applied: values });
        }
    }
}

impl Drop for Accents {
    fn drop(&mut self) {
        self.selection(None);
        for (&id, frame) in &self.frames {
            let h = hwnd(id);
            if pid(h) == frame.pid {
                frame.restore(h);
            }
        }
    }
}

#[test]
fn native_byte_order_and_caption_contrast() {
    use smooth_core::color::rgb;
    assert_eq!(colours(rgb(0x7aa2f7)), [0xf7a27a, 0xf7a27a, 0]);
    assert_eq!(colours(rgb(0x080910))[2], 0xffffff);
}
