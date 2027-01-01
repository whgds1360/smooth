//! Settings. Each page is a list of rows; every change applies at once.
use super::bar::{limit, utc};
use super::welcome::mark;
use crate::state::*;
use crate::ui::*;
use smooth_core::config::*;
use smooth_core::date::minutes;
use smooth_core::i18n::{plural, tr};
use smooth_core::release::Version;
use smooth_core::usage::seats;
use smooth_core::{rect, Rect};
use std::rc::Rc;

pub const W: f32 = 880.0;
pub const H: f32 = 620.0;
const NAV: f32 = 216.0;
const ROW_PAD: f32 = 16.0;
const ROW_RADIUS: f32 = 14.0;

fn page(p: Page) -> (char, &'static str) {
    match p {
        Page::General => (g::SETTINGS, tr("General")),
        Page::Look => (g::BRUSH, tr("Appearance")),
        Page::AppLook { .. } => (g::APPS, tr("App appearance settings")),
        Page::Bar => (g::APPS, tr("Bar")),
        Page::Alignment | Page::Advanced => (g::ALIGN, tr("Alignment")),
        Page::Home => (g::HOME, tr("Home panel")),
        Page::Search => (g::SEARCH, tr("Start and search")),
        Page::Alerts => (g::BELL, tr("Notifications")),
        Page::Keys => (g::KEYBOARD, tr("Shortcuts")),
        Page::Ai => (g::BOLT, tr("AI limits")),
        Page::Feeds => (g::GLOBE, tr("Clock and status")),
        Page::Item(i) => (g::APPS, island_name(i)),
        Page::Privacy => (g::SHIELD, tr("Privacy")),
        Page::Plugins => ('\u{E74C}', crate::frame::label("Плагины", "Plugins", "Wtyczki")),
        Page::About => (g::INFO, tr("About")),
    }
}

pub fn draw(ui: &mut Ui, p: Page) {
    let c = ui.c;
    let mut a = ui.p.area();
    let mut nav = a.cut_left(NAV).inset(12.0, 14.0);
    let mut top = nav.cut_top(46.0);
    top.cut_left(8.0);
    mark(ui, top.cut_left(22.0).center(20.0, 20.0));
    top.cut_left(10.0);
    ui.text(smooth_core::APP, top, 15.0, 600, c.text);
    nav.cut_top(6.0);
    // Leave room for Quit even when the screen is shorter than the settings page.
    let row = ((nav.h - 12.0) / (Page::ALL.len() + 1) as f32).min(40.0);
    let nested = matches!(p, Page::Item(_) | Page::Alignment | Page::Advanced | Page::Feeds | Page::Ai | Page::Home | Page::Search);
    for x in Page::ALL {
        let r = nav.cut_top(row).inset(0.0, 1.5);
        let on = x == p || (nested && x == Page::Bar) || (x == Page::Look && matches!(p, Page::AppLook { .. }));
        let (gl, name) = page(x);
        if on {
            ui.out.ring = Some((r, 12.0));
        }
        ui.spot(r, name, 12.0, Act::Open(What::Settings(x))).role = Role::Radio(on);
        let mut q = r.inset(11.0, 0.0);
        ui.p.icon(gl, q.cut_left(18.0), 15.0, if on { c.accent } else { c.dim });
        q.cut_left(11.0);
        ui.text(name, q, 13.0, if on { 600 } else { 400 }, c.text);
        if x == Page::About && ui.st.update.newer().is_some() {
            ui.p.circle(r.right() - 14.0, r.cy(), 3.5, c.accent);
        }
    }
    let quit = rect(nav.x, nav.bottom() - row, nav.w, row).inset(0.0, 1.5);
    ui.p.fill(rect(quit.x + 10.0, quit.y - 7.0, quit.w - 20.0, 1.0), 0.0, c.line);
    let s = ui.spot(quit, tr("Quit"), 12.0, Act::Quit);
    s.tip = Some(tr("The Windows taskbar comes back at once").into());
    let mut q = quit.inset(11.0, 0.0);
    ui.p.icon(g::SIGN_OUT, q.cut_left(18.0), 15.0, c.dim);
    q.cut_left(11.0);
    ui.text(tr("Quit"), q, 13.0, 400, c.text);
    ui.p.fill(rect(a.x, a.y + 16.0, 1.0, a.h - 32.0), 0.0, c.line);
    let mut a = a.inset(26.0, 16.0);
    let mut head = a.cut_top(42.0);
    ui.icon_button(head.cut_right(34.0).center(32.0, 32.0), g::CLOSE, tr("Close"), Act::Close);
    let plugin = p == Page::Plugins && ui.st.frame.enabled && ui.st.frame.details;
    if plugin {
        ui.icon_button(head.cut_left(40.0).center(32.0, 32.0), g::BACK, tr("Back"), Act::Frame(crate::frame::Action::Details));
        head.cut_left(6.0);
    } else if nested || matches!(p, Page::AppLook { .. }) {
        ui.icon_button(head.cut_left(40.0).center(32.0, 32.0), g::BACK, tr("Back"), Act::Open(What::Settings(if nested { Page::Bar } else { Page::Look })));
        head.cut_left(6.0);
    }
    ui.text(if plugin { "Frame Rust" } else { page(p).1 }, head, 20.0, 600, c.text);
    a.cut_top(8.0);
    // Measure the page by laying it out without painting.
    let h = {
        let mut l = List { ui, a: rect(0.0, 0.0, a.w, 1e5), dry: true };
        rows(&mut l, p);
        1e5 - l.a.h
    };
    ui.out.body = Some((a, h + 12.0));
}

pub fn body(ui: &mut Ui, p: Page) {
    let a = ui.p.area();
    rows(&mut List { ui, a, dry: false }, p);
}

struct List<'u, 'a, 'p> {
    ui: &'u mut Ui<'a, 'p>,
    a: Rect,
    dry: bool,
}

type Pick<'x> = (&'x str, bool, Change);

