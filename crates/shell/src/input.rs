//! The mouse and the keyboard.
use crate::acts::At;
use crate::app::{App, Tick};
use crate::overlay::{Cargo, Panel, Slot};
use crate::state::*;
use crate::surface::{Place, Poke};
use crate::ui::Role;
use crate::uia::Ask;
use crate::views::topic;
use crate::win::{self, Button, Ev};
use smooth_core::config::{BarAlign, Edge, Island, StatusGroup};
use smooth_core::edit::{Move, TextBox};
use smooth_core::i18n::tr;
use smooth_core::layout::{drop_index, move_item};
use smooth_core::{rect, Rect};
use smooth_platform::{audio, clipboard, keys, util, wins};
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

#[derive(Clone, Copy)]
pub struct IslandDrag {
    island: Island,
    start_y: f32,
    offset: f32,
    pivot: f32,
    loose: bool,
}

/// What the held mouse button is doing. Screens are given by their input window.
pub enum Grab {
    ScrollThumb(Slot, f32),
    None,
    /// Pressed on a place; it counts when released on the same one.
    Press {
        win: isize,
        slot: Slot,
        place: Place,
        label: String,
        button: Button,
        x: f32,
        y: f32,
        drag: Option<String>,
        take: Option<u64>,
    },
    /// The slider and its box, and whether it is one of the thick ones.
    Slide(Slide, Rect, bool, f32),
    Text(Field, Slot),
    Settings(f32, f32),
    /// An app being moved along the bar.
    App(String, isize),
    Island(IslandDrag),
    Row(Island),
    Group,
    Pin(isize),
    /// A window hanging on the pointer by its picture.
    Window,
}

/// Pointer travel that turns a click into a drag.
const APP_DRAG: f32 = 5.0;
const ISLAND_DRAG: f32 = 9.0;
const TAKE_DRAG: f32 = 6.0;
/// A click on a preview may be a hurried one.
const WINDOW_DRAG: f32 = 14.0;
/// How far one notch of the wheel scrolls.
const NOTCH: f32 = 92.0;

impl App {
    fn index(&self, win: isize) -> Option<usize> {
        self.screens.iter().position(|s| s.input == win)
    }

    pub fn input(&mut self, e: Ev) {
        match e {
            Ev::Move(h, x, y) => self.moved(h, x, y),
            Ev::Leave(h) => {
                // Automatic checks only pretend to have a pointer, so Windows says it is not here.
                if matches!(self.grab, Grab::None) && !self.run.hands_off {
                    if let Some(n) = self.index(h) {
                        self.point(n, None);
                    }
                }
            }
            Ev::Press(h, b, x, y) => self.press(h, b, x, y),
            Ev::Release(h, b, x, y) => self.release(h, b, x, y),
            // Letting go ourselves also reports this, perhaps after the next press.
            Ev::Lost if !win::captured() => self.let_go(),
            Ev::Wheel(h, d, x, y) => self.wheel(h, d, x, y),
            Ev::Key(k) => self.key_down(k),
            Ev::Char(c) => self.typed(c),
            _ => {}
        }
    }

    // The mouse.