impl List<'_, '_, '_> {
    fn section(&mut self, s: &str) {
        self.a.cut_top(8.0);
        let r = self.a.cut_top(28.0);
        if !self.dry {
            self.ui.text(s, r.inset(4.0, 0.0), 12.5, 600, self.ui.c.dim);
        }
    }
    /// Inline controls use the padded content area. A switch uses the entire card.
    fn row(&mut self, title: &str, sub: &str, ctl: f32) -> Option<Rect> {
        self.card(title, sub, ctl).map(|r| r.inset(ROW_PAD, 0.0))
    }
    fn card(&mut self, title: &str, sub: &str, ctl: f32) -> Option<Rect> {
        let r = self.a.cut_top(if sub.is_empty() { 50.0 } else { 62.0 }).inset(0.0, 3.0);
        if self.dry {
            return None;
        }
        let c = self.ui.c;
        self.ui.p.fill(r, ROW_RADIUS, c.card);
        let q = r.inset(ROW_PAD, 0.0);
        let w = q.w - ctl - 14.0;
        if sub.is_empty() {
            self.ui.text(title, rect(q.x, q.y, w, q.h), 13.5, 400, c.text);
        } else {
            self.ui.text(title, rect(q.x, q.y + 9.0, w, 20.0), 13.5, 400, c.text);
            self.ui.text(sub, rect(q.x, q.y + 29.0, w, 18.0), 12.0, 400, c.faint);
        }
        Some(r)
    }
    fn link(&mut self, title: &str, arrow: char, page: Page) {
        if let Some(r) = self.card(title, "", 24.0) {
            self.ui.p.icon(arrow, r.inset(ROW_PAD, 0.0).cut_right(20.0), 13.0, self.ui.c.dim);
            self.ui.spot(r, title, ROW_RADIUS, Act::Open(What::Settings(page)));
        }
    }
    fn toggle(&mut self, title: &str, sub: &str, on: bool, f: fn(&mut Config)) {
        self.switch(title, sub, on, Act::Set(Rc::new(f)));
    }
    fn switch(&mut self, title: &str, sub: &str, on: bool, act: Act) {
        if let Some(r) = self.card(title, sub, 44.0) {
            self.ui.toggle(r, ROW_PAD, ROW_RADIUS, on, title, act);
        }
    }
    fn grid(&mut self, auto: bool, tray: bool) {
        if let Some(mut q) = self.row(tr("Tile grid"), "", 240.0) {
            let mut fields = q.cut_right(146.0).center(146.0, 34.0);
            q.cut_right(10.0);
            let button = q.cut_right(84.0).center(84.0, 34.0);
            let action = Act::Set(Rc::new(move |c| if tray { c.bar.tray_auto = true } else { c.bar.start_grid = StartGrid::Auto }));
            self.ui.button(button, None, tr("Automatic"), if auto { Kind::Primary } else { Kind::Normal }, action).role = Role::Radio(auto);
            let left = fields.cut_left(58.0);
            self.ui.center("×", fields.cut_left(30.0), 15.0, 400, self.ui.c.dim);
            self.ui.field(left, if tray { Field::TrayColumns } else { Field::GridColumns }, tr("Columns"), None, 13.0);
            self.ui.field(fields, if tray { Field::TrayRows } else { Field::GridRows }, tr("Rows"), None, 13.0);
        }
    }
    fn scale(&mut self, label: &str, size: Size, slide: Slide) {
        if let Some(q) = self.row(label, "", 290.0) {
            self.ui.slider(rect(q.right() - 290.0, q.cy() - 15.0, 290.0, 30.0), size.position(), None, label, slide);
        }
    }
    fn motion_pick(&mut self, title: &str, hint: &str, items: &[Pick]) {
        let h = self.ui.p.shared().measure(hint, 12.5, 400, Some(self.a.w - ROW_PAD * 2.0)).1;
        let r = self.a.cut_top(93.0 + h).inset(0.0, 3.0);
        if self.dry {
            return;
        }
        self.ui.p.fill(r, ROW_RADIUS, self.ui.c.card);
        let mut a = r.inset(ROW_PAD, 8.0);
        self.ui.text(title, a.cut_top(23.0), 13.5, 600, self.ui.c.text);
        a.cut_top(4.0);
        let values: Vec<_> = items.iter().map(|(label, on, f)| (label.to_string(), *on, Act::Set(f.clone()))).collect();
        let start = self.ui.out.spots.len();
        self.ui.segments(a.cut_top(36.0), &values);
        for spot in &mut self.ui.out.spots[start..] {
            spot.detail = title.into();
        }
        a.cut_top(6.0);
        self.ui.para(hint, a, 12.5, self.ui.c.dim);
    }
    fn pick(&mut self, title: &str, sub: &str, items: &[Pick]) {
        let w = items.iter().map(|i| self.ui.p.measure(i.0, 12.5, 600)).fold(0.0, f32::max) + 26.0;
        let w = (w * items.len() as f32).min((self.a.w - 2.0 * ROW_PAD) * 0.62);
        let Some(q) = self.row(title, sub, w) else { return };
        let r = rect(q.right() - w, q.cy() - 17.0, w, 34.0);
        let v: Vec<_> = items.iter().map(|(l, on, f)| (l.to_string(), *on, Act::Set(f.clone()))).collect();
        let from = self.ui.out.spots.len();
        self.ui.segments(r, &v);
        // Whoever cannot see the row hears which one it is.
        self.ui.out.spots[from..].iter_mut().for_each(|s| s.detail = title.into());
    }
    fn button(&mut self, title: &str, sub: &str, label: &str, act: Act) {
        let w = self.ui.p.measure(label, 13.0, 600) + 32.0;
        if let Some(q) = self.row(title, sub, w) {
            self.ui.button(rect(q.right() - w, q.cy() - 16.0, w, 32.0), None, label, Kind::Normal, act).detail =
                [title, sub].iter().filter(|s| !s.is_empty()).map(|s| s.to_string()).collect::<Vec<_>>().join(", ");
        }
    }
    fn field(&mut self, title: &str, sub: &str, f: Field, hint: &str) {
        let w = (self.a.w - 2.0 * ROW_PAD) * 0.36;
        if let Some(q) = self.row(title, sub, w) {
            self.ui.field(rect(q.right() - w, q.cy() - 17.0, w, 34.0), f, hint, None, 13.0);
            if let Some(s) = self.ui.out.spots.last_mut() {
                s.detail = title.into();
            }
        }
    }
    fn note(&mut self, s: &str) {
        let w = self.a.w - 8.0;
        let h = self.ui.p.shared().measure(s, 12.5, 400, Some(w)).1;
        let r = self.a.cut_top(h + 12.0);
        if !self.dry {
            self.ui.para(s, rect(r.x + 4.0, r.y + 4.0, w, h), 12.5, self.ui.c.dim);
        }
    }
}

macro_rules! picks {
    ($cur:expr, $a:ident . $b:ident; $($label:expr => $val:expr),+ $(,)?) => {
        &[$(($label, $cur == $val, Rc::new(|c: &mut Config| c.$a.$b = $val) as Change)),+]
    };
}

pub fn island_name(i: Island) -> &'static str {
    match i {
        Island::Tray => tr("System tray"),
        Island::Status => tr("Clock and status"),
        Island::Pill => tr("Pill"),
        Island::Apps => tr("Apps"),
        Island::Memory => tr("Memory"),
        Island::Cpu => tr("Processor"),
        Island::Disk => tr("Disks"),
        Island::Network => tr("Network"),
        Island::Ai => tr("AI limits"),
        Island::Github => "GitHub",
        Island::ScreenTime => tr("Screen time"),
        Island::Wallpaper => tr("Wallpaper"),
        Island::Settings => tr("Settings"),
    }
}

fn alignment(l: &mut List, expanded: bool) {
    let st = l.ui.st;
    let bar = &st.cfg.bar;
    let choices = |target: Option<Island>| {
        [(tr("Left"), BarAlign::Left), (tr("Center"), BarAlign::Center), (tr("Right"), BarAlign::Right), (tr("Spread"), BarAlign::Spread)].map(|(label, align)| {
            let on = target.map_or_else(|| bar.order.iter().all(|&i| bar.align(i) == align), |i| bar.align(i) == align);
            let act = Act::Set(Rc::new(move |c| {
                for &i in &c.bar.order {
                    if target.is_none_or(|t| t == i) {
                        c.bar.alignment.insert(i, align);
                    }
                }
            }));
            (label.to_owned(), on, act)
        })
    };
    let c = l.ui.c;
    let all = tr("All islands");
    let r = l.a.cut_top(56.0).inset(0.0, 3.0);
    if !l.dry {
        l.ui.p.fill(r, ROW_RADIUS, c.card);
        let mut q = r.inset(10.0, 8.0);
        let start = l.ui.out.spots.len();
        let edges = [(tr("Top"), Edge::Top), (tr("Bottom"), Edge::Bottom)].map(|(name, edge)| {
            let on = bar.order.iter().all(|&i| bar.edge_of(i) == edge);
            (
                name.to_owned(),
                on,
                Act::Set(Rc::new(move |cfg| {
                    cfg.bar.edges.clear();
                    cfg.bar.edge = edge;
                })),
            )
        });
        l.ui.segments(q.cut_right(144.0), &edges);
        l.ui.p.fill(q.cut_right(15.0).center(1.0, 20.0), 0.0, c.line);
        l.ui.text(all, q.cut_left(99.0), 13.0, 600, c.text);
        l.ui.segments(q, &choices(None));
        for spot in &mut l.ui.out.spots[start..] {
            spot.detail = all.into();
        }
    }
    l.link(tr("Advanced settings"), if expanded { g::UP } else { g::DOWN }, if expanded { Page::Alignment } else { Page::Advanced });
    if !expanded {
        return;
    }
    l.note(tr("Drag rows between lists or reorder them using the handle."));
    for (edge, label) in [(Edge::Top, tr("Upper row")), (Edge::Bottom, tr("Lower row"))] {
        let items: Vec<_> = bar.order.iter().copied().filter(|&i| bar.edge_of(i) == edge).collect();
        let head = l.a.cut_top(if items.is_empty() { 76.0 } else { 34.0 });
        if !l.dry {
            l.ui.text(&format!("{}   ·   {}", label, items.len()), rect(head.x + 5.0, head.y, head.w - 10.0, 34.0), 14.0, 600, c.text);
            l.ui.out.rows.push((head, RowTarget { edge, row: None, after: false }));
            let hover = st.row_target.is_some_and(|t| t.edge == edge && t.row.is_none());
            if items.is_empty() {
                let zone = rect(head.x, head.y + 34.0, head.w, 40.0);
                l.ui.p.fill(zone, 12.0, if hover { c.accent.alpha(0.24) } else { c.well });
                l.ui.center(tr("Drop an island here"), zone, 13.0, 400, c.dim);
            } else if hover {
                l.ui.p.fill(rect(head.x, head.bottom() - 1.0, head.w, 2.0), 1.0, c.accent);
            }
        }
        for i in items {
            let row = l.a.cut_top(49.0);
            if l.dry {
                continue;
            }
            let r = row.inset(0.0, 3.0);
            l.ui.out.rows.push((row, RowTarget { edge, row: Some(i), after: false }));
            l.ui.p.fill(r, ROW_RADIUS, if st.moving_row == Some(i) { c.accent.alpha(0.2) } else { c.card });
            if let Some(t) = st.row_target.filter(|t| t.row == Some(i) && st.moving_row != Some(i)) {
                let y = if t.after { row.bottom() } else { row.y };
                l.ui.p.fill(rect(row.x, y - 1.0, row.w, 2.0), 1.0, c.accent);
            }
            let name = island_name(i);
            let mut q = r.inset(10.0, 4.5);
            let buttons = q.cut_right((q.w * 0.63).min(364.0));
            let spot = l.ui.spot(q, &name, 10.0, Act::None);
            spot.island = Some(i);
            for x in [6.0, 11.0] {
                for y in [-5.0, 0.0, 5.0] {
                    l.ui.p.circle(q.x + x, q.cy() + y, 1.4, c.dim);
                }
            }
            q.cut_left(24.0);
            l.ui.text(name, q, 13.0, 400, c.text);
            let start = l.ui.out.spots.len();
            l.ui.segments(buttons, &choices(Some(i)));
            for spot in &mut l.ui.out.spots[start..] {
                spot.detail = name.to_string();
            }
        }
    }
}