    /// The pointer moved on screen `n`; if the bar is away, see whether it is being called.
    fn at_the_edge(&mut self, n: usize) {
        // What is full screen has the edge to itself: a video has buttons there, and in a game the
        // pointer goes anywhere without being seen.
        let edge = self.pointer_edge(&self.screens[n]);
        if !self.screens[n].side.hidden_at(edge) || self.waiting(Tick::Reveal) || (self.covered.contains(&self.screens[n].m.id) && !self.start_edges(self.screens[n].m.id)) {
            return;
        }
        // The entire popup receives mouse movement, including the calendar and its notes field.
        let s = &self.screens[n];
        let pointer = self.pointer();
        if !self.st.cfg.bar.occupied(edge) || !s.on_edge_strip(edge, pointer) || !self.at_edge(s) || self.revealed == Some((s.m.id, edge)) {
            return;
        }
        let x = s.point(pointer.0 - s.m.x, 0).0;
        self.screens[n].touched(edge, self.motion, x);
        self.after(Tick::Reveal, 30);
    }
    fn moved(&mut self, h: isize, x: i32, y: i32) {
        let Some(n) = self.index(h) else { return };
        let pos = (self.screens[n].m.x + x, self.screens[n].m.y + y);
        self.last = pos;
        if self.switch_cursor.is_some() && pointer_moved(&mut self.switch_cursor, pos) && matches!(self.hover, Some((_, Slot::Sheet, _))) {
            // Re-evaluate hover if a synthetic move already cached the spot under the still cursor.
            self.hover = None;
        }
        if matches!(self.grab, Grab::Window) {
            return self.haul();
        }
        self.at_the_edge(n);
        let (x, y) = self.screens[n].point(x, y);
        match &self.grab {
            Grab::None => {
                self.point(n, Some((x, y)));
                self.point_clip();
            }
            Grab::Press { slot, place, x: px, y: py, take: Some(id), button: Button::Left, .. } => {
                if (x - px).hypot(y - py) > TAKE_DRAG {
                    let (id, slot, place, scale) = (*id, *slot, *place, self.screens[n].scale);
                    self.grab = Grab::None;
                    self.squeeze(n, slot, false);
                    self.feel(n, slot, place, None);
                    self.point(n, None);
                    self.take_out(id, scale);
                }
            }
            Grab::Press { slot, place, x: px, y: py, drag, button, .. } => {
                let far = (x - px).hypot(y - py);
                if *button != Button::Left {
                    return;
                }
                match (slot, drag.clone()) {
                    (_, Some(id)) if far > APP_DRAG && self.screens[n].surface(*slot).is_some_and(|s| s.what == What::Start) => {
                        let (slot, place) = (*slot, *place);
                        self.hide_tip();
                        self.feel(n, slot, place, None);
                        self.grab = Grab::Pin(h);
                        self.st.moving_pin = Some((id, self.pin_at(n, x, y)));
                        self.dirty |= topic::VIEW;
                    }
                    (Slot::Pop, _) if far > APP_DRAG => {
                        let place = *place;
                        if let Some(group) = self.screens[n].spot(Slot::Pop, place).and_then(|(s, _)| s.status_group) {
                            self.feel(n, Slot::Pop, place, None);
                            self.grab = Grab::Group;
                            self.st.moving_group = Some((group, self.group_at(n, x, y).unwrap_or(group)));
                            self.dirty |= topic::VIEW;
                        } else if let Some(i) = self.screens[n].spot(Slot::Pop, place).and_then(|(s, _)| s.island) {
                            self.feel(n, Slot::Pop, place, None);
                            self.grab = Grab::Row(i);
                            self.st.moving_row = Some(i);
                            self.st.row_target = self.row_at(n, x, y);
                            self.dirty |= topic::VIEW;
                        }
                    }
                    (Slot::Bar(Island::Apps), Some(key)) if far > APP_DRAG => {
                        let place = *place;
                        self.hide_tip();
                        if let Some(What::Windows(owner)) = self.panel() {
                            let same = owner == &key && self.shown.panel.as_ref().is_some_and(|p| p.monitor == self.screens[n].m.id);
                            self.cancel(Tick::Unhover);
                            if !same {
                                self.close(false);
                            }
                        }
                        self.feel(n, Slot::Bar(Island::Apps), place, None);
                        self.grab = Grab::App(key, h);
                        self.drag_app(n, x);
                    }
                    (Slot::Bar(i), None) if far > ISLAND_DRAG && matches!(self.panel(), None | Some(What::Windows(_))) => {
                        let i = *i;
                        let center = self.screens[n].surface(Slot::Bar(i)).map_or(*px, |s| s.rect.cx());
                        let drag = IslandDrag { island: i, start_y: *py, offset: center - *px, pivot: center, loose: false };
                        let place = *place;
                        self.hide_tip();
                        // A click-opened preview may still be up when the drag starts.
                        if matches!(self.panel(), Some(What::Windows(_))) {
                            self.cancel(Tick::Unhover);
                            self.close(false);
                        }
                        self.squeeze(n, Slot::Bar(i), false);
                        self.feel(n, Slot::Bar(i), place, None);
                        self.drag_island(n, x, y, drag);
                        self.aside();
                    }
                    (Slot::Pop, None) if far > WINDOW_DRAG && matches!(self.panel(), Some(What::Windows(_))) => {
                        let (place, px, py) = (*place, *px, *py);
                        let Some((Act::Window(win), r)) = self.screens[n].spot(Slot::Pop, place).map(|(s, r)| (s.act.clone(), r)) else { return };
                        let home = self.screens[n].nest(&self.st).unwrap_or_default();
                        self.feel(n, Slot::Pop, place, None);
                        self.close(false);
                        self.point(n, None);
                        // An earlier press does not count.
                        util::pressed(VK_ESCAPE);
                        self.grab = Grab::Window;
                        self.shown.cargo = Some(Cargo { win, at: self.last, grip: (px - r.x, py - r.y), home, to: None });
                        self.haul();
                    }
                    _ => {}
                }
            }
            Grab::ScrollThumb(slot, offset) => {
                let (slot, offset) = (*slot, *offset);
                let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| {
                    let what = s.what.clone();
                    s.page.drag_thumb(cx, &what, y - s.rect.y - offset)
                });
            }
            Grab::Slide(s, r, thick, initial_scale) => {
                let x = x * self.screens[n].scale / *initial_scale;
                let (s, r, thick) = (s.clone(), *r, *thick);
                self.slide(&s, r, thick, x);
            }
            Grab::Settings(dx, dy) => {
                self.shown.settings_pos = Some((x - dx, y - dy));
                self.dirty |= topic::VIEW;
            }
            Grab::Text(f, slot) => {
                let (f, slot) = (*f, *slot);
                self.place_caret(n, slot, f, x, true);
            }
            Grab::Group => {
                if let Some((group, old)) = self.st.moving_group {
                    let target = self.group_at(n, x, y).unwrap_or(group);
                    if target != old {
                        self.st.moving_group = Some((group, target));
                        self.dirty |= topic::VIEW;
                    }
                }
            }
            Grab::Row(_) => {
                let target = self.row_at(n, x, y);
                if self.st.row_target != target {
                    self.st.row_target = target;
                    self.dirty |= topic::VIEW;
                }
            }
            Grab::Pin(_) => self.preview_pin(n, x, y),
            Grab::App(..) => self.drag_app(n, x),
            Grab::Island(drag) => {
                self.drag_island(n, x, y, *drag);
            }
            Grab::Window => {}
        }
    }

    /// The window on the pointer follows it, and where it would go is marked.
    pub fn haul(&mut self) {
        let Some(mut c) = self.shown.cargo else { return };
        // The keyboard belongs to another program, so nobody tells us about its keys.
        self.later(Tick::Haul, 60);
        if util::pressed(VK_ESCAPE) || !wins::exists(c.win) {
            win::capture(None);
            return self.let_go();
        }
        c.at = self.last;
        let (x, y) = c.at;
        let glass = |s: &crate::overlay::Overlay| {
            let (x, y) = s.point(x - s.m.x, y - s.m.y);
            s.hit(&self.st, x, y).is_some()
        };
        let back = c.home.contains(x as f32, y as f32) || self.screens.iter().any(glass);
        c.to = if back { None } else { wins::landing(c.win, x, y) };
        self.shown.cargo = Some(c);
        if self.dirty == 0 {
            // Nothing else has changed, so there is no need to look at everything.
            self.aside();
            for s in &mut self.screens {
                if s.haul(&self.st, self.motion, Some(&c), 0).is_err() {
                    self.dirty |= topic::VIEW;
                }
            }
        }
    }
    fn drop_window(&mut self) {
        self.dirty |= topic::VIEW;
        let Some((win, to)) = self.shown.cargo.take().and_then(|c| Some((c.win, c.to?))) else { return };
        if wins::move_to(win, &to) {
            if !self.run.hands_off {
                wins::front(win);
            }
            self.after(Tick::Windows, 200);
        } else {
            self.say(tr("This window stays where it is"), tr("It runs as administrator, so Windows does not let others move it."));
        }
    }

    /// The pointer is at a point of screen `n`, or has left it.
    pub fn point(&mut self, n: usize, at: Option<(f32, f32)>) {
        let win = self.screens[n].input;
        let hit = at.and_then(|(x, y)| self.screens[n].hit(&self.st, x, y)).map(|(s, p)| (win, s, p));
        // A neighbouring icon can slide under a stationary pointer.
        if self.dismissed_preview_at.is_some_and(|p| p != self.pointer()) {
            self.dismissed_preview_at = None;
        }
        let hit = hit.filter(|(_, slot, _)| self.dismissed_preview_at.is_none() || *slot != Slot::Bar(Island::Apps));
        self.pointer = at.map(|(x, y)| (win, x, y));
        let over_apps = matches!(hit, Some((_, Slot::Bar(Island::Apps), _)));
        if hit == self.hover {
            if let (true, Some((x, _))) = (over_apps, at) {
                self.screens[n].lens_to(x);
            }
            return;
        }
        let was = std::mem::replace(&mut self.hover, hit);
        // Another surface than before: that one loses its highlight.
        if let Some((w, slot, _)) = was.filter(|w| hit.is_none_or(|h| (h.0, h.1) != (w.0, w.1))) {
            if let Some(k) = self.index(w) {
                let _ = self.screens[k].with(&self.st, self.motion, slot, |cx, s| s.page.hover(cx, None));
                if let Slot::Bar(i) = slot {
                    self.screens[k].lift(&self.st, i, false, self.motion);
                }
                if slot == Slot::Bar(Island::Apps) {
                    self.screens[k].magnify(None, self.motion);
                }
            }
        }
        if let Some((_, slot, place)) = hit {
            let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.hover(cx, place));
            if let (Slot::Bar(i), true) = (slot, was.is_none_or(|w| (w.0, w.1) != (win, slot))) {
                self.screens[n].lift(&self.st, i, true, self.motion);
            }
            if over_apps && !matches!(was, Some((w, Slot::Bar(Island::Apps), _)) if w == win) {
                self.screens[n].magnify(at.map(|a| a.0), self.motion);
            }
        }
        let spot = hit.and_then(|(_, s, p)| self.screens[n].spot(s, p?)).map(|(s, _)| s.clone());
        win::text_cursor(spot.as_ref().is_some_and(|s| s.role == Role::Field));
        // Pointing chooses in the switcher only after the cursor has moved.
        if let (Some(What::Switcher), Some(Act::Window(w))) = (self.panel(), spot.as_ref().map(|s| &s.act)) {
            if self.switch_cursor.is_none() {
                if let Some(i) = self.st.switch.iter().position(|x| x == w).filter(|i| *i != self.st.selected) {
                    self.st.selected = i;
                    self.dirty |= topic::VIEW;
                }
            }
        }
        self.previews(hit, spot.map(|s| (s.act, s.tip)));
    }

    /// Tooltips, and pictures of an app's windows when pointing at it.
    fn previews(&mut self, hit: Option<(isize, Slot, Option<Place>)>, spot: Option<(Act, Option<String>)>) {
        self.hide_tip();
        // Whoever has just called the bar is still looking for something, not pointing at it.
        let calling = self.revealed.is_some() && self.screens.iter().any(|s| self.at_edge(s));
        let rest = if calling { 1000 } else { 450 };
        let windows = match &spot {
            Some((Act::App(id), _)) if matches!(hit, Some((_, Slot::Bar(_), _))) => self.st.tasks.iter().find(|t| t.id == *id).filter(|t| !t.windows.is_empty()).map(|t| t.id.clone()),
            _ => None,
        };
        if self.soft && self.panel() == Some(&What::Languages) {
            return;
        }
        if self.soft {
            let slot = hit.map(|h| h.1);
            if let Some(What::Windows(current)) = self.panel() {
                if let Some(ms) = preview_close_delay(slot, windows.is_some()) {
                    self.after(Tick::Unhover, ms);
                } else {
                    let switch = windows.as_ref().is_some_and(|id| id != current);
                    self.cancel(Tick::Unhover);
                    if switch {
                        self.after(Tick::Tip, 60);
                    }
                }
            } else if slot == Some(Slot::Pop) || matches!(slot, Some(Slot::Bar(i)) if self.panel().and_then(crate::overlay::anchor_island) == Some(i)) {
                self.cancel(Tick::Unhover);
            } else {
                self.after(Tick::Unhover, 260);
            }
            if windows.is_none() && spot.as_ref().is_some_and(|s| s.1.is_some()) {
                self.after(Tick::Tip, rest);
            }
        } else if self.shown.panel.is_none() && matches!(spot, Some((Act::Open(What::Shot), _))) {
            // Long enough for a pointer that only passes by.
            self.after(Tick::Tip, 140);
        } else if windows.is_some() && self.shown.panel.is_none() || windows.is_none() && spot.is_some_and(|s| s.1.is_some()) {
            self.after(Tick::Tip, rest);
        }
    }
    fn hide_tip(&mut self) {
        self.cancel(Tick::Tip);
        if self.shown.tip.take().is_some() {
            self.dirty |= topic::VIEW;
        }
    }
    /// The pointer has rested on something long enough.
    pub fn show_tip(&mut self) {
        let Some((win, slot, Some(place))) = self.hover else { return };
        let Some(n) = self.index(win) else { return };
        if !matches!(self.grab, Grab::None) || self.shown.menu.is_some() {
            return;
        }
        let Some((s, r)) = self.screens[n].spot(slot, place).map(|(s, r)| (s.clone(), r)) else { return };
        let mon = self.screens[n].m.id;
        if let (Act::App(id), Slot::Bar(_)) = (&s.act, slot) {
            if self.st.tasks.iter().any(|t| t.id == *id && !t.windows.is_empty()) {
                if self.soft || self.shown.panel.is_none() {
                    self.open_soft(What::Windows(id.clone()), mon, r);
                }
                return;
            }
        }
        if matches!(s.act, Act::Open(What::Shot)) && self.shown.panel.is_none() {
            return self.open_soft(What::Shot, mon, r);
        }
        if let Some(t) = s.tip.filter(|t| !t.is_empty()) {
            if self.soft {
                self.close(false);
            }
            self.shown.tip = Some(Panel { what: What::Tip(t), monitor: mon, from: r });
            self.dirty |= topic::VIEW;
        }
    }

    fn press(&mut self, h: isize, button: Button, x: i32, y: i32) {
        let Some(n) = self.index(h) else { return };
        if matches!(self.grab, Grab::Window) {
            // Any other button means "never mind".
            win::capture(None);
            return self.let_go();
        }
        let (x, y) = self.screens[n].point(x, y);
        self.point(n, Some((x, y)));
        self.hide_tip();
        self.show_focus(None);
        let hit = self.screens[n].hit(&self.st, x, y);
        if self.shown.menu.is_some() && !matches!(hit, Some((Slot::Menu, _))) {
            self.close_menu();
            // The menu was in the way of whatever is under it: this click only closed it.
            return;
        }
        let Some((slot, place)) = hit else { return };
        if button == Button::Left {
            if let Some(offset) = self.screens[n].surface(slot).and_then(|s| {
                let (lx, ly) = s.local(x, y)?;
                s.page.grab_thumb(lx, ly)
            }) {
                self.grab = Grab::ScrollThumb(slot, offset);
                win::capture(Some(h));
                return;
            }
        }
        let Some((spot, r)) = place.and_then(|p| self.screens[n].spot(slot, p)).map(|(s, r)| (s.clone(), r)) else {
            if button == Button::Left && slot == Slot::Pop {
                if let Some(s) = self.screens[n].surface(slot).filter(|s| matches!(s.what, What::Settings(_)) && y < s.rect.y + 56.0) {
                    self.grab = Grab::Settings(x - s.rect.x, y - s.rect.y);
                    win::capture(Some(h));
                    return;
                }
            }
            // On an empty part of the bar the right button still means the bar's menu.
            if self.is_island(n, slot) && button == Button::Right {
                self.open_menu(What::Menu(Menu::Bar), self.screens[n].m.id, x, y);
            } else {
                self.set_field(self.home_field());
            }
            return;
        };
        let place = place.unwrap();
        // A tray right-click hands focus over on release, after the click is confirmed.
        if button != Button::Right || !matches!(spot.alt, Act::TrayMenu(_)) {
            self.resume_tray_input(h);
        }
        // Using a panel that opened by itself makes it stay, and gives it the keyboard.
        if self.soft && button == Button::Left && matches!(spot.act, Act::Field(_)) {
            self.keep_open(h);
        }
        win::capture(Some(h));
        self.grab = match (&spot.act, button) {
            (Act::Slide(s), Button::Left) => {
                let thick = spot.r.h > 26.0;
                let initial_scale = self.screens[n].scale;
                self.slide(s, r, thick, x);
                Grab::Slide(s.clone(), r, thick, initial_scale)
            }
            (Act::Field(f), Button::Left) => {
                self.set_field(Some(*f));
                self.place_caret(n, slot, *f, x, win::held(VK_SHIFT));
                Grab::Text(*f, slot)
            }
            _ => {
                if button == Button::Left && matches!(slot, Slot::Bar(_)) {
                    self.squeeze(n, slot, true);
                }
                self.feel(n, slot, place, Some((x, y)));
                Grab::Press { win: h, slot, place, label: spot.label.clone(), button, x, y, drag: spot.drag.clone(), take: spot.take }
            }
        };
    }
    /// What was pressed gives way and lights up at that point; `None` when it is let go.
    fn feel(&mut self, n: usize, slot: Slot, place: Place, at: Option<(f32, f32)>) {
        let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| {
            s.page.press(cx, place, at.map(|(x, y)| (x - s.rect.x, y - s.rect.y)))?;
            match s.page.spot(place).and_then(|p| p.pic.as_ref()) {
                Some(key) => s.page.poke(cx, key, if at.is_some() { Poke::Down } else { Poke::Up }),
                None => Ok(()),
            }
        });
    }
    /// A panel that has grown out of an island takes its place, but is not the bar.
    fn is_island(&self, n: usize, slot: Slot) -> bool {
        matches!(slot, Slot::Bar(_)) && matches!(self.screens[n].surface(slot).map(|s| &s.what), Some(What::Island(_)))
    }
    /// The glass gives way a little under the finger.
    fn squeeze(&mut self, n: usize, slot: Slot, down: bool) {
        let on = if down { self.motion.feedback() } else { self.motion.bounce() };
        let island = matches!(self.screens[n].surface(slot).map(|s| &s.what), Some(What::Island(i)) if *i != Island::Apps);
        // Letting go always counts, whatever the island has become since.
        if !down || island && !self.motion.reduced {
            let _ = self.screens[n].with(&self.st, self.motion, slot, |_, s| s.glass.press(down, on));
        }
    }

    fn pin_at(&self, n: usize, x: f32, y: f32) -> Option<String> {
        let screen = &self.screens[n];
        let (slot, place) = screen.hit(&self.st, x, y)?;
        if screen.surface(slot)?.what != What::Start {
            return None;
        }
        screen.spot(slot, place?)?.0.drag.clone()
    }

    fn preview_pin(&mut self, n: usize, x: f32, y: f32) {
        let target = self.pin_at(n, x, y);
        if let Some((_, old)) = &mut self.st.moving_pin {
            if *old != target {
                *old = target;
                self.dirty |= topic::VIEW;
            }
        }
    }

    fn group_at(&self, n: usize, x: f32, y: f32) -> Option<StatusGroup> {
        let screen = &self.screens[n];
        let (Slot::Pop, Some(place)) = screen.hit(&self.st, x, y)? else { return None };
        screen.spot(Slot::Pop, place)?.0.status_group
    }

    fn row_at(&self, n: usize, x: f32, y: f32) -> Option<RowTarget> {
        let s = self.screens[n].surface(Slot::Pop)?;
        if s.what != What::Settings(Page::Advanced) {
            return None;
        }
        s.page.row_target(x - s.rect.x, y - s.rect.y)
    }

    fn clear_row(&mut self) {
        self.st.moving_row = None;
        self.st.row_target = None;
        self.dirty |= topic::VIEW;
    }

    fn release(&mut self, h: isize, button: Button, x: i32, y: i32) {
        let Some(n) = self.index(h) else { return };
        if matches!(self.grab, Grab::Window) {
            self.moved(h, x, y);
        }
        let (x, y) = self.screens[n].point(x, y);
        let monitor = self.screens[n].m.id;
        let grab = std::mem::replace(&mut self.grab, Grab::None);
        win::capture(None);
        match grab {
            Grab::Press { win, slot, place, label, button: b, .. } if win == h && b == button => {
                self.squeeze(n, slot, false);
                self.feel(n, slot, place, None);
                let hit = self.screens[n].hit(&self.st, x, y);
                let Some((spot, from)) = self.screens[n].spot(slot, place).map(|(s, r)| (s.clone(), r)) else { return };
                // The page may have changed in the meantime; then this is a different button.
                if hit != Some((slot, Some(place))) || spot.label != label {
                    return;
                }
                let at = At { monitor, slot, from, x, y };
                match button {
                    Button::Left => {
                        let opening = matches!(slot, Slot::Bar(_)) && matches!(spot.act, Act::Open(_) | Act::Toggle(_));
                        self.act(spot.act, at);
                        if opening && self.shown.panel.is_some() && self.shown.menu.is_none() {
                            self.shown.panel_click = Some((x, y));
                        }
                    }
                    Button::Right => {
                        // The menu is about this one, so the card next to the results should be too.
                        if let Act::Result(i) = spot.act {
                            self.st.selected = i;
                            self.dirty |= topic::SEARCH;
                        }
                        let act = match (&spot.alt, slot) {
                            (Act::None, _) if self.is_island(n, slot) => Act::Open(What::Menu(Menu::Bar)),
                            (Act::TrayMenu(i), _) if win::held(VK_SHIFT) => match self.st.tray.get(*i).map(smooth_platform::tray::owner_pid) {
                                Some(p) if !smooth_platform::wins::is_shell(p) => Act::Open(What::Menu(Menu::Tray(p))),
                                _ => spot.alt,
                            },
                            _ => spot.alt,
                        };
                        self.act(act, at);
                    }
                    Button::Middle => match spot.act {
                        Act::App(id) => self.act(Act::NewWindow(id), at),
                        Act::Window(w) => self.act(Act::CloseWindow(w), at),
                        _ => {}
                    },
                }
            }
            Grab::Press { slot, place, .. } => {
                self.squeeze(n, slot, false);
                self.feel(n, slot, place, None);
            }
            Grab::ScrollThumb(..) => self.hover = None,
            Grab::Slide(s, ..) => self.slide_end(&s),
            Grab::Group => {
                self.dirty |= topic::VIEW;
                let source = self.st.moving_group.take().map(|pair| pair.0);
                if let (Button::Left, Some(from), Some(to)) = (button, source, self.group_at(n, x, y)) {
                    self.set(|c| {
                        if from == StatusGroup::Microphone && from != to {
                            c.bar.separate_mic = true;
                        }
                        let groups = &mut c.bar.status_order;
                        let index = |g| groups.iter().position(|x| *x == g);
                        if let (Some(i), Some(j)) = (index(from), index(to)) {
                            move_item(groups, i, j);
                        }
                    });
                }
            }
            Grab::Row(i) => {
                self.clear_row();
                if let Some(t) = self.row_at(n, x, y).filter(|t| button == Button::Left && t.row != Some(i)) {
                    self.set(|c| c.bar.drop_row(i, t.edge, t.row, t.after));
                }
            }
            Grab::Pin(win) => {
                self.dirty |= topic::VIEW;
                let dragged = self.st.moving_pin.take();
                if win == h && button == Button::Left {
                    if let (Some((source, _)), Some(target)) = (dragged, self.pin_at(n, x, y)) {
                        let mut pins = crate::views::start::pinned(&self.st);
                        if crate::views::start::reorder(&mut pins, &source, &target) {
                            self.set(|c| c.bar.start_pins = Some(pins));
                        }
                    }
                }
            }
            Grab::App(id, _) => self.drop_app(n, &id),
            Grab::Island(drag) => {
                self.shown.held = None;
                self.shown.row_preview.clear();
                if drag.loose {
                    let edge = if y < self.screens[n].ctx.h * 0.5 { Edge::Top } else { Edge::Bottom };
                    let (_, plan) = self.detached_layout(n, drag.island, x + drag.offset, Some(edge));
                    if let Some((order, target)) = plan {
                        self.commit_island(drag.island, edge, order, target);
                    }
                }
                self.aside();
                self.dirty |= topic::VIEW;
            }
            Grab::Window => self.drop_window(),
            _ => {}
        }
        // What was pressed may have taken the bar off this screen.
        if let Some(n) = self.screens.iter().position(|s| s.m.id == monitor) {
            self.point(n, Some((x, y)));
        }
    }
    /// The button was released where we could not see it.
    pub fn let_go(&mut self) {
        match std::mem::replace(&mut self.grab, Grab::None) {
            Grab::None => {}
            Grab::Press { win, slot, place, .. } => {
                if let Some(n) = self.index(win) {
                    self.squeeze(n, slot, false);
                    self.feel(n, slot, place, None);
                }
            }
            Grab::ScrollThumb(..) => self.hover = None,
            Grab::Slide(s, ..) => self.slide_end(&s),
            Grab::Group => {
                self.st.moving_group = None;
                self.dirty |= topic::VIEW;
            }
            Grab::Row(_) => self.clear_row(),
            Grab::Pin(_) => {
                self.st.moving_pin = None;
                self.dirty |= topic::VIEW;
            }
            Grab::App(id, win) => {
                if let Some(n) = self.index(win) {
                    self.drop_app(n, &id);
                }
            }
            Grab::Island(..) => {
                self.shown.held = None;
                self.shown.row_preview.clear();
                self.aside();
                self.dirty |= topic::VIEW;
            }
            Grab::Window => {
                self.shown.cargo = None;
                self.dirty |= topic::VIEW;
            }
            Grab::Text(..) | Grab::Settings(..) => {}
        }
    }

    fn slide(&mut self, s: &Slide, r: Rect, thick: bool, x: f32) {
        let v = if thick { (x - r.x - r.h / 2.0) / (r.w - r.h) } else { (x - r.x) / r.w };
        self.slide_to(s, v.clamp(0.0, 1.0));
    }
    pub fn slide_to(&mut self, s: &Slide, v: f32) {
        match s {
            Slide::Mic => {
                self.st.sound.input.volume = v;
                let _ = self.to.audio.send(audio::Cmd::Mic(v));
                self.dirty |= topic::SOUND;
            }
            Slide::WallRgb(..) | Slide::WallpaperField(_) | Slide::WallpaperVolume | Slide::WallpaperSpeed | Slide::WallpaperFps => {
                let lib = &mut self.st.library;
                if let Some(p) = lib.player.as_mut() {
                    match s {
                        Slide::WallpaperVolume => {
                            p.options.volume = (100. * v).round() as u8;
                            p.options.muted = false;
                            lib.sounding = true;
                        }
                        Slide::WallpaperSpeed => {
                            lib.draft.get_or_insert(p.options).speed = 25 + (175. * v).round() as i32;
                            lib.editing = true;
                        }
                        Slide::WallpaperFps => {
                            lib.draft.get_or_insert(p.options).fps = 1 + (239. * v).round() as i32;
                            lib.editing = true;
                        }
                        Slide::WallRgb(i, n) => {
                            if let Some(f) = p.fields.get_mut(*i) {
                                f.channel(*n, v);
                                lib.editing = true;
                            }
                        }
                        Slide::WallpaperField(i) => {
                            if let Some(f) = p.fields.get_mut(*i) {
                                f.slide(v);
                                lib.editing = true;
                            }
                        }
                        _ => {}
                    }
                    self.dirty |= topic::WALL;
                    self.later(Tick::FrameFlush, if matches!(s, Slide::WallpaperVolume) { 80 } else { 320 });
                }
            }
            Slide::Volume => {
                if self.st.sound.muted && v > 0.0 {
                    let _ = self.to.audio.send(audio::Cmd::ToggleMute);
                }
                (self.st.sound.volume, self.st.sound.muted) = (v, false);
                let _ = self.to.audio.send(audio::Cmd::Volume(v));
                self.dirty |= topic::SOUND;
            }
            Slide::App(exe) => {
                for x in self.st.sound.sessions.iter_mut().filter(|x| x.exe == *exe) {
                    x.volume = v;
                    x.muted = false;
                }
                let _ = self.to.audio.send(audio::Cmd::Session(exe.clone(), v));
                self.dirty |= topic::SOUND;
            }
            Slide::Brightness(m) => {
                for x in self.st.screens.iter_mut().filter(|x| x.monitor == *m) {
                    x.level = v;
                }
                let _ = self.to.light.send(smooth_platform::power::Cmd::Set(*m, v));
                self.dirty |= topic::SOUND;
            }
            Slide::Seek => {
                if let Some(t) = &mut self.st.track {
                    (t.position, t.at) = (t.duration * v as f64, Instant::now());
                    self.dirty |= topic::MEDIA;
                }
            }
            Slide::Scale => self.set(|c| c.general.size = smooth_core::config::Size::from_position(v)),
            Slide::TrayScale => self.set(|c| c.bar.tray_size = smooth_core::config::Size::from_position(v)),
            Slide::Tint => self.set(|c| c.look.tint = 0.3 + 0.65 * v),
        }
    }
    fn slide_end(&mut self, s: &Slide) {
        if matches!(s, Slide::WallpaperVolume | Slide::WallpaperSpeed | Slide::WallpaperFps | Slide::WallRgb(..) | Slide::WallpaperField(_)) {
            self.later(Tick::FrameFlush, 0);
        }
        // A song is moved once, when the finger lifts.
        if let (Slide::Seek, Some(t)) = (s, &self.st.track) {
            let _ = self.to.media.send(smooth_platform::media::Cmd::Seek(t.position));
        }
    }

    fn drag_app(&mut self, n: usize, x: f32) {
        let Grab::App(id, _) = &self.grab else { return };
        let id = id.clone();
        if let Some(p) = self.shown.panel.as_mut().filter(|p| p.monitor == self.screens[n].m.id && matches!(&p.what, What::Windows(owner) if owner == &id)) {
            p.from.x = x - p.from.w * 0.5;
            self.dirty |= topic::ISLAND_LAYOUT;
        }
        let scale = self.screens[n].scale;
        let _ = self.screens[n].with(&self.st, self.motion, Slot::Bar(Island::Apps), |_, s| {
            s.page.held = Some(id.clone());
            s.page.carry(&id, x - s.rect.x, scale)
        });
        // The others make room.
        let Some(s) = self.screens[n].surface(Slot::Bar(Island::Apps)) else { return };
        let centres: Vec<(String, f32)> = s.page.out.spots.iter().filter_map(|p| Some((p.drag.clone()?, p.r.cx() + s.rect.x))).collect();
        let Some(from) = centres.iter().position(|c| c.0 == id) else { return };
        let to = drop_index(&centres.iter().map(|c| c.1).collect::<Vec<_>>(), from, x);
        if to != from {
            let place = |st: &State, k: &str| st.order.iter().position(|o| o == k);
            if let (Some(a), Some(b)) = (place(&self.st, &id), place(&self.st, &centres[to].0)) {
                move_item(&mut self.st.order, a, b);
                self.windows();
            }
        }
    }
    fn drop_app(&mut self, n: usize, _id: &str) {
        let _ = self.screens[n].with(&self.st, self.motion, Slot::Bar(Island::Apps), |_, s| s.page.held = None);
        self.dirty |= topic::APPS;
        let pins: Vec<String> = self.st.order.iter().filter(|o| self.st.pins().contains(o)).cloned().collect();
        if pins != self.st.pins() {
            self.set(|c| c.bar.pins = Some(pins));
        }
    }
    fn drag_island(&mut self, n: usize, x: f32, y: f32, mut drag: IslandDrag) {
        let i = drag.island;
        let x = x + drag.offset;
        let edge = self.st.cfg.bar.edge_of(i);
        let (dy, loose) = magnetic_pull(edge, y - drag.start_y, drag.loose);
        drag.loose = loose;
        let direction = reorder_direction(&mut drag.pivot, x);
        self.grab = Grab::Island(drag);
        self.shown.held = Some((i, x, dy, self.screens[n].m.id));
        if loose {
            let near = preview_edge(y, self.screens[n].ctx.h);
            self.shown.row_preview = self.detached_layout(n, i, x, near).0;
        }
        self.dirty |= topic::ISLAND_LAYOUT;
        if !loose && direction != 0.0 {
            self.align_island(n, i, x, edge, direction);
        }
    }

    fn detached_layout(&self, n: usize, held: Island, x: f32, edge: Option<Edge>) -> (Vec<(Island, f32)>, Option<(Vec<Island>, BarAlign)>) {
        let screen = &self.screens[n];
        let mut places: Vec<_> = screen.bar.iter().map(|(i, s)| (*i, s.rect)).collect();
        let plan = preview_rows(&self.st.cfg.bar, screen.ctx.w, &mut places, held, x, edge);
        let preview = places.into_iter().filter(|p| p.0 != held).map(|(i, r)| (i, r.x)).collect();
        (preview, plan)
    }

    fn drop_group(&self, n: usize, i: Island, x: f32, edge: Edge) -> BarAlign {
        let screen = &self.screens[n];
        let bar = &self.st.cfg.bar;
        let current = bar.align(i);
        let same_row = || screen.bar.iter().filter(|b| b.0 != i && bar.edge_of(b.0) == edge);
        // Keep a packed group reorderable even when it extends past a zone boundary.
        let over = same_row().find(|b| x >= b.1.rect.x && x < b.1.rect.right()).map(|b| bar.align(b.0));
        magnetic_group(x, screen.ctx.w, current, over)
    }

    fn align_island(&mut self, n: usize, i: Island, x: f32, edge: Edge, direction: f32) {
        let target = self.drop_group(n, i, x, edge);
        let bar = &self.st.cfg.bar;
        let current = bar.align(i);
        let mut group: Vec<_> = self.screens[n].bar.iter().filter(|b| b.0 != i && bar.edge_of(b.0) == edge && bar.align(b.0) == target).collect();
        group.sort_by(|a, b| a.1.rect.x.total_cmp(&b.1.rect.x));
        let mut order = bar.order.clone();
        if !group.is_empty() {
            let index = if direction != 0.0 && target == current {
                let old = order.iter().position(|o| *o == i).unwrap_or(order.len());
                let before = group.iter().filter(|b| order[..old].contains(&b.0)).count();
                let width = self.screens[n].surface(Slot::Bar(i)).map_or(0.0, |s| s.rect.w);
                let neighbours: Vec<_> = group.iter().map(|b| b.1.rect).collect();
                let index = overlap_index(&neighbours, before, x, width, direction);
                if index == before {
                    return;
                }
                index
            } else {
                group.partition_point(|b| b.1.rect.cx() <= x)
            };
            order.retain(|o| *o != i);
            let next = group.get(index);
            let at = match next {
                Some(b) => order.iter().position(|o| *o == b.0),
                None => order.iter().position(|o| *o == group.last().unwrap().0).map(|p| p + 1),
            };
            order.insert(at.unwrap_or(order.len()), i);
        }
        self.commit_island(i, edge, order, target);
    }

    fn commit_island(&mut self, i: Island, edge: Edge, order: Vec<Island>, target: BarAlign) {
        let bar = &self.st.cfg.bar;
        let current = bar.align(i);
        let switched = edge != bar.edge_of(i);
        if switched {
            self.set(|c| {
                c.bar.edges.insert(i, edge);
                c.bar.order = order;
                c.bar.alignment.insert(i, target);
            });
        } else if target != current || order != bar.order {
            // Same row: only permute entries. Avoid repainting every icon on each swap.
            self.st.cfg.bar.order = order;
            self.st.cfg.bar.alignment.insert(i, target);
            self.unsaved.config = true;
            self.after(Tick::Save, 400);
            self.dirty |= topic::ISLAND_LAYOUT;
        }
    }

    pub fn expand_search(&mut self) {
        self.st.search_expanded = true;
        self.set_field(Some(Field::Search));
        self.dirty |= topic::SEARCH;
    }
    fn wheel(&mut self, h: isize, delta: i32, x: i32, y: i32) {
        let Some(n) = self.index(h) else { return };
        let (x, y) = self.screens[n].point(x, y);
        let Some((slot, place)) = self.screens[n].hit(&self.st, x, y) else { return };
        if let Some((s, value)) = place.and_then(|p| self.screens[n].spot(slot, p)).and_then(|(s, _)| match &s.act {
            Act::Slide(slide) => Some((slide.clone(), s.value)),
            Act::MusicVolume(exe) if !exe.is_empty() => Some((Slide::App(exe.clone()), s.value)),
            _ => None,
        }) {
            let accumulated = delta + self.slider_wheel.take().filter(|(old, _)| *old == s).map_or(0, |(_, d)| d);
            self.slider_wheel = Some((s.clone(), accumulated % 120));
            let steps = accumulated / 120;
            if steps != 0 {
                let range = match s {
                    Slide::Scale | Slide::TrayScale => 42.0,
                    Slide::Tint => 65.0,
                    _ => 100.0,
                };
                self.slide_to(&s, (value + steps as f32 / range).clamp(0.0, 1.0));
                self.slide_end(&s);
            }
            return;
        }
        self.slider_wheel = None;
        if delta < 0 && !self.st.search_expanded && !self.st.draft(Field::Search).trim().is_empty() && self.screens[n].surface(slot).is_some_and(|s| s.what == What::Start) {
            return self.expand_search();
        }
        let bar = matches!(self.screens[n].surface(slot).map(|s| &s.what), Some(What::Island(Island::Status)));
        if bar {
            // Fine wheels send many small steps.
            self.turned += delta;
            let steps = self.turned / 60;
            if steps != 0 {
                self.turned -= steps * 60;
                self.volume(steps);
            }
            return;
        }
        let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| {
            let what = s.what.clone();
            s.page.scroll(cx, &what, -delta as f32 / 120.0 * NOTCH)
        });
        self.hover = None;
        if matches!(self.grab, Grab::Pin(_)) {
            return self.preview_pin(n, x, y);
        }
        self.point(n, Some((x, y)));
        self.point_clip();
    }
    /// Louder or quieter, and show how much.
    pub fn volume(&mut self, steps: i32) {
        let _ = self.to.audio.send(audio::Cmd::Step(steps));
        self.st.sound.volume = (self.st.sound.volume + steps as f32 / 100.0).clamp(0.0, 1.0);
        if steps > 0 {
            self.st.sound.muted = false;
        }
        self.volume_shown();
    }
    fn volume_shown(&mut self) {
        self.st.volume_until = Some(Instant::now() + Duration::from_millis(1500));
        self.dirty |= topic::SOUND | topic::PILL;
    }

    // Text.

    /// The field that has the caret when nothing else does.
    fn home_field(&self) -> Option<Field> {
        match self.panel()? {
            What::Start => Some(Field::Search),
            What::Clips => Some(Field::Clips),
            _ => None,
        }
    }
    pub fn set_field(&mut self, f: Option<Field>) {
        if self.st.field == f {
            return;
        }
        self.commit_field();
        self.st.field = f;
        if let Some(f) = f {
            self.st.drafts.entry(f).or_default();
        }
        self.dirty |= topic::EDIT;
    }
    fn place_caret(&mut self, n: usize, slot: Slot, f: Field, x: f32, select: bool) {
        let Some((left, size)) = self.screens[n].surface(slot).and_then(|s| s.page.edit(f).map(|(r, q)| (r.x + s.rect.x, q))) else { return };
        let sh = self.gfx.shared.clone();
        let Some(t) = self.st.drafts.get_mut(&f) else { return };
        let shown = if f == Field::WifiPassword { "•".repeat(t.len()) } else { t.text.clone() };
        t.place(sh.char_at(&shown, size, 400, x - left), select);
        self.dirty |= topic::EDIT;
    }
    /// Typing into a field; `true` when it changed the text.
    fn edit_key(&mut self, f: Field, k: VIRTUAL_KEY, ctrl: bool, shift: bool) -> bool {
        let host = self.link_host();
        let t = self.st.drafts.entry(f).or_default();
        let before = t.text.clone();
        match k {
            VK_LEFT => t.go(if ctrl { Move::WordLeft } else { Move::Left }, shift),
            VK_RIGHT => t.go(if ctrl { Move::WordRight } else { Move::Right }, shift),
            VK_HOME => t.go(Move::Start, shift),
            VK_END => t.go(Move::End, shift),
            VK_BACK => t.delete(if ctrl { Move::WordLeft } else { Move::Left }),
            VK_DELETE => t.delete(if ctrl { Move::WordRight } else { Move::Right }),
            VK_A if ctrl => t.select_all(),
            VK_C | VK_X | VK_INSERT if ctrl => {
                let s = t.selected();
                // A password is never copied out.
                if !s.is_empty() && f != Field::WifiPassword {
                    clipboard::write(host, &clipboard::Clip::Text(s));
                    if k == VK_X {
                        t.insert("");
                    }
                }
            }
            VK_V if ctrl => {
                if let Some(clipboard::Clip::Text(s)) = clipboard::read(host) {
                    if matches!(f, Field::GridColumns | Field::GridRows | Field::TrayColumns | Field::TrayRows) {
                        if matches!(s.trim().as_bytes(), [b'1'..=b'9']) {
                            *t = TextBox::new(s.trim());
                        }
                    } else {
                        t.insert(&s);
                    }
                }
            }
            _ => return false,
        }
        self.dirty |= topic::EDIT;
        self.st.drafts[&f].text != before
    }
    pub fn typed(&mut self, c: char) {
        if c.is_control() || win::held(VK_CONTROL) && !win::held(VK_MENU) {
            return;
        }
        if self.shown.menu.is_some() {
            return;
        }
        if self.st.field.is_none() {
            self.set_field(self.home_field());
        }
        let Some(f) = self.st.field else { return };
        self.show_focus(None);
        if matches!(f, Field::GridColumns | Field::GridRows | Field::TrayColumns | Field::TrayRows) {
            if !matches!(c, '1'..='9') {
                return;
            }
            self.st.drafts.insert(f, TextBox::new(&c.to_string()));
        } else {
            self.st.drafts.entry(f).or_default().insert(c.encode_utf8(&mut [0; 4]));
        }
        self.dirty |= topic::EDIT;
        self.edited(f);
    }
    /// The text of a field is different now.
    pub fn edited(&mut self, f: Field) {
        match f {
            Field::GridColumns | Field::GridRows | Field::TrayColumns | Field::TrayRows => {
                if let Ok(value @ 1..=9) = self.st.draft(f).parse::<usize>() {
                    self.set(|c| {
                        if matches!(f, Field::TrayColumns | Field::TrayRows) {
                            c.bar.tray_auto = false;
                            if f == Field::TrayColumns {
                                c.bar.tray_columns = value;
                            } else {
                                c.bar.tray_rows = value;
                            }
                            return;
                        }
                        c.bar.start_grid = smooth_core::config::StartGrid::Manual;
                        if f == Field::GridColumns {
                            c.bar.grid_columns = value;
                        } else {
                            c.bar.grid_rows = value;
                        }
                    });
                }
            }
            Field::Search => {
                if self.st.draft(f).trim().is_empty() {
                    self.st.search_expanded = false;
                }
                (self.st.results, self.st.selected) = (crate::search::results(&self.st, self.st.draft(f)), 0);
                self.later(Tick::Files, 120);
                self.dirty |= topic::SEARCH;
            }
            Field::Town => self.later(Tick::Towns, 350),
            Field::Filter => self.filter_switcher(),
            Field::Clips => self.first_clip(),
            _ => {}
        }
    }

    // The keyboard.

    fn key_down(&mut self, k: u16) {
        if matches!(self.grab, Grab::Pin(_) | Grab::Group) && VIRTUAL_KEY(k) == VK_ESCAPE {
            self.let_go();
            win::capture(None);
            return;
        }
        let k = VIRTUAL_KEY(k);
        let (ctrl, shift) = (win::held(VK_CONTROL), win::held(VK_SHIFT));
        if self.shown.panel.is_none() && self.shown.menu.is_none() {
            return;
        }
        let menu = self.shown.menu.is_some();
        let searching = self.panel() == Some(&What::Start) && !self.st.draft(Field::Search).trim().is_empty();
        match k {
            VK_ESCAPE if menu => return self.close_menu(),
            VK_ESCAPE => {
                match self.st.field {
                    Some(f) if !self.st.draft(f).is_empty() && matches!(f, Field::Search | Field::Filter | Field::Clips) => {
                        self.st.drafts.insert(f, TextBox::default());
                        self.dirty |= topic::EDIT;
                        self.edited(f);
                    }
                    Some(Field::WifiPassword) => {
                        self.set_field(None);
                        self.forget_password();
                        self.dirty |= topic::VIEW;
                    }
                    _ => self.close(true),
                }
                return;
            }
            _ if self.clips_key(k, ctrl) => return,
            VK_TAB => return self.step(if shift { -1 } else { 1 }),
            VK_UP | VK_DOWN if menu => return self.step(if k == VK_UP { -1 } else { 1 }),
            VK_UP | VK_DOWN if searching && self.focus.is_none() => {
                if !self.st.search_expanded {
                    self.expand_search();
                }
                let n = self.st.results.len().min(crate::views::start::ROWS);
                if n > 0 {
                    self.st.selected = (self.st.selected + if k == VK_UP { n - 1 } else { 1 }) % n;
                    self.dirty |= topic::SEARCH;
                }
                return;
            }
            VK_RETURN if self.focus.is_none() => {
                if searching {
                    let hit = self.st.results.get(self.st.selected).cloned();
                    if let Some(h) = hit {
                        let admin = h.more.iter().find(|m| ctrl && matches!(m.2, Act::Admin(_))).map(|m| m.2.clone());
                        self.act(admin.unwrap_or(h.act), self.keyboard());
                    }
                } else if let Some(f) = self.st.field {
                    self.submit(f);
                } else if let Some(What::Welcome(n)) = self.panel() {
                    let next = if *n < 2 { Act::Open(What::Welcome(n + 1)) } else { Act::Close };
                    self.act(next, self.keyboard());
                }
                return;
            }
            VK_RETURN | VK_SPACE if self.focus.is_some() => return self.press_focus(false),
            VK_APPS | VK_F10 if (k == VK_APPS || shift) && !menu => return self.press_focus(true),
            _ => {}
        }
        if let (Some(f), None) = (self.st.field, self.focus) {
            if self.edit_key(f, k, ctrl, shift) {
                self.edited(f);
            }
            if !matches!(k, VK_UP | VK_DOWN) {
                return;
            }
        }
        match k {
            VK_LEFT | VK_RIGHT if self.nudge(if k == VK_LEFT { -0.05 } else { 0.05 }) => {}
            VK_LEFT => self.go(-1.0, 0.0),
            VK_RIGHT => self.go(1.0, 0.0),
            VK_UP => self.go(0.0, -1.0),
            VK_DOWN => self.go(0.0, 1.0),
            _ => {}
        }
    }
    /// An action started from the keyboard happens on the open panel.
    pub fn keyboard(&self) -> At {
        let monitor = self.shown.panel.as_ref().map_or(self.st.monitor, |p| p.monitor);
        let r = self.screens.iter().find(|s| s.m.id == monitor).and_then(|s| s.island(Island::Status)).unwrap_or_default();
        At { monitor, slot: Slot::Pop, from: r, x: r.cx(), y: r.y }
    }
    /// The surface that has the keyboard.
    pub fn front(&self) -> Option<(usize, Slot)> {
        let p = self.shown.menu.as_ref().or(self.shown.panel.as_ref())?;
        let n = self.screens.iter().position(|s| s.m.id == p.monitor)?;
        let slot = [Slot::Menu, Slot::Sheet, Slot::Pop].into_iter().find(|s| self.screens[n].surface(*s).is_some());
        Some((n, slot?))
    }
    /// Move the focus along the reading order.
    fn step(&mut self, by: isize) {
        let Some((n, slot)) = self.front() else { return };
        let Some(s) = self.screens[n].surface(slot) else { return };
        let all = s.page.order();
        if all.is_empty() {
            return;
        }
        let now = self.focus.filter(|f| f.1 == slot).and_then(|f| all.iter().position(|p| *p == f.2));
        let next = match now {
            Some(i) => (i as isize + by).rem_euclid(all.len() as isize) as usize,
            None if by < 0 => all.len() - 1,
            // From a field to what comes after it.
            None => {
                let field = self.st.field.and_then(|f| all.iter().position(|p| matches!(s.page.spot(*p).map(|s| &s.act), Some(Act::Field(g)) if *g == f)));
                field.map_or(0, |i| (i + 1) % all.len())
            }
        };
        self.focus_on(n, slot, all[next]);
    }
    /// Move the focus to the nearest place in a direction.
    fn go(&mut self, dx: f32, dy: f32) {
        let Some((n, slot)) = self.front() else { return };
        let Some(s) = self.screens[n].surface(slot) else { return };
        let all: Vec<(Place, Rect)> = s.page.order().into_iter().filter_map(|p| Some((p, s.page.place(p)?))).collect();
        let here = match self.focus.filter(|f| f.1 == slot).and_then(|f| s.page.place(f.2)) {
            Some(r) => r,
            None => match self.st.field.and_then(|f| s.page.edit(f)) {
                Some((r, _)) => r,
                None => return self.step(1),
            },
        };
        let best = all
            .into_iter()
            .filter_map(|(p, r)| {
                let (ox, oy) = (r.cx() - here.cx(), r.cy() - here.cy());
                let (along, across) = if dx != 0.0 { (ox * dx, (oy.abs() - (r.h + here.h) / 2.0).max(0.0)) } else { (oy * dy, (ox.abs() - (r.w + here.w) / 2.0).max(0.0)) };
                let edge = if dx != 0.0 { along - (r.w + here.w) / 2.0 } else { along - (r.h + here.h) / 2.0 };
                (edge > -4.0 && along > 1.0).then(|| (p, edge.max(0.0) + across * 3.0 + if dx != 0.0 { oy.abs() } else { ox.abs() } * 0.2))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((p, _)) = best {
            self.focus_on(n, slot, p);
        }
    }
    fn focus_on(&mut self, n: usize, slot: Slot, p: Place) {
        let act = self.screens[n].spot(slot, p).map(|s| s.0.act.clone());
        if let Some(Act::Field(f)) = act {
            // A field shows its own caret.
            self.show_focus(None);
            self.set_field(Some(f));
            return;
        }
        if self.st.field.is_some() && self.st.field != self.home_field() {
            self.set_field(None);
        }
        self.show_focus(Some((self.screens[n].input, slot, p)));
    }
    pub fn show_focus(&mut self, f: Option<(isize, Slot, Place)>) {
        if f.is_none() && self.focus.is_none() {
            return;
        }
        if let Some((w, slot, _)) = self.focus.filter(|o| f.is_none_or(|n| (n.0, n.1) != (o.0, o.1))) {
            if let Some(n) = self.index(w) {
                let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.focus(cx, &s.what.clone(), None));
            }
        }
        self.focus = f;
        if let Some((w, slot, p)) = f {
            if let Some(n) = self.index(w) {
                let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.focus(cx, &s.what.clone(), Some(p)));
                self.focus_name = self.screens[n].spot(slot, p).map(|s| s.0.label.clone()).unwrap_or_default();
            }
        }
        crate::uia::focused(self);
    }
    fn press_focus(&mut self, menu: bool) {
        let Some((w, slot, p)) = self.focus else { return };
        let Some(n) = self.index(w) else { return };
        let Some((s, r)) = self.screens[n].spot(slot, p).map(|(s, r)| (s.clone(), r)) else { return };
        // Shift+F10 opens the normal menu, never the Shift+right click action (End task).
        let act = if menu { s.alt } else { s.act };
        let (x, y) = if matches!(act, Act::Tray(_) | Act::TrayMenu(_)) { r.center_point() } else { (r.x, r.bottom()) };
        self.act(act, At { monitor: self.screens[n].m.id, slot, from: r, x, y });
    }
    /// Arrow keys on a slider change it.
    fn nudge(&mut self, by: f32) -> bool {
        let Some((w, slot, p)) = self.focus else { return false };
        let Some(n) = self.index(w) else { return false };
        let Some((Act::Slide(s), v)) = self.screens[n].spot(slot, p).map(|(s, _)| (s.act.clone(), s.value)) else { return false };
        self.slide_to(&s, (v + by).clamp(0.0, 1.0));
        self.slide_end(&s);
        true
    }
    /// After repainting: places have new numbers or are gone, and pages may be new.
    pub fn check_focus(&mut self) {
        // A list changed under its chrome: a place kept by number would be another control.
        let swapped: Vec<(isize, Slot)> = self.screens.iter_mut().flat_map(|s| s.swapped().into_iter().map(move |slot| (s.input, slot))).collect();
        if let Some((w, slot, p)) = self.focus.filter(|f| swapped.contains(&(f.0, f.1))) {
            // The tab that was pressed is still there, and the keyboard goes on from it.
            let name = self.index(w).and_then(|n| self.screens[n].spot(slot, p)).map(|s| s.0.label.as_str());
            if name != Some(self.focus_name.as_str()) {
                self.show_focus(None);
            }
        }
        if self.hover.is_some_and(|h| swapped.contains(&(h.0, h.1))) {
            self.hover = None;
        }
        if std::mem::take(&mut self.focus_tray) && matches!(self.panel(), Some(What::Quick(Quick::Main | Quick::Tray))) && self.shown.menu.is_none() {
            if let Some((n, slot)) = self.front() {
                let p = self.screens[n].surface(slot).and_then(|s| first_tray(s.page.order().into_iter().filter_map(|p| Some((p, &s.page.spot(p)?.act)))));
                if let Some(p) = p {
                    self.focus_on(n, slot, p);
                }
            }
        } else if let Some((w, slot, p)) = self.focus {
            let there = self.index(w).is_some_and(|n| self.screens[n].spot(slot, p).is_some());
            self.show_focus(there.then_some((w, slot, p)));
        }
        if let (Some((w, x, y)), Grab::None) = (self.pointer, &self.grab) {
            if let Some(n) = self.index(w) {
                let over = self.hover;
                let hit = self.screens[n].hit(&self.st, x, y).map(|(s, p)| (w, s, p));
                if hit == over {
                    if let Some((_, slot, place)) = over {
                        let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.hover(cx, place));
                    }
                } else {
                    self.point(n, Some((x, y)));
                }
            }
        }
        if self.st.field.is_some() {
            if let Some((n, slot)) = self.front() {
                let s = &self.screens[n];
                if let Some(r) = s.surface(slot).and_then(|f| Some(f.page.caret()?.offset(f.rect.x, f.rect.y))) {
                    let r = crate::surface::px(r, s.scale);
                    win::caret(s.input, r.x as i32, r.y as i32, r.h as i32);
                }
            }
        }
    }

    // Keys pressed anywhere, from the hook.

    pub fn key(&mut self, k: keys::Key) {
        use keys::Key;
        let toggle = |a: &mut App, w: What| {
            if a.panel() == Some(&w) && !a.soft {
                a.close(true)
            } else {
                a.open(w, Some(a.here()), None)
            }
        };
        match k {
            Key::CycleLayout(win) => self.cycle_layout(Some(win)),
            Key::Win => {
                if self.shown.panel.is_some() && !self.soft && self.panel() != Some(&What::Start) {
                    self.close(true)
                } else {
                    toggle(self, What::Start)
                }
            }
            Key::Search => toggle(self, What::Start),
            Key::Clips => toggle(self, What::Clips),
            Key::Quick => toggle(self, What::Quick(Quick::Main)),
            Key::Tray => {
                let q = if self.st.cfg.bar.order.contains(&Island::Tray) { Quick::Tray } else { Quick::Main };
                self.open(What::Quick(q), Some(self.here()), None);
                // The icons only have places once Quick settings has been painted.
                self.focus_tray = true;
            }
            Key::App(n, new) => {
                if let Some(id) = self.st.tasks.get(n).map(|t| t.id.clone()) {
                    self.act(if new { Act::NewWindow(id) } else { Act::App(id) }, self.keyboard());
                }
            }
            Key::VolumeUp => self.volume(2),
            Key::VolumeDown => self.volume(-2),
            Key::Mute => {
                let _ = self.to.audio.send(audio::Cmd::ToggleMute);
                self.st.sound.muted ^= true;
                self.volume_shown();
            }
            Key::Switch(back) => {
                if self.st.switch.is_empty() {
                    self.windows();
                    self.switch_all = self.st.wins.iter().map(|w| w.hwnd).collect();
                    self.st.switch = self.switch_all.clone();
                    self.st.selected = 0;
                    self.st.drafts.remove(&Field::Filter);
                    // A quick press switches at once, without showing anything.
                    self.after(Tick::Switcher, 90);
                }
                self.choose(if back { -1 } else { 1 });
            }
            Key::SwitchKey(k) => self.switch_key(VIRTUAL_KEY(k)),
            Key::SwitchDone => {
                let to = self.st.switch.get(self.st.selected).copied();
                self.end_switch();
                if let Some(h) = to {
                    wins::activate(h);
                }
            }
        }
    }
    fn choose(&mut self, by: isize) {
        let n = self.st.switch.len();
        if n > 0 {
            self.st.selected = (self.st.selected as isize + by).rem_euclid(n as isize) as usize;
            self.dirty |= topic::VIEW;
        }
    }
    pub fn open_switcher(&mut self) {
        if keys::SWITCHING.load(Relaxed) && !self.switch_all.is_empty() {
            self.open(What::Switcher, Some(self.here()), None);
        }
    }
    pub fn end_switch(&mut self) {
        self.cancel(Tick::Switcher);
        keys::SWITCHING.store(false, Relaxed);
        self.st.switch.clear();
        self.switch_all.clear();
        if self.panel() == Some(&What::Switcher) {
            self.close(false);
        }
    }
    fn switch_key(&mut self, k: VIRTUAL_KEY) {
        let filter = !self.st.draft(Field::Filter).is_empty();
        match k {
            VK_ESCAPE => return self.end_switch(),
            VK_LEFT => return self.choose(-1),
            VK_RIGHT => return self.choose(1),
            VK_UP | VK_DOWN => return self.go_switcher(if k == VK_UP { -1.0 } else { 1.0 }),
            VK_DELETE => {
                if let Some(h) = self.st.switch.get(self.st.selected).copied() {
                    wins::close(h);
                    self.st.switch.retain(|x| *x != h);
                    self.switch_all.retain(|x| *x != h);
                    self.st.selected = self.st.selected.min(self.st.switch.len().saturating_sub(1));
                    self.dirty |= topic::VIEW;
                }
                return;
            }
            VK_RETURN => return self.key(keys::Key::SwitchDone),
            VIRTUAL_KEY(0x31..=0x39) if !filter => {
                let i = (k.0 - VK_1.0) as usize;
                if i < self.st.switch.len() {
                    self.st.selected = i;
                    self.key(keys::Key::SwitchDone);
                }
                return;
            }
            VK_BACK => self.st.drafts.entry(Field::Filter).or_default().delete(Move::Left),
            _ => {
                let c = unsafe { char::from_u32(MapVirtualKeyW(k.0 as u32, MAPVK_VK_TO_CHAR) & 0xffff) };
                let Some(c) = c.filter(|c| c.is_alphanumeric() || *c == ' ') else { return };
                self.st.drafts.entry(Field::Filter).or_default().insert(&c.to_lowercase().to_string());
            }
        }
        self.filter_switcher();
    }
    /// One row up or down.
    fn go_switcher(&mut self, dy: f32) {
        let Some((n, slot)) = self.front() else { return };
        let Some(s) = self.screens[n].surface(slot) else { return };
        let Some(here) = s.page.out.spots.get(self.st.selected).map(|s| s.r) else { return };
        let best = s.page.out.spots.iter().enumerate().filter(|(_, s)| (s.r.y - here.y) * dy > 1.0).min_by(|a, b| {
            let d = |r: &Rect| (r.y - here.y).abs() * 10.0 + (r.cx() - here.cx()).abs();
            d(&a.1.r).total_cmp(&d(&b.1.r))
        });
        if let Some((i, _)) = best {
            self.st.selected = i;
            self.dirty |= topic::VIEW;
        }
    }
    fn filter_switcher(&mut self) {
        let q = self.st.draft(Field::Filter).trim().to_string();
        let st = &self.st;
        let fits = |h: &isize| {
            let Some(w) = st.wins.iter().find(|w| w.hwnd == *h) else { return false };
            let app = st.owner.get(h).map(|o| st.app_name(o)).unwrap_or_default();
            q.is_empty() || smooth_core::search::score(&q, &app).max(smooth_core::search::score(&q, &w.title)).is_some()
        };
        let v: Vec<isize> = self.switch_all.iter().filter(|h| fits(h)).copied().collect();
        self.st.switch = v;
        self.st.selected = 0;
        self.dirty |= topic::VIEW | topic::EDIT;
        if self.waiting(Tick::Switcher) {
            self.later(Tick::Switcher, 0);
        }
    }

    /// Put a panel that opened by itself under the user's control.
    fn keep_open(&mut self, h: isize) {
        self.soft = false;
        self.cancel(Tick::Unhover);
        if !self.run.hands_off {
            win::focus(h);
        }
    }

    // Dragging from other programs.

    pub fn dragged(&mut self, h: isize, at: Option<(i32, i32)>) {
        let Some(n) = self.index(h) else { return };
        match at {
            Some((x, y)) => {
                self.at_the_edge(n);
                let (x, y) = self.screens[n].point(x, y);
                let on_pill = matches!(self.screens[n].hit(&self.st, x, y), Some((Slot::Bar(Island::Status), _)));
                if on_pill && self.shown.panel.is_none() && self.st.cfg.home.stash {
                    (self.st.tab, self.st.day) = (Tab::Stash, self.st.today());
                    if let (m, Some(r)) = (self.screens[n].m.id, self.screens[n].island(Island::Status)) {
                        self.open_soft(What::Home, m, r);
                    }
                }
                self.cancel(Tick::Unhover);
            }
            None => self.after(Tick::Unhover, 350),
        }
    }
    pub fn dropped(&mut self, _h: isize, files: Vec<String>, text: Option<String>) {
        use smooth_core::stash::StashKind;
        if !files.is_empty() {
            self.keep(StashKind::Files(files));
        } else if let Some(t) = text.filter(|t| !t.trim().is_empty()) {
            self.keep(StashKind::Text(t));
        }
        self.after(Tick::Unhover, 1200);
    }
    /// Asked for by a screen reader.
    pub fn asked(&mut self, h: isize, id: usize, what: Ask) {
        let Some((slot, place)) = crate::uia::decode(id) else { return };
        let Some(n) = self.index(h) else { return };
        let Some((s, r)) = self.screens[n].spot(slot, place).map(|(s, r)| (s.clone(), r)) else { return };
        match (what, &s.act) {
            (Ask::Focus, _) => self.focus_on(n, slot, place),
            (Ask::Value(v), Act::Slide(x)) => {
                self.slide_to(x, v);
                self.slide_end(x);
            }
            (Ask::Text(t), Act::Field(f)) => {
                self.set_field(Some(*f));
                self.st.drafts.insert(*f, TextBox::new(&t));
                self.dirty |= topic::EDIT;
                self.edited(*f);
            }
            _ => self.act(s.act, At { monitor: self.screens[n].m.id, slot, from: r, x: r.x, y: r.bottom() }),
        }
    }

    /// Beside the pointer, far enough for its shadow not to change the colour being picked.
    pub fn cursor_tip(&mut self, text: String, x: i32, y: i32) {
        let id = util::monitor_at(x, y);
        let Some(s) = self.screens.iter().find(|s| s.m.id == id) else { return };
        let (ux, uy) = s.point(x - s.m.x, y - s.m.y);
        let side = if ux + 180.0 > s.ctx.w { -90.0 } else { 90.0 };
        self.shown.picker = Some(Panel { what: What::Tip(text), monitor: id, from: rect(ux + side - 20.0, uy + 10.0, 40.0, 20.0) });
        self.dirty |= topic::VIEW;
    }
}