fn rows(l: &mut List, p: Page) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    match p {
        Page::General => {
            l.section(tr("Basics"));
            l.pick(tr("Language"), "", picks!(cfg.general.language, general.language; tr("Automatic") => Lang::Auto, "English" => Lang::En, "Polski" => Lang::Pl, "Русский" => Lang::Ru));
            l.field(tr("What to call you"), "", Field::Name, st.user.split(' ').next().unwrap_or(""));
            l.scale(tr("Size"), cfg.general.size, Slide::Scale);
            l.toggle(tr("Intercept keyboard layout switcher"), "", cfg.general.layout_switcher, |c| c.general.layout_switcher ^= true);
            l.toggle(tr("Window previews"), "", cfg.general.window_previews, |c| c.general.window_previews ^= true);
            l.toggle(tr("Show percentages on sliders"), "", cfg.general.slider_percent, |c| c.general.slider_percent ^= true);
            l.section("Windows");
            l.switch(tr("Start with Windows"), "", st.autostart, Act::Autostart(!st.autostart));
            l.toggle(tr("Replace the taskbar"), tr("The Windows taskbar hides while this runs"), cfg.general.replace_taskbar, |c| c.general.replace_taskbar ^= true);
            l.toggle(tr("Step aside for games"), tr("Hides everything and lets go of the keyboard while a game is full screen"), cfg.games.step_aside, |c| c.games.step_aside ^= true);
        }
        Page::Look => {
            l.section(tr("Glass"));
            l.pick(tr("Theme"), "", picks!(cfg.look.theme, look.theme; tr("Dark") => Theme::Dark, tr("Light") => Theme::Light, tr("Like Windows") => Theme::Auto));
            l.pick(
                tr("Background"),
                tr("Live blurs what is behind; wallpaper costs less"),
                picks!(cfg.look.glass, look.glass; tr("Live") => Glass::Live, tr("Wallpaper") => Glass::Wallpaper, tr("Solid") => Glass::Solid),
            );
            if let Some(q) = l.row(tr("Tint"), tr("How strongly the glass is coloured"), 230.0) {
                let r = rect(q.right() - 220.0, q.cy() - 15.0, 220.0, 30.0);
                l.ui.slider(r, (cfg.look.tint - 0.3) / 0.65, None, tr("Tint"), Slide::Tint);
            }
            accent(l);
            l.toggle(tr("Accent the selection rectangle"), tr("Also changes system selection and link colours"), cfg.look.accent_selection, |c| c.look.accent_selection ^= true);
            l.link(tr("App appearance settings"), g::RIGHT, Page::AppLook { explorer: false, console: false });
            l.field(tr("Typeface"), tr("Name of an installed font; empty for the system one"), Field::Font, "Segoe UI");
            l.section(tr("Motion"));
            l.pick(tr("Character"), "", picks!(cfg.look.style, look.style; tr("Springy") => MotionStyle::Springy, tr("Calm") => MotionStyle::Calm));
            l.pick(tr("Speed"), "", picks!(cfg.look.speed, look.speed; tr("Relaxed") => MotionSpeed::Relaxed, tr("Normal") => MotionSpeed::Normal, tr("Snappy") => MotionSpeed::Snappy));
            use IslandMotion as I;
            use PopupMotion as P;
            l.motion_pick(
                tr("Island appearance"),
                tr(match cfg.look.island_motion {
                    I::Cursor => "Islands appear first near the pointer.",
                    I::Together => "All islands slide vertically at once.",
                    I::Center => "The middle islands appear first, then the outer ones.",
                    I::Instant => "Islands appear and disappear instantly.",
                }),
                picks!(cfg.look.island_motion, look.island_motion;
                tr("From cursor") => I::Cursor, tr("Together") => I::Together, tr("From center") => I::Center, tr("No animation") => I::Instant),
            );
            l.motion_pick(
                tr("Panel opening"),
                tr(match cfg.look.popup_motion {
                    P::Click => "Panels expand from where you click.",
                    P::Center => "Panels expand symmetrically from the middle.",
                    P::Slide => "Panels slide vertically without resizing.",
                    P::Fade => "Only the opacity changes.",
                    P::Instant => "Panels open and close instantly.",
                }),
                picks!(cfg.look.popup_motion, look.popup_motion;
                tr("From click") => P::Click, tr("From center") => P::Center, tr("Slide in") => P::Slide, tr("Fade in") => P::Fade, tr("No animation") => P::Instant),
            );
            if !st.look.animations {
                l.note(tr("Animation effects are switched off in Windows, so everything appears at once here too."));
            }
        }
        Page::AppLook { explorer, console } => {
            l.link(tr("File Explorer"), if explorer { g::UP } else { g::DOWN }, Page::AppLook { explorer: !explorer, console });
            if explorer {
                l.toggle(tr("Minimal mode"), tr("Hide the Windows 11 command bar"), cfg.look.minimal_explorer, |c| c.look.minimal_explorer ^= true);
                l.toggle(tr("Accent File Explorer"), tr("Window frame and drive bars in This PC (experimental)"), cfg.look.accent_explorer, |c| c.look.accent_explorer ^= true);
                l.toggle(tr("Acrylic in File Explorer"), "", cfg.look.transparent_explorer, |c| c.look.transparent_explorer ^= true);
                if cfg.look.transparent_explorer {
                    l.pick(tr("Window transparency"), tr("Applies to text and icons too"), picks!(cfg.look.explorer_transparency, look.explorer_transparency; "9%" => 9, "15%" => 15, "25%" => 25));
                }
            }
            l.link(tr("CMD and Windows Terminal"), if console { g::UP } else { g::DOWN }, Page::AppLook { explorer, console: !console });
            if console {
                l.toggle(tr("Accent CMD and Windows Terminal"), tr("Window frame and CMD text after restarting the terminal"), cfg.look.accent_console, |c| c.look.accent_console ^= true);
                l.toggle(tr("Acrylic in CMD and Windows Terminal"), "", cfg.look.transparent_console, |c| c.look.transparent_console ^= true);
            }
        }
        Page::Bar => {
            l.section(tr("Position"));
            l.link(tr("Alignment"), g::RIGHT, Page::Alignment);
            l.toggle(tr("On every screen"), "", cfg.bar.all_screens, |c| c.bar.all_screens ^= true);
            l.pick(tr("Hide by itself"), "", picks!(cfg.bar.hide, bar.hide; tr("Never") => Hide::Never, tr("When in the way") => Hide::Covered, tr("Always") => Hide::Always));
            match cfg.bar.hide {
                Hide::Never => l.note(tr("Islands stay visible over maximised windows.")),
                Hide::Covered => l.note(tr("The bar leaves while a window reaches it. The pill still comes out for notifications, codes and the volume.")),
                Hide::Always => l.note(tr("The pill still comes out for notifications, codes and the volume.")),
            }
            if cfg.bar.hide != Hide::Never {
                l.note(tr("Touch the edge of the screen to bring it back"));
            }
            l.section(tr("Main islands"));
            l.note(tr("Drag islands along the bar to arrange them."));
            l.link(tr("Start and search"), g::RIGHT, Page::Search);
            let main = [Island::Apps, Island::Status, Island::Tray, Island::Settings];
            let extra = Island::ALL.iter().copied().filter(|i| !main.contains(i));
            for (index, i) in main.into_iter().chain(extra).enumerate() {
                if index == main.len() {
                    l.section(tr("Additional islands"));
                }
                let title = island_name(i);
                let page = match i {
                    Island::Status => Page::Feeds,
                    Island::Ai => Page::Ai,
                    _ => Page::Item(i),
                };
                if i.fixed() {
                    let label = if i == Island::Status { format!("{title} · {}", tr("Weather")) } else { title.to_string() };
                    l.link(&label, g::RIGHT, page);
                    continue;
                }
                let on = cfg.bar.order.contains(&i);
                if let Some(mut r) = l.card(title, "", 120.0) {
                    let toggle = r.cut_right(76.0);
                    if on {
                        l.ui.p.icon(g::SETTINGS, rect(r.right() - 36.0, r.y, 36.0, r.h), 16.0, l.ui.c.dim);
                        l.ui.spot(r, title, ROW_RADIUS, Act::Open(What::Settings(page)));
                    }
                    l.ui.toggle(
                        if on { toggle } else { rect(r.x, r.y, r.w + toggle.w, r.h) },
                        ROW_PAD,
                        ROW_RADIUS,
                        on,
                        title,
                        Act::Set(Rc::new(move |c| {
                            if on {
                                c.bar.order.retain(|x| *x != i);
                            } else {
                                let at = c.bar.order.iter().position(|x| i == Island::Tray && *x == Island::Status).unwrap_or(c.bar.order.len());
                                c.bar.order.insert(at, i);
                            }
                        })),
                    );
                }
            }
        }
        Page::Item(i) => match i {
            Island::Wallpaper => wallpaper_preferences(l),
            Island::Tray => {
                l.scale(tr("Tray size"), cfg.bar.tray_size, Slide::TrayScale);
                l.grid(cfg.bar.tray_auto, true);
                l.toggle(tr("Mini Recycle Bin in the tray"), tr("Right-click to open, double-click to empty"), cfg.general.mini_bin, |c| c.general.mini_bin ^= true);
            }
            Island::Apps => {
                l.section(tr("Apps"));
                l.toggle(tr("Magnify icons"), "", cfg.bar.magnify, |c| c.bar.magnify ^= true);
                l.toggle(tr("Show names while pointing"), "", cfg.bar.labels, |c| c.bar.labels ^= true);
                for id in &cfg.bar.hidden_apps {
                    let k = id.clone();
                    l.button(&st.app_name(id), tr("Hidden from the bar"), tr("Show again"), Act::Set(Rc::new(move |c| c.bar.hidden_apps.retain(|x| *x != k))));
                }
            }
            Island::Github => {
                l.section(tr("Accounts"));
                l.field("GitHub", tr("Shows public contributions of this user"), Field::Github, tr("User name"));
            }
            _ => l.note(tr("No settings yet")),
        },
        Page::Alignment | Page::Advanced => alignment(l, p == Page::Advanced),
        Page::Home => {
            rows(l, Page::Feeds);
        }
        Page::Search => {
            l.pick(tr("Windows icon position"), "", picks!(cfg.bar.start_align, bar.start_align; tr("Left") => StartAlign::Left, tr("Center") => StartAlign::Center, tr("Right") => StartAlign::Right));
            l.toggle(tr("Center Start on the Windows icon"), "", cfg.bar.center_start, |c| c.bar.center_start ^= true);
            let auto = cfg.bar.start_grid == StartGrid::Auto;
            l.grid(auto, false);
            let label = tr("App tile background");
            if !cfg.bar.pinned_tiles {
                l.toggle(label, "", false, |c| c.bar.pinned_tiles = true);
            } else if let Some(mut q) = l.row(label, "", 292.0) {
                let toggle = q.cut_right(54.0);
                let rounded = cfg.bar.rounded_tiles;
                let choices = [(tr("Square").into(), !rounded, Act::Set(Rc::new(|c| c.bar.rounded_tiles = false))), (tr("Rounded").into(), rounded, Act::Set(Rc::new(|c| c.bar.rounded_tiles = true)))];
                let from = l.ui.out.spots.len();
                l.ui.segments(q.cut_right(238.0).center(238.0, 34.0), &choices);
                for spot in &mut l.ui.out.spots[from..] {
                    spot.detail = tr("Tile corners").into();
                }
                l.ui.toggle(toggle, 0.0, ROW_RADIUS, true, label, Act::Set(Rc::new(|c| c.bar.pinned_tiles = false)));
            }
            l.section(tr("Search"));
            l.pick(
                tr("Search the web with"),
                "",
                picks!(cfg.search.engine, search.engine; "Google" => Engine::Google, "DuckDuckGo" => Engine::DuckDuckGo, "Bing" => Engine::Bing, "Brave" => Engine::Brave),
            );
            l.toggle(tr("Find files"), tr("Uses the index Windows already keeps"), cfg.search.files, |c| c.search.files ^= true);
            l.section(tr("Start"));
            l.toggle(tr("Show pinned apps"), "", cfg.search.show_pinned, |c| c.search.show_pinned ^= true);
            l.toggle(tr("Show recent files"), "", cfg.search.recent, |c| c.search.recent ^= true);
            l.toggle(tr("Show all apps"), tr("Search still finds hidden apps"), cfg.search.all_apps, |c| c.search.all_apps ^= true);
            l.section(tr("Good to know"));
            l.note(tr("Type a sum to calculate it, “timer 10” to start a timer, “yt”, “gh”, “wiki” or “maps” and a few words to search there."));
        }
        Page::Alerts => {
            l.section(tr("Notifications"));
            l.toggle(tr("Do not disturb"), tr("New ones wait quietly in the home panel"), cfg.alerts.do_not_disturb, |c| c.alerts.do_not_disturb ^= true);
            l.toggle(tr("Show in the pill"), "", cfg.alerts.in_pill, |c| c.alerts.in_pill ^= true);
            l.pick(tr("For how long"), "", picks!(cfg.alerts.seconds, alerts.seconds; "4 s" => 4, "6 s" => 6, "10 s" => 10, "20 s" => 20));
            l.toggle(tr("Offer login codes"), tr("A code from a message is one click from the clipboard"), cfg.alerts.codes, |c| c.alerts.codes ^= true);
            l.toggle(tr("Screenshots"), tr("They wait in the pill for a moment, to be dragged where you need them"), cfg.alerts.shots, |c| c.alerts.shots ^= true);
            l.section("T3 Code");
            l.pick(
                tr("Agents"),
                if st.found.t3.is_some() { tr("The pill tells, a click opens the thread") } else { tr("T3 Code is not on this computer") },
                picks!(cfg.alerts.agents, alerts.agents; tr("Off") => Agents::Off, tr("When needed") => Agents::Needed, tr("Also when done") => Agents::All),
            );
            l.section(tr("From other programs"));
            for id in &cfg.alerts.muted {
                let k = id.clone();
                l.button(&st.app_name(id), tr("Muted"), tr("Unmute"), Act::Set(Rc::new(move |c| c.alerts.muted.retain(|x| *x != k))));
            }
            if st.notes_denied {
                l.button(tr("Windows is not sharing notifications"), tr("Allow access in Windows settings"), tr("Open settings"), Act::Url("ms-settings:privacy-notifications".into()));
            }
            l.button(tr("Windows shows its own banners too"), tr("You can switch them off there"), tr("Open settings"), Act::Url("ms-settings:notifications".into()));
        }
        Page::Keys => {
            l.section(tr("Taken over from Windows"));
            l.toggle(tr("Windows key"), tr("Start, Win+1–9, Win+A, Win+B, Win+S"), cfg.general.win_key, |c| c.general.win_key ^= true);
            l.toggle("Alt+Tab", tr("Live window switcher; type to filter, Del closes"), cfg.general.alt_tab, |c| c.general.alt_tab ^= true);
            l.toggle(tr("Volume keys"), tr("The pill shows the volume instead of the Windows bubble"), cfg.general.media_keys, |c| c.general.media_keys ^= true);
            l.toggle(
                "Win+V",
                if cfg.feeds.clipboard { tr("What you copied, with pictures and a search") } else { tr("Needs “Remember what I copy”, under Privacy") },
                cfg.general.clips_key,
                |c| c.general.clips_key ^= true,
            );
            l.section(tr("All shortcuts"));
            for (k, t) in [
                ("Win", tr("Start and search")),
                ("Win + 1…9", tr("Open or switch to an app on the bar")),
                ("Win + Shift + 1…9", tr("New window of that app")),
                ("Win + A", tr("Quick settings")),
                ("Win + B", tr("Apps in the background")),
                ("Win + V", tr("What you copied")),
                ("Alt + Tab", tr("Switch windows")),
                ("Ctrl + ↵", tr("Open a result as administrator")),
                ("Esc", tr("Close")),
            ] {
                if let Some(q) = l.row(t, "", 190.0) {
                    let w = l.ui.p.measure(k, 12.5, 600) + 20.0;
                    let r = rect(q.right() - w, q.cy() - 13.0, w, 26.0);
                    l.ui.p.fill(r, 8.0, l.ui.c.track);
                    l.ui.center(k, r, 12.5, 600, l.ui.c.dim);
                }
            }
            l.note(tr("While a window that runs as administrator is in front, Windows keeps these keys to itself."));
        }
        Page::Ai => {
            l.section(tr("Where the numbers come from"));
            match st.found.t3 {
                Some(n) => {
                    let sub = format!("{} {}", tr("Found:"), plural(n as u64, "account with limits", "accounts with limits", ["konto z limitami", "konta z limitami", "kont z limitami"]));
                    l.toggle("T3 Code", &sub, cfg.ai.t3, |c| c.ai.t3 ^= true)
                }
                None => {
                    l.row("T3 Code", tr("Not on this PC. It knows the limits of all accounts you use in it"), 0.0);
                }
            }
            if st.claude_ready {
                l.row("Claude Code", tr("Connected: limits update while you use it"), 0.0);
            } else {
                l.button("Claude Code", tr("Reads your limits from its status line, never your account"), tr("Connect"), Act::ClaudeSetup);
            }
            l.toggle("Codex", tr("Reads what it writes down on this PC"), cfg.ai.codex, |c| c.ai.codex ^= true);
            for (i, s) in cfg.ai.sources.iter().enumerate() {
                let name = if s.starts_with("https://") { short_url(s) } else { smooth_platform::util::file_stem(s) };
                let sub = match st.found.own.get(i) {
                    Some(0) => tr("No limits in there").to_string(),
                    Some(n) => plural(*n as u64, "account with limits", "accounts with limits", ["konto z limitami", "konta z limitami", "kont z limitami"]),
                    None => String::new(),
                };
                let gone = s.clone();
                l.button(&name, &sub, tr("Remove"), Act::Set(Rc::new(move |c| c.ai.sources.retain(|x| *x != gone))));
            }
            l.field(tr("Something else"), tr("A JSON file or an https:// address"), Field::Limits, "C:\\…\\limits.json");
            l.button(tr("Example of such a file"), tr("Any program or script can write one"), tr("Copy"), Act::Copy(EXAMPLE.into()));
            if !st.accounts.is_empty() {
                l.section(tr("Accounts"));
                for (p, seat) in st.accounts.iter().zip(seats(&cfg.ai, &st.accounts)) {
                    let used = p.main(cfg.ai.number, utc(st)).map_or(String::new(), |w| limit(&cfg.ai, w.used));
                    let sub = if p.maker == p.name { used } else { format!("{}, {used}", p.maker) };
                    let to = |s: Seat| -> Change {
                        let id = p.id.clone();
                        Rc::new(move |c: &mut Config| {
                            c.ai.accounts.insert(id.clone(), s);
                        })
                    };
                    l.pick(&p.name, &sub, &[(tr("On the bar"), Seat::Bar), (tr("In the panel"), Seat::Panel), (tr("Hidden"), Seat::Hidden)].map(|(n, s)| (n, seat == s, to(s))));
                }
            }
            l.section(tr("On the bar"));
            l.pick(
                tr("How much to show"),
                tr("A click always shows everything"),
                picks!(cfg.ai.detail, ai.detail; tr("Only rings") => Detail::Rings, tr("Numbers") => Detail::Numbers, tr("Names too") => Detail::Names),
            );
            l.pick(tr("Numbers and rings show"), "", picks!(cfg.ai.count, ai.count; tr("What is left") => Count::Left, tr("What is used") => Count::Used));
            l.pick(tr("Which limit"), "", picks!(cfg.ai.number, ai.number; tr("The most used") => Number::Fullest, tr("Session") => Number::Session, tr("Week") => Number::Week));
            l.section(tr("Notifications"));
            l.toggle(tr("Tell me about my limits"), tr("When one is nearly used up, and when it is back"), cfg.ai.warn, |c| c.ai.warn ^= true);
        }
        Page::Feeds => {
            l.section(tr("Icon group order"));
            for &group in &cfg.bar.status_order {
                let row = l.a.cut_top(43.0);
                if l.dry {
                    continue;
                }
                let (name, glyph) = match group {
                    StatusGroup::Weather => (tr("Weather"), g::GLOBE),
                    StatusGroup::Language => (tr("Keyboard language"), g::KEYBOARD),
                    StatusGroup::Microphone => (tr("Microphone"), g::MIC),
                    StatusGroup::System => (tr("System icons"), g::SPEAKER),
                    StatusGroup::Music => (tr("Music"), g::PLAY),
                    StatusGroup::Clock => (tr("Date and time"), g::CALENDAR),
                };
                let c = l.ui.c;
                let r = row.inset(0.0, 2.0);
                let moving = st.moving_group.is_some_and(|(source, _)| source == group);
                l.ui.p.fill(r, ROW_RADIUS, if moving { c.accent.alpha(0.22) } else { c.card });
                if let Some((source, target)) = st.moving_group {
                    if target == group && source != group {
                        let index = |g| cfg.bar.status_order.iter().position(|x| *x == g);
                        let y = if index(source) < index(target) { row.bottom() } else { row.y };
                        l.ui.p.fill(rect(row.x, y - 1.0, row.w, 2.0), 1.0, c.accent);
                    }
                }
                let mut q = r.inset(16.0, 0.0);
                for x in [0.0, 5.0] {
                    for y in [-5.0, 0.0, 5.0] {
                        l.ui.p.circle(q.x + x, q.cy() + y, 1.4, c.dim);
                    }
                }
                q.cut_left(19.0);
                l.ui.p.icon(glyph, q.cut_left(22.0), 14.0, c.dim);
                q.cut_left(8.0);
                l.ui.text(name, q, 13.5, 400, c.text);
                l.ui.spot(row, name, ROW_RADIUS, Act::None).status_group = Some(group);
            }
            l.section(tr("Clock and status"));
            l.toggle(tr("Show microphone"), "", cfg.bar.show_mic, |c| c.bar.show_mic ^= true);
            if cfg.bar.show_mic {
                l.toggle(tr("Separate microphone button"), "", cfg.bar.separate_mic, |c| c.bar.separate_mic ^= true);
            }
            l.toggle(tr("Keyboard language"), "", cfg.bar.show_language, |c| c.bar.show_language ^= true);
            l.toggle(tr("Show date"), "", cfg.bar.show_date, |c| c.bar.show_date ^= true);
            l.toggle(tr("Show album cover"), "", cfg.bar.show_cover, |c| c.bar.show_cover ^= true);

            l.pick(tr("Clock"), "", picks!(cfg.general.clock, general.clock; tr("Automatic") => Clock::Auto, "24 h" => Clock::H24, "12 h" => Clock::H12));
            l.toggle(tr("Week starts on Monday"), "", cfg.general.week_starts_monday, |c| c.general.week_starts_monday ^= true);
            l.section(tr("Calendars"));
            for (i, u) in cfg.feeds.calendars.iter().enumerate() {
                l.button(
                    &short_url(u),
                    tr("Refreshes every half hour"),
                    tr("Remove"),
                    Act::Set(Rc::new(move |c| {
                        if i < c.feeds.calendars.len() {
                            c.feeds.calendars.remove(i);
                        }
                    })),
                );
            }
            l.field(tr("Add a calendar"), tr("Private .ics address from Google, Outlook or Apple"), Field::Calendar, "https://…");
            l.toggle(tr("Scroll long titles"), "", cfg.look.marquee, |c| c.look.marquee ^= true);
            l.toggle(tr("Colour from the album cover"), "", cfg.look.album_colour, |c| c.look.album_colour ^= true);
            l.section(tr("Home panel"));
            l.toggle(tr("Music"), "", cfg.home.media, |c| c.home.media ^= true);
            l.toggle(tr("Timer and focus"), "", cfg.home.timer, |c| c.home.timer ^= true);
            l.toggle(tr("Stash"), tr("Remembers what you copied"), cfg.home.stash, |c| c.home.stash ^= true);
            l.toggle(tr("To do"), "", cfg.home.todo, |c| c.home.todo ^= true);
            l.toggle(tr("Notifications"), "", cfg.home.notifications, |c| c.home.notifications ^= true);
            l.toggle(tr("Calendar"), "", cfg.home.calendar, |c| c.home.calendar ^= true);
            l.section(tr("Focus"));
            l.pick(tr("Length"), "", picks!(cfg.home.focus_minutes, home.focus_minutes; "15" => 15, "25" => 25, "45" => 45, "60" => 60, "90" => 90));
            l.section(tr("Weather"));
            match &cfg.weather.town {
                Some(t) => l.button(&t.name, &t.region, tr("Remove"), Act::Set(Rc::new(|c| c.weather.town = None))),
                None => {
                    l.field(tr("Town"), tr("Weather comes from Open-Meteo once you choose one"), Field::Town, tr("Search for a town"));
                    for t in st.towns.iter().take(6) {
                        l.button(&t.name, &t.region, tr("Choose"), Act::Town(t.clone()));
                    }
                }
            }
            l.pick(tr("Units"), "", picks!(cfg.weather.units, weather.units; "°C" => Units::Celsius, "°F" => Units::Fahrenheit));
        }
        Page::Privacy => {
            l.section(tr("What stays here"));
            l.note(tr("There is no account and no tracking. Notes, codes, clipboard and screen time live in one folder on this PC and are never sent anywhere."));
            l.toggle(tr("Remember what I copy"), tr("Passwords from password managers are always skipped"), cfg.feeds.clipboard, |c| c.feeds.clipboard ^= true);
            l.section(tr("What goes online"));
            l.note(tr("GitHub is asked for new versions, unless you switch that off. The rest only if you switch it on: weather (Open-Meteo), calendars at the addresses you add, public contributions from GitHub. Web searches open in your browser."));
            l.button(tr("Your data"), "", tr("Open folder"), Act::Url(smooth_platform::util::data_dir().to_string_lossy().into_owned()));
        }
        Page::Plugins => {
            use crate::frame::{label as t, Action as A, STABLE};
            let f = &st.frame;
            let status = if !f.enabled {
                t("Живые обои", "Live wallpapers", "Animowane tapety").into()
            } else if !f.ready {
                t("Плагин устанавливается отдельно", "Optional plugin · separate download", "Opcjonalna wtyczka do pobrania").into()
            } else if let Some(v) = f.version {
                format!("{v} · {}", if v == STABLE { t("Проверенная", "Verified", "Sprawdzona") } else { t("Совместимость не проверена", "Untested", "Niesprawdzona") })
            } else if f.path.is_some() {
                t("Версия неизвестна", "Unknown version", "Nieznana wersja").into()
            } else {
                t("Не установлен", "Not installed", "Nie zainstalowano").into()
            };
            if !f.details || !f.enabled {
                l.section(t("Плагины", "Plugins", "Wtyczki"));
                l.button(t("Каталог плагинов", "Plugin catalog", "Katalog wtyczek"), "CactusInHawaii/smooth-plugins", "GitHub", Act::Url("https://github.com/CactusInHawaii/smooth-plugins".into()));
                if let Some(mut r) = l.card("Frame Rust", &status, 94.0) {
                    if f.enabled {
                        let arrow = r.cut_right(46.0);
                        l.ui.icon_button(arrow.center(34.0, 34.0), '\u{E76C}', "Frame Rust", Act::Frame(A::Details));
                    }
                    l.ui.toggle(r, ROW_PAD, ROW_RADIUS, f.enabled, "Frame Rust", Act::Frame(A::Toggle));
                }
                if let Some(msg) = &f.message {
                    l.note(msg)
                }
                return;
            }
            let input = st.draft(Field::PluginSource);
            l.field(
                t("Источник плагина", "Plugin source", "Źródło wtyczki"),
                t("Ссылка на репозиторий или релиз GitHub", "GitHub repository or release URL", "Adres repozytorium lub wydania GitHub"),
                Field::PluginSource,
                crate::library::DEFAULT_REPO,
            );
            l.note(t(
                "Оставьте поле пустым для стандартного источника. Из форка можно скачать только копию с проверенной суммой SHA-256.",
                "Leave blank for the default source. Forks must provide the same verified SHA-256.",
                "Puste pole przywraca domyślne źródło. Kopia musi mieć zgodną sumę SHA-256.",
            ));
            if let Some((page, _)) = crate::library::plugin_source(input) {
                l.button(page.trim_start_matches("https://github.com/"), "smooth-frame-plugin.exe", "GitHub", Act::Url(page.clone()));
            } else {
                l.note(t("Ожидается https://github.com/владелец/репозиторий", "Expected https://github.com/owner/repo", "Wpisz https://github.com/owner/repo"));
            }
            if !f.ready {
                l.note(t(
                    "Smooth скачает плагин для управления живыми обоями из виджета. Сам движок Frame Rust устанавливается отдельно на следующем шаге.",
                    "Smooth downloads a plugin to control live wallpapers from the widget. The Frame Rust engine is installed separately in the next step.",
                    "Wtyczka pozwala sterować animowanymi tapetami w widżecie. Silnik Frame Rust instaluje się osobno w następnym kroku.",
                ));
                if !f.busy && crate::library::plugin_source(input).is_some() {
                    l.button(t("Установить плагин?", "Install plugin?", "Zainstalować wtyczkę?"), "Smooth · Frame Rust", t("Установить", "Install", "Zainstaluj"), Act::Frame(A::InstallBridge));
                    l.button(
                        t("Пропустить", "Skip", "Pomiń"),
                        t("Отключить плагин и предложения установки", "Disable plugin and install prompts", "Wyłącz wtyczkę i propozycje instalacji"),
                        t("Отключить", "Disable", "Wyłącz"),
                        Act::Frame(A::Toggle),
                    );
                }
                if let Some(msg) = &f.message {
                    l.note(msg)
                }
                return;
            }
            let check = if f.busy {
                t("Подождите…", "Please wait…", "Poczekaj…")
            } else if f.newer.is_some() {
                t("Обновить", "Update", "Aktualizuj")
            } else {
                t("Проверить обновления", "Check for updates", "Sprawdź aktualizacje")
            };
            let w = l.ui.p.measure(check, 13.0, 600) + 32.0;
            let ver = status;
            if let Some(mut r) = l.row(t("Выбор версии", "Version selection", "Wybór wersji"), &ver, w + 48.0) {
                let arrow = r.cut_right(40.0);
                l.ui.icon_button(arrow.center(32.0, 32.0), if f.expanded { '\u{E70E}' } else { '\u{E70D}' }, t("Версии", "Versions", "Wersje"), Act::Frame(A::Expand));
                l.ui.button(r.cut_right(w).center(w, 32.0), None, check, Kind::Normal, Act::Frame(if f.newer.is_some() { A::Ask(STABLE, false) } else { A::Check }));
            }
            if let Some((v, delete)) = f.pending {
                let question = if delete {
                    t("Удалить копию Smooth?", "Remove Smooth copy?", "Usunąć kopię Smooth?")
                } else if f.copies.contains(&v) {
                    t("Подключить версию?", "Use version?", "Użyć wersji?")
                } else {
                    t("Скачать Frame Rust?", "Download Frame Rust?", "Pobrać i zainstalować?")
                };
                if !delete && !f.copies.contains(&v) {
                    l.note(t(
                        "Frame Rust воспроизводит живые обои. Smooth скачает и распакует официальный ZIP для Windows. Если Frame Rust уже установлен, выберите «Указать папку».",
                        "Frame Rust plays live wallpapers. Smooth downloads and extracts the official Windows ZIP. Already installed? Choose its folder instead.",
                        "Frame Rust odtwarza animowane tapety. Smooth pobierze i rozpakuje oficjalne archiwum ZIP. Jeśli masz już Frame Rust, wskaż folder.",
                    ));
                    l.button(
                        "GitHub · aliumutidiz/frame-rust",
                        &format!("frame-rust-v{v}-win64-portable.zip"),
                        "GitHub",
                        Act::Url(format!("https://github.com/aliumutidiz/frame-rust/releases/tag/v{v}")),
                    );
                }
                if !delete && v != STABLE {
                    l.note(t("Совместимость не проверена. Некоторые функции могут не работать.", "Untested version. Some features may fail.", "Niektóre funkcje mogą nie działać."))
                }
                if delete && f.active(v) {
                    l.note(t("Воспроизведение остановится.", "Playback will stop.", "Odtwarzanie zostanie zatrzymane."))
                }
                if let Some(mut r) = l.row(&format!("{question}  {v}"), "", 194.0) {
                    l.ui.button(r.cut_right(96.0).center(92.0, 32.0), None, t("Да", "Yes", "Tak"), Kind::Normal, Act::Frame(A::Confirm));
                    l.ui.button(r.cut_right(96.0).center(92.0, 32.0), None, tr("Cancel"), Kind::Normal, Act::Frame(A::Cancel));
                }
            }
            if f.expanded {
                for v in f.versions() {
                    let local = f.copies.contains(&v);
                    let active = f.active(v);
                    let kind = if v == STABLE {
                        t("Проверенная", "Verified", "Sprawdzona")
                    } else if Some(v) == f.latest {
                        t("Последняя официальная", "Latest official", "Najnowsza oficjalna")
                    } else {
                        t("Локальная", "Local", "Lokalna")
                    };
                    let sub = if active {
                        t("Используется", "In use", "W użyciu")
                    } else if local {
                        t("Скачана", "Downloaded", "Pobrano")
                    } else {
                        t("Не скачана", "Not downloaded", "Nie pobrano")
                    };
                    if let Some(mut r) = l.row(&format!("{v} · {kind}"), sub, 212.0) {
                        if local {
                            l.ui.button(r.cut_right(104.0).center(98.0, 32.0), None, t("Удалить", "Delete", "Usuń"), Kind::Normal, Act::Frame(A::Ask(v, true)));
                        }
                        if !active {
                            l.ui.button(
                                r.cut_right(108.0).center(102.0, 32.0),
                                None,
                                if local { t("Выбрать", "Select", "Wybierz") } else { t("Скачать", "Download", "Pobierz") },
                                Kind::Normal,
                                Act::Frame(A::Ask(v, false)),
                            );
                        }
                    }
                }
            }
            if let Some(msg) = &f.message {
                l.note(msg)
            } else if let Some(v) = f.newer {
                l.note(&format!("{} {v}", t("Доступна проверенная версия", "Verified version available", "Dostępna wersja")))
            } else if let Some(time) = f.checked {
                l.note(&format!("{} · {}", t("Новых проверенных версий нет", "No new verified versions", "Brak nowych sprawdzonych wersji"), st.clock(minutes(time))))
            }
            l.switch(
                t("Предлагать обновления", "Suggest updates", "Proponuj aktualizacje"),
                t("Только проверенные версии", "Verified versions only", "Tylko sprawdzone wersje"),
                f.updates,
                Act::Frame(A::Updates),
            );
            let path = f.path.as_ref().map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|| "frame-rust.exe".into());
            let choose = t("Указать папку", "Choose folder", "Wybierz folder");
            let title = t("Папка Frame Rust", "Frame Rust folder", "Folder Frame Rust");
            if let Some(dir) = &f.path {
                let open = tr("Open folder");
                let w1 = l.ui.p.measure(choose, 13., 600) + 30.;
                let w2 = l.ui.p.measure(open, 13., 600) + 30.;
                if let Some(mut q) = l.row(title, &path, w1 + w2 + 8.) {
                    l.ui.button(q.cut_right(w1).center(w1, 32.), None, choose, Kind::Normal, Act::Frame(A::Choose));
                    q.cut_right(8.);
                    l.ui.button(q.cut_right(w2).center(w2, 32.), None, open, Kind::Normal, Act::Reveal(dir.join("frame-rust.exe").to_string_lossy().into_owned()));
                }
            } else {
                l.button(title, &path, choose, Act::Frame(A::Choose));
            }
        }
        Page::About => {
            l.section(smooth_core::APP);
            let u = &st.update;
            let title = format!("{} {}", tr("Version"), Version::own());
            let last = || u.looked.map_or(String::new(), |t| format!("{} {}", tr("looked at"), st.clock(minutes(t))));
            match (&u.stage, u.newer()) {
                (Stage::Fetching(_) | Stage::Ready, _) => drop(l.row(&title, tr("Fetching the new version"), 0.0)),
                (_, Some(r)) => l.button(&title, &tr("Smooth {} is here").replace("{}", &r.version.to_string()), tr("See what is new"), Act::Open(What::Update)),
                (Stage::Looking, _) => drop(l.row(&title, tr("Looking for a new version…"), 0.0)),
                (Stage::Failed(e), _) => l.button(&title, e, tr("Look again"), Act::LookForUpdate),
                (Stage::Rest, None) if u.looked.is_some() => l.button(&title, &format!("{} · {}", tr("This is the newest version"), last()), tr("Look again"), Act::LookForUpdate),
                (Stage::Rest, None) => l.button(&title, "", tr("Look for a new one"), Act::LookForUpdate),
            }
            use crate::frame::label as t;
            if let Ok(exe) = std::env::current_exe() {
                let folder = exe.parent().unwrap_or(&exe).to_string_lossy();
                l.button(t("Папка Smooth", "Smooth folder", "Folder Smooth"), &folder, tr("Open folder"), Act::Reveal(exe.to_string_lossy().into_owned()));
            }
            if crate::install::installed() {
                l.button(
                    t("Удаление через Windows", "Uninstall via Windows", "Odinstaluj w Windows"),
                    t("Найдите Smooth в списке приложений", "Find Smooth in the list of apps", "Znajdź Smooth na liście aplikacji"),
                    t("Открыть список", "Open apps", "Otwórz listę"),
                    Act::WindowsApps,
                );
            } else {
                l.button(
                    t("Установить для текущего пользователя", "Install for this user", "Zainstaluj dla tego użytkownika"),
                    t("Smooth перезапустится. Удаление через параметры Windows.", "Smooth restarts. Uninstall from Windows Settings.", "Smooth uruchomi się ponownie. Usuń w ustawieniach Windows."),
                    t("Установить", "Install", "Zainstaluj"),
                    Act::WindowsInstall,
                );
            }
            l.toggle(tr("Look for new versions"), tr("Asks GitHub a few times a day; nothing is installed by itself"), cfg.general.updates, |c| c.general.updates ^= true);
            l.note(tr("Free software under the GPL 3.0 licence. An independent project, not connected with Microsoft."));
            l.button(tr("Quit"), tr("The Windows taskbar comes back at once"), tr("Quit"), Act::Quit);
        }
    }
}

/// Limits from anywhere, in the format of `usage::own`.
const EXAMPLE: &str = r#"{"name": "Budget", "windows": [{"label": "Tokens", "used": 40, "of": 200, "resets_at": "2027-02-01", "minutes": 43200}]}"#;

fn accent(l: &mut List) {
    let st = l.ui.st;
    let cur = st.cfg.look.accent.clone();
    let Some(q) = l.row(tr("Accent"), tr("Automatic follows the wallpaper"), 290.0) else { return };
    let c = l.ui.c;
    let choices = ["", "#7aa2f7", "#a78bfa", "#f472b6", "#fb7185", "#fb923c", "#facc15", "#4ade80", "#2dd4bf"];
    let mut x = q.right();
    for hex in choices.iter().rev() {
        let r = rect(x - 28.0, q.cy() - 13.0, 26.0, 26.0);
        x -= 31.0;
        let col = smooth_core::color::Color::parse(hex).unwrap_or(st.accent);
        l.ui.p.circle(r.cx(), r.cy(), 10.0, col);
        if hex.is_empty() {
            l.ui.center("A", r, 11.0, 600, smooth_core::color::rgb(0x101014));
        }
        if *hex == cur {
            l.ui.p.ring(r.cx(), r.cy(), 12.6, 1.8, 1.0, c.text, c.text);
        }
        let v = hex.to_string();
        let name = if hex.is_empty() { tr("Automatic") } else { hex };
        l.ui.spot(r, name, 13.0, Act::Set(Rc::new(move |c| c.look.accent = v.clone()))).role = Role::Radio(*hex == cur);
    }
}