fn first_tray<'a>(mut spots: impl Iterator<Item = (Place, &'a Act)>) -> Option<Place> {
    spots.find_map(|(p, a)| matches!(a, Act::Tray(_)).then_some(p))
}

fn pointer_moved(origin: &mut Option<(i32, i32)>, at: (i32, i32)) -> bool {
    match *origin {
        Some(start) if (at.0 - start.0).abs().max((at.1 - start.1).abs()) <= 4 => false,
        Some(_) => {
            *origin = None;
            true
        }
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn win_b_skips_controls_and_hidden_icons() {
        let controls = [(Place::Chrome(0), &Act::Wifi(true))];
        assert_eq!(first_tray(controls.into_iter()), None);
        let icons = [(Place::Chrome(1), &Act::Tray(TrayItem::Icon(3))), (Place::Chrome(2), &Act::Tray(TrayItem::Icon(6)))];
        assert_eq!(first_tray(controls.into_iter().chain(icons)), Some(Place::Chrome(1)));
    }

    #[test]
    fn switcher_ignores_still_cursor_until_it_moves() {
        let mut origin = Some((500, 300));
        assert!(!pointer_moved(&mut origin, (500, 300)));
        assert!(!pointer_moved(&mut origin, (504, 297)));
        assert_eq!(origin, Some((500, 300)));
        assert!(pointer_moved(&mut origin, (505, 300)));
        assert_eq!(origin, None);
        assert!(pointer_moved(&mut origin, (500, 300)));
    }
}

// A small reversal after a swap must not immediately swap the same pair back.
fn reorder_direction(pivot: &mut f32, x: f32) -> f32 {
    let delta = x - *pivot;
    if delta.abs() < 8.0 {
        return 0.0;
    }
    *pivot = x - delta.signum() * 8.0;
    delta.signum()
}

fn overlap_index(row: &[Rect], mut index: usize, x: f32, width: f32, direction: f32) -> usize {
    let depth = |r: Rect| (r.w.min(width) * 0.30).clamp(10.0, 26.0);
    if direction > 0.0 {
        while index < row.len() && x + width * 0.5 >= row[index].x + depth(row[index]) {
            index += 1;
        }
    } else if direction < 0.0 {
        while index > 0 && x - width * 0.5 <= row[index - 1].right() - depth(row[index - 1]) {
            index -= 1;
        }
    }
    index
}

#[test]
fn magnetic_overlap_uses_both_edges_of_wide_islands() {
    let apps = [rect(200.0, 8.0, 600.0, 46.0)];
    assert_eq!(overlap_index(&apps, 0, 185.0, 60.0, 1.0), 0);
    assert_eq!(overlap_index(&apps, 0, 190.0, 60.0, 1.0), 1);
    assert_eq!(overlap_index(&apps, 1, 810.0, 60.0, -1.0), 0);
    let small = [rect(800.0, 8.0, 60.0, 46.0), rect(868.0, 8.0, 60.0, 46.0)];
    assert_eq!(overlap_index(&small, 0, 520.0, 600.0, 1.0), 1);
    assert_eq!(overlap_index(&small, 0, 610.0, 600.0, 1.0), 2);
    assert_eq!(overlap_index(&small, 2, 610.0, 600.0, 1.0), 2);
    let mut pivot = 500.0;
    assert_eq!(reorder_direction(&mut pivot, 520.0), 1.0);
    assert_eq!(reorder_direction(&mut pivot, 517.0), 0.0);
    assert_eq!(reorder_direction(&mut pivot, 502.0), -1.0);
}

fn preview_close_delay(slot: Option<Slot>, has_windows: bool) -> Option<u64> {
    if slot == Some(Slot::Pop) || has_windows {
        None
    } else {
        Some(300)
    }
}

#[test]
fn hover_preview_waits_over_start_and_stays_for_open_apps_and_thumbnails() {
    let apps = Some(Slot::Bar(Island::Apps));
    assert_eq!(preview_close_delay(apps, false), Some(300));
    assert_eq!(preview_close_delay(None, false), Some(300));
    assert_eq!(preview_close_delay(apps, true), None);
    assert_eq!(preview_close_delay(Some(Slot::Pop), false), None);
}

fn preview_edge(y: f32, height: f32) -> Option<Edge> {
    let band = (height * 0.2).min(70.0);
    if y <= band {
        Some(Edge::Top)
    } else if y >= height - band {
        Some(Edge::Bottom)
    } else {
        None
    }
}

fn preview_rows(bar: &smooth_core::config::Bar, width: f32, places: &mut [(Island, Rect)], held: Island, x: f32, destination: Option<Edge>) -> Option<(Vec<Island>, BarAlign)> {
    use crate::layout::repack;
    // Measure against the closed row so the opening itself cannot change the drop target.
    for &side in Edge::ALL {
        repack(bar, width, places, side, held, false);
    }
    let edge = destination?;
    let mut row: Vec<_> = places.iter().filter(|p| p.0 != held && bar.edge_of(p.0) == edge).collect();
    row.sort_by(|a, b| a.1.x.total_cmp(&b.1.x));
    let over = row.iter().find(|p| x >= p.1.x && x < p.1.right()).map(|p| bar.align(p.0));
    let target = magnetic_group(x, width, bar.align(held), over);
    row.retain(|p| bar.align(p.0) == target);
    let mut next = bar.clone();
    next.edges.insert(held, edge);
    next.alignment.insert(held, target);
    if !row.is_empty() {
        next.order.retain(|i| *i != held);
        let index = row.partition_point(|p| p.1.cx() <= x);
        let neighbour = row[index.min(row.len() - 1)].0;
        let at = next.order.iter().position(|i| *i == neighbour)?;
        next.order.insert(at + usize::from(index == row.len()), held);
    }
    repack(&next, width, places, edge, held, true);
    Some((next.order, target))
}

#[test]
fn detached_rows_close_and_preview_without_changing_config() {
    use Island::*;
    for (source, dest) in [(Edge::Top, Edge::Bottom), (Edge::Bottom, Edge::Top)] {
        let mut bar = smooth_core::config::Bar::default();
        bar.order = vec![Memory, Status, ScreenTime, Tray, Settings];
        for &i in &bar.order {
            bar.edges.insert(i, if matches!(i, Tray | Settings) { dest } else { source });
            bar.alignment.insert(i, BarAlign::Right);
        }
        let mut places = [Memory, Status, ScreenTime, Tray, Settings].map(|i| (i, rect(0.0, 0.0, if i == Status { 300.0 } else { 46.0 }, 46.0)));
        assert_eq!(preview_edge(540.0, 1080.0), None);
        assert!(preview_rows(&bar, 1920.0, &mut places, Status, 1859.0, None).is_none());
        assert_eq!(places[2].1.x - places[0].1.right(), 8.0);
        let plan = preview_rows(&bar, 1920.0, &mut places, Status, 1859.0, Some(dest)).unwrap();
        assert_eq!(places[4].1.x - places[3].1.right(), 316.0);
        assert_eq!(plan.0, [Memory, ScreenTime, Tray, Status, Settings]);
        assert_eq!(preview_rows(&bar, 1920.0, &mut places, Status, 1859.0, Some(dest)), Some(plan));
        preview_rows(&bar, 1920.0, &mut places, Status, 1859.0, None);
        assert_eq!(places[4].1.x - places[3].1.right(), 8.0);
        assert_eq!(bar.edge_of(Status), source);
    }
}

fn magnetic_group(x: f32, width: f32, current: BarAlign, over: Option<BarAlign>) -> BarAlign {
    use BarAlign::*;
    // Near the three anchors the pointer always wins, even on crowded screens.
    let zone = (width * 0.06).min(64.0);
    if x <= zone {
        return Left;
    }
    if x >= width - zone {
        return Right;
    }
    if (x - width / 2.0).abs() <= zone {
        return Center;
    }
    if let Some(align) = over.filter(|&a| a != Spread) {
        return align;
    }
    let deadband = (width * 0.025).min(24.0);
    let offset = |a| if current == a { deadband } else { -deadband };
    if x < width * 0.25 + offset(Left) {
        Left
    } else if x > width * 0.75 - offset(Right) {
        Right
    } else {
        Center
    }
}

#[test]
fn magnetic_targets_follow_the_monitor_and_keep_groups_stable() {
    use BarAlign::*;
    for width in [800.0, 1280.0, 1920.0, 3440.0] {
        assert_eq!(magnetic_group(0.0, width, Center, None), Left);
        assert_eq!(magnetic_group(width, width, Left, None), Right);
        assert_eq!(magnetic_group(width * 0.5, width, Right, None), Center);
        assert_eq!(magnetic_group(width * 0.25, width, Left, None), Left);
        assert_eq!(magnetic_group(width * 0.25, width, Center, None), Center);
        assert_eq!(magnetic_group(width * 0.8, width, Center, Some(Center)), Center);
        assert_eq!(magnetic_group(width * 0.9, width, Spread, None), Right);
    }
}

// Scaled layout units. Ease out the initial lag without jumping at release.
fn magnetic_pull(edge: Edge, dy: f32, loose: bool) -> (f32, bool) {
    let sign = if edge == Edge::Top { 1.0 } else { -1.0 };
    let d = (dy * sign).max(0.0);
    const DETACH: f32 = 72.0;
    const STRETCH: f32 = 6.0;
    let offset = if d <= DETACH { d * STRETCH / DETACH } else { d - (DETACH - STRETCH) * (1.0 - (d - DETACH) / 96.0).max(0.0) };
    (offset * sign, loose || d > DETACH)
}

#[test]
fn magnetic_resistance_at_both_edges() {
    for (edge, sign) in [(Edge::Top, 1.0), (Edge::Bottom, -1.0)] {
        assert_eq!(magnetic_pull(edge, -100.0 * sign, false), (0.0, false));
        assert_eq!(magnetic_pull(edge, 36.0 * sign, false), (3.0 * sign, false));
        assert_eq!(magnetic_pull(edge, 72.0 * sign, false), (6.0 * sign, false));
        let (offset, loose) = magnetic_pull(edge, 72.01 * sign, false);
        assert!(loose && (offset * sign - 6.0).abs() < 0.02);
        assert_eq!(magnetic_pull(edge, 168.0 * sign, false), (168.0 * sign, true));
        assert!(magnetic_pull(edge, 10.0 * sign, true).1);
    }
}