fn short_url(u: &str) -> String {
    let host = u.split("//").nth(1).unwrap_or(u).split('/').next().unwrap_or(u);
    format!("{host}/…")
}

pub(super) fn widget_preferences(ui: &mut Ui, a: Rect) {
    let mut list = List { ui, a, dry: false };
    wallpaper_preferences(&mut list);
}
fn wallpaper_preferences(l: &mut List) {
    use crate::frame::label as t;
    let b = &l.ui.st.cfg.bar;
    l.toggle(t("Автоматическая сетка", "Automatic grid", "Automatyczna siatka"), "", b.wallpaper_auto, |c| c.bar.wallpaper_auto = !c.bar.wallpaper_auto);
    if !b.wallpaper_auto {
        for (columns, n, label) in [(true, b.wallpaper_columns, tr("Columns")), (false, b.wallpaper_rows, tr("Rows"))] {
            if let Some(mut q) = l.row(label, "", 180.0) {
                q.x += 2.;
                for x in (2..=5).rev() {
                    l.ui.button(
                        q.cut_right(44.0).center(40.0, 32.0),
                        None,
                        &x.to_string(),
                        if n == x { Kind::Primary } else { Kind::Normal },
                        Act::Set(Rc::new(move |c| if columns { c.bar.wallpaper_columns = x } else { c.bar.wallpaper_rows = x })),
                    );
                }
            }
        }
    }
    l.toggle(t("Названия обоев", "Wallpaper titles", "Nazwy tapet"), "", b.wallpaper_names, |c| c.bar.wallpaper_names = !c.bar.wallpaper_names);
    l.toggle(t("Анимация при наведении", "Hover animation", "Animacja po najechaniu"), "", b.wallpaper_hover, |c| c.bar.wallpaper_hover = !c.bar.wallpaper_hover);
    l.button("Frame Rust", "", t("Настройки плагина", "Plugin settings", "Ustawienia wtyczki"), Act::Open(What::Settings(Page::Plugins)));
}
