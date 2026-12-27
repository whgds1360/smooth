//! Quick settings: what the status island grows into.
use super::bar::{battery_glyph, net_glyph, percent, volume_glyph};
use crate::state::*;
use crate::ui::*;
use smooth_core::config::{Island, QuickTile};
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};
use smooth_platform::power::Mode;
use std::rc::Rc;

const W: f32 = 384.0;
const PAD: f32 = 16.0;
const TRAY_COLS: usize = 8;

fn tray_cols(st: &State, count: usize) -> usize {
    if st.cfg.bar.tray_auto { auto_cols(count) } else { st.cfg.bar.tray_columns.clamp(1, 9) }
}

fn auto_cols(count: usize) -> usize {
    count.max(1).div_ceil(count.div_ceil(TRAY_COLS).max(1))
}

fn row_sizes(count: usize, cols: usize, balance: bool) -> impl Iterator<Item = usize> {
    let rows = count.div_ceil(cols);
    (0..rows).map(move |i| {
        if balance { count / rows + usize::from(i < count % rows) } else { cols.min(count - i * cols) }
    })
}

fn tray_width(count: usize, scale: f32) -> f32 {
    // Leave enough room for the empty-state message.
    let cols = if count == 0 { 4 } else { auto_cols(count) };
    let cell = (W - 2.0 * PAD) / TRAY_COLS as f32;
    2.0 * PAD + cols as f32 * cell * scale
}

fn tray_row(area: Rect, count: usize, cols: usize) -> Rect {
    area.center(area.w * count as f32 / cols as f32, area.h)
}

#[test]
fn automatic_tray_balances_rows_only_in_auto_mode() {
    let sizes = |n| row_sizes(n, auto_cols(n), true).collect::<Vec<_>>();
    assert!(sizes(0).is_empty());
    assert_eq!(sizes(8), [8]);
    assert_eq!(sizes(9), [5, 4]);
    assert_eq!(sizes(10), [5, 5]);
    assert_eq!(sizes(19), [7, 6, 6]);
    assert_eq!(tray_width(10, 1.0), tray_width(5, 1.0));
    assert_eq!(row_sizes(10, 8, false).collect::<Vec<_>>(), [8, 2]);
}

#[test]
fn tray_fits_visible_icons_and_centers_the_last_row() {
    for scale in [0.85, 1.0, 1.25] {
        for count in 1..=17 {
            let width = tray_width(count, scale);
            let area = rect(PAD, PAD, width - 2.0 * PAD, 42.0 * scale);
            let cols = auto_cols(count);
            let last = (count - 1) % cols + 1;
            let row = tray_row(area, last, cols);
            assert!((row.cx() - width / 2.0).abs() < 0.01);
            assert!((row.w / last as f32 - 44.0 * scale).abs() < 0.01);
        }
    }
    assert_eq!(tray_width(5, 1.0), 252.0);
    assert_eq!(tray_width(8, 1.0), W);
    assert!(tray_width(0, 1.0) > tray_width(1, 1.0));
}

fn tray(st: &State) -> Vec<TrayItem> {
    let icons = st.tray.iter().enumerate().filter(|(_, i)| !i.hidden && !i.of_windows() && i.image.is_some()).map(|(i, _)| TrayItem::Icon(i));
    st.cfg.general.mini_bin.then_some(TrayItem::RecycleBin).into_iter().chain(icons).collect()
}
fn brightness(st: &State, ctx: Ctx) -> Option<&smooth_platform::power::Screen> {
    st.screens.iter().find(|s| s.monitor == ctx.monitor)
}

#[test]
fn recycle_bin_can_be_the_only_tray_item() {
    let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: smooth_core::config::Lang::En };
    let mut st = State::new(Default::default(), look);
    assert!(tray(&st).is_empty());
    st.cfg.general.mini_bin = true;
    assert_eq!(tray(&st), [TrayItem::RecycleBin]);
}

#[test]
fn manual_tray_grid_keeps_its_size_until_auto_is_restored() {
    let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: smooth_core::config::Lang::En };
    let mut st = State::new(Default::default(), look);
    let ctx = Ctx { apps: 0, monitor: 1, w: 1920.0, h: 1080.0 };
    st.cfg.general.mini_bin = true;
    st.cfg.bar.tray_auto = false;
    st.cfg.bar.tray_columns = 3;
    st.cfg.bar.tray_rows = 2;
    assert_eq!(size(&st, ctx, Quick::Tray), (164.0, 116.0));
    assert_eq!(7usize.div_ceil(tray_cols(&st, 7)), 3);
    st.cfg.bar.tray_auto = true;
    assert_eq!(size(&st, ctx, Quick::Tray), (76.0, 74.0));
}

#[test]
fn brightness_never_controls_a_different_screen() {
    let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: smooth_core::config::Lang::En };
    let mut st = State::new(Default::default(), look);
    let ctx = Ctx { apps: 10, monitor: 1, w: 1920.0, h: 1080.0 };
    st.screens.push(smooth_platform::power::Screen { monitor: 2, level: 0.5 });
    assert!(brightness(&st, ctx).is_none());
    st.screens.push(smooth_platform::power::Screen { monitor: 1, level: 0.3 });
    assert_eq!(brightness(&st, ctx).unwrap().level, 0.3);
}

const TILE_ROW: f32 = 74.0;
const EDIT_ROW: f32 = 48.0;

fn visible_tiles(st: &State) -> impl Iterator<Item = QuickTile> + '_ {
    QuickTile::ALL.iter().copied().filter(|t| !st.cfg.bar.hidden_tiles.contains(t))
}

#[test]
fn hidden_tiles_release_whole_rows_and_keep_the_editor_available() {
    let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: smooth_core::config::Lang::En };
    let mut st = State::new(Default::default(), look);
    let ctx = Ctx { apps: 10, monitor: 1, w: 1920.0, h: 1080.0 };
    let height = size(&st, ctx, Quick::Main).1;
    let editor = size(&st, ctx, Quick::EditTiles);
    for (i, &tile) in QuickTile::ALL.iter().enumerate() {
        st.cfg.bar.hidden_tiles.push(tile);
        assert_eq!(visible_tiles(&st).collect::<Vec<_>>(), &QuickTile::ALL[i + 1..]);
        assert_eq!(size(&st, ctx, Quick::Main).1, height - ((i + 1) / 4) as f32 * TILE_ROW);
    }
    assert_eq!(size(&st, ctx, Quick::EditTiles), editor);
}

pub fn size(st: &State, ctx: Ctx, q: Quick) -> (f32, f32) {
    let scale = st.cfg.bar.tray_size.factor();
    let h = match q {
        Quick::Tray => {
            let count = tray(st).len();
            let cols = tray_cols(st, count);
            let rows = if st.cfg.bar.tray_auto { count.div_ceil(cols).max(1) } else { st.cfg.bar.tray_rows };
            let width = if st.cfg.bar.tray_auto { tray_width(count, scale) } else { 2.0 * PAD + cols as f32 * 44.0 * scale };
            return (width, (PAD * 2.0 + rows as f32 * 42.0 * scale).min(ctx.h - 100.0));
        }
        Quick::Main => {
            let sliders = 1.0 + brightness(st, ctx).is_some() as u8 as f32;
            let n = if st.cfg.bar.order.contains(&Island::Tray) { 0.0 } else { tray(st).len().div_ceil(TRAY_COLS) as f32 };
            let tiles = visible_tiles(st).count().div_ceil(4) as f32 * TILE_ROW;
            PAD * 2.0 + 2.0 * 62.0 + 8.0 + 12.0 + sliders * 48.0 + tiles + 4.0 + if n > 0.0 { n * 42.0 * scale + 8.0 } else { 0.0 } + 36.0
        }
        Quick::EditTiles => PAD * 2.0 + 48.0 + QuickTile::ALL.len() as f32 * EDIT_ROW,
        Quick::Wifi | Quick::Bluetooth => 440.0,
        Quick::Sound | Quick::Input => (PAD * 2.0 + 48.0 + sound_height(st, q)).min(620.0),
        Quick::Power => PAD * 2.0 + 48.0 + if st.battery.is_some() { 76.0 } else { 0.0 } + if available_mode(st).is_some() { 80.0 } else { 0.0 } + 28.0 + st.plans.len() as f32 * 42.0 + 44.0,
    };
    (W, h.min(ctx.h - 24.0))
}

pub fn draw(ui: &mut Ui, q: Quick) {
    let a = ui.p.area().inset(PAD, PAD);
    match q {
        Quick::Tray => {
            let count = tray(ui.st).len();
            let rows = count.div_ceil(tray_cols(ui.st, count));
            if rows == 0 {
                ui.center(tr("Nothing here yet"), a, 13.0, 400, ui.c.dim);
            } else {
                ui.out.body = Some((a, rows as f32 * 42.0 * ui.st.cfg.bar.tray_size.factor()));
            }
        }
        Quick::Main => main(ui, a),
        Quick::EditTiles => {
            let mut a = a;
            head(ui, &mut a, tr("Edit quick tiles"), None);
            ui.out.body = Some((a, QuickTile::ALL.len() as f32 * EDIT_ROW));
        }
        Quick::Wifi => wifi(ui, a),
        Quick::Bluetooth => bluetooth(ui, a),
        Quick::Sound | Quick::Input => {
            let mut a = a;
            let input = q == Quick::Input;
            let tabs = ui.st.net.bluetooth.is_some();
            head(ui, &mut a, if input && !tabs { tr("Microphone") } else { tr("Sound") }, None);
            if tabs {
                ui.segments(a.cut_top(36.0), &[
                    (tr("Output").into(), !input, Act::Open(What::Quick(Quick::Sound))),
                    (tr("Input").into(), input, Act::Open(What::Quick(Quick::Input))),
                ]);
                a.cut_top(8.0);
            }
            ui.out.body = Some((a, sound_height(ui.st, q) - if tabs { 44.0 } else { 0.0 }));
        }
        Quick::Power => power(ui, a),
    }
}

fn sound_height(st: &State, q: Quick) -> f32 {
    let tabs = if st.net.bluetooth.is_some() { 44.0 } else { 0.0 };
    tabs + if q == Quick::Input {
        112.0 + st.sound.input.devices.len() as f32 * 44.0 + st.in_use.microphone.len() as f32 * 26.0
    } else {
        72.0 + st.sound.devices.len() as f32 * 44.0 + st.sound.sessions.len().max(1) as f32 * 56.0
    }
}

pub fn mic_icon(st: &State) -> char {
    if st.sound.input.muted { '\u{EC54}' } else { g::MIC }
}
pub fn mic_tip(st: &State) -> String {
    if st.sound.input.id.is_empty() { return tr("Not available").into(); }
    let mut text = format!("{} · {}", tr("Microphone"), if st.sound.input.muted { tr("Off") } else { tr("On") });
    for m in &st.in_use.microphone { text.push_str(&format!(" · {} {}", st.app_name(m), tr("is listening"))); }
    text
}

fn head(ui: &mut Ui, a: &mut Rect, title: &str, switch: Option<(bool, Act)>) {
    let mut h = a.cut_top(36.0);
    a.cut_top(12.0);
    ui.icon_button(h.cut_left(34.0).center(32.0, 32.0), g::BACK, tr("Back"), Act::Open(What::Quick(Quick::Main)));
    h.cut_left(8.0);
    if let Some((on, act)) = switch {
        ui.toggle(h.cut_right(46.0), 0.0, 12.0, on, title, act);
    }
    ui.text(title, h, 15.0, 600, ui.c.text);
}

/// A wide tile: the left part switches, the arrow leads further.
#[allow(clippy::too_many_arguments)]
fn wide(ui: &mut Ui, r: Rect, glyph: char, title: &str, sub: &str, on: bool, act: Act, more: Option<Act>) {
    let c = ui.c;
    ui.p.fill(r, 17.0, if on { c.accent.alpha(0.24) } else { c.card });
    let audio = matches!(act, Act::Mute | Act::MicMute);
    let primary = if audio { more.clone().unwrap_or_else(|| act.clone()) } else { act.clone() };
    let s = ui.spot(r, &format!("{title}: {sub}"), 17.0, primary);
    s.role = Role::Toggle(on);
    let mut a = r.inset(11.0, 0.0);
    let i = a.cut_left(36.0).center(36.0, 36.0);
    ui.p.circle(i.cx(), i.cy(), 18.0, if on { c.accent } else { c.track });
    if audio { ui.spot(i, title, 18.0, act).role = Role::Toggle(on); }
    ui.p.icon(glyph, i, 16.0, if on { c.on_accent } else { c.text });
    a.cut_left(10.0);
    if let Some(m) = more {
        let b = a.cut_right(22.0);
        ui.p.icon(g::RIGHT, b, 11.0, c.dim);
        ui.spot(rect(b.x - 6.0, r.y, r.right() - b.x + 6.0, r.h), &format!("{title}: {}", tr("more")), 17.0, m);
    }
    ui.text(title, rect(a.x, a.cy() - 18.0, a.w, 18.0), 13.0, 600, c.text);
    ui.text(sub, rect(a.x, a.cy() + 1.0, a.w, 16.0), 11.5, 400, c.dim);
}

fn small(ui: &mut Ui, r: Rect, glyph: char, label: &str, on: Option<bool>, act: Act) {
    let c = ui.c;
    let lit = on == Some(true);
    ui.p.fill(r, 15.0, if lit { c.accent } else { c.card });
    ui.p.icon(glyph, rect(r.x, r.y + 9.0, r.w, 24.0), 17.0, if lit { c.on_accent } else { c.text });
    ui.center(label, rect(r.x + 3.0, r.bottom() - 25.0, r.w - 6.0, 16.0), 10.8, 400, if lit { c.on_accent } else { c.dim });
    let s = ui.spot(r, label, 15.0, act);
    if let Some(v) = on {
        s.role = Role::Toggle(v);
    }
}

fn available_mode(st: &State) -> Option<Mode> {
    st.mode.filter(|_| smooth_platform::power::supports_modes(&st.plans))
}

pub fn mode_name(m: Mode) -> &'static str {
    match m {
        Mode::Efficiency => tr("Efficiency"),
        Mode::Balanced => tr("Balanced"),
        Mode::Performance => tr("Performance"),
    }
}

fn tray_icons(ui: &mut Ui, a: &mut Rect, standalone: bool) {
    let st = ui.st;
    let scale = st.cfg.bar.tray_size.factor();
    let icons = tray(st);
    if !icons.is_empty() {
        let cols = if standalone { tray_cols(st, icons.len()) } else { TRAY_COLS };
        let mut remaining = icons.as_slice();
        for n in row_sizes(icons.len(), cols, standalone && st.cfg.bar.tray_auto) {
            let (row, rest) = remaining.split_at(n);
            remaining = rest;
            let area = a.cut_top(42.0 * scale);
            let cells = if standalone {
                tray_row(area, row.len(), cols).columns(row.len(), 0.0)
            } else {
                area.columns(TRAY_COLS, 0.0)
            };
            for (&item, r) in row.iter().zip(cells) {
                let q = r.inset(2.0, 2.0);
                let TrayItem::Icon(i) = item else {
                    let tip = format!("{} · {}", tr("Recycle Bin"), tr("Right-click to open, double-click to empty"));
                    let s = ui.spot(q, &tip, 11.0, Act::Tray(item));
                    s.alt = Act::Url("shell:RecycleBinFolder".into());
                    s.tip = Some(tip);
                    ui.p.icon(g::DELETE, q, 17.0 * scale, ui.c.text);
                    continue;
                };
                let t = &st.tray[i];
                let tip = if t.tip.is_empty() { tr("App in the background").to_string() } else { t.tip.replace(['\r', '\n'], " ") };
                let s = ui.spot(q, &tip, 11.0, Act::Tray(item));
                s.alt = Act::TrayMenu(i);
                s.tip = Some(tip);
                ui.picture(&IconRef::File(format!("tray:{i}")), q.center(16.0 * scale, 16.0 * scale));
            }
        }
        a.cut_top(8.0);
    }
}

fn tile_info(tile: QuickTile) -> (char, &'static str) {
    match tile {
        QuickTile::Quiet => (g::BELL, tr("Quiet")),
        QuickTile::Focus => (g::FOCUS, tr("Focus")),
        QuickTile::Theme => (g::BRUSH, tr("Theme")),
        QuickTile::Screenshot => (g::PICTURE, tr("Screenshot")),
        QuickTile::Picker => (g::PICKER, tr("Colour picker")),
        QuickTile::NightLight => (g::NIGHT, tr("Night light")),
        QuickTile::Cast => (g::CAST, tr("Cast")),
        QuickTile::Accessibility => (g::ACCESS, tr("Accessibility")),
    }
}

fn main(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let n = &st.net;
    let row = a.cut_top(62.0).columns(2, 8.0);
    let separate = n.bluetooth.is_none();
    let sound_at = row[0];
    let row = if separate { [row[1], row[0]] } else { [row[0], row[1]] };
    let name = if n.name.is_empty() { tr("Not connected") } else { &n.name };
    match n.wifi {
        Some(on) if n.wireless || n.name.is_empty() => {
            wide(ui, row[0], if on { net_glyph(st) } else { g::WIFI[0] }, "Wi-Fi", if on { name } else { tr("Off") }, on, Act::Wifi(!on), Some(Act::Open(What::Quick(Quick::Wifi))))
        }
        w => wide(
            ui,
            row[0],
            net_glyph(st),
            tr("Network"),
            name,
            n.online,
            if w.is_some() { Act::Open(What::Quick(Quick::Wifi)) } else { Act::Url("ms-settings:network".into()) },
            w.map(|_| Act::Open(What::Quick(Quick::Wifi))),
        ),
    }
    let bt = n.bluetooth.unwrap_or(false);
    let sub = match n.devices.iter().find(|d| d.connected) {
        _ if n.bluetooth.is_none() => tr("Not available"),
        _ if !bt => tr("Off"),
        Some(d) => &d.name,
        None => tr("On"),
    };
    if !separate { wide(ui, row[1], g::BLUETOOTH, "Bluetooth", sub, bt, Act::Bluetooth(!bt), n.bluetooth.map(|_| Act::Open(What::Quick(Quick::Bluetooth)))); }
    a.cut_top(8.0);
    let row = a.cut_top(62.0).columns(2, 8.0);
    if separate {
        let mic = &st.sound.input;
        let sub = if mic.id.is_empty() { tr("Not available") } else if mic.muted { tr("Off") } else { tr("On") };
        wide(ui, row[0], mic_icon(st), tr("Microphone"), sub, !mic.id.is_empty() && !mic.muted, Act::MicMute, Some(Act::Open(What::Quick(Quick::Input))));
    }
    let out = st.sound.devices.iter().find(|d| d.id == st.sound.device);
    wide(
        ui,
        if separate { sound_at } else { row[0] },
        if out.is_some_and(|d| d.headphones) { g::HEADPHONES } else { g::SPEAKER },
        tr("Sound"),
        out.map_or(tr("No output"), |d| &d.name),
        !st.sound.muted && out.is_some(),
        Act::Mute,
        Some(Act::Open(What::Quick(Quick::Sound))),
    );
    let plan = available_mode(st).map(mode_name).or(st.plans.iter().find(|p| p.active).map(|p| p.name.as_str())).unwrap_or("");
    let saver = st.battery.is_some_and(|b| b.saver) || st.mode == Some(Mode::Efficiency);
    wide(ui, row[1], if saver { g::LEAF } else { g::SPEED }, tr("Power"), plan, saver, Act::Open(What::Quick(Quick::Power)), Some(Act::Open(What::Quick(Quick::Power))));
    a.cut_top(12.0);
    if let Some(s) = brightness(st, ui.ctx) {
        ui.slider(a.cut_top(38.0), s.level, Some(g::SUN), tr("Brightness"), Slide::Brightness(s.monitor));
        a.cut_top(10.0);
    }
    ui.slider(a.cut_top(38.0), if st.sound.muted { 0.0 } else { st.sound.volume }, Some(volume_glyph(st)), tr("Volume"), Slide::Volume);
    a.cut_top(10.0);

    let focus = st.timer.as_ref().is_some_and(|t| t.focus);
    let mut tiles = visible_tiles(st).peekable();
    while tiles.peek().is_some() {
        for (tile, r) in tiles.by_ref().take(4).zip(a.cut_top(TILE_ROW - 8.0).columns(4, 8.0)) {
            let (glyph, mut label) = tile_info(tile);
            let (on, act) = match tile {
                QuickTile::Quiet => (Some(st.cfg.alerts.do_not_disturb), Act::Set(Rc::new(|c| c.alerts.do_not_disturb ^= true))),
                QuickTile::Focus => (Some(focus), if focus { Act::TimerStop } else { Act::Focus }),
                QuickTile::Theme => {
                    use smooth_core::config::Theme;
                    let dark = c.dark;
                    label = if dark { tr("Dark") } else { tr("Light") };
                    (Some(dark), Act::Set(Rc::new(move |c| c.look.theme = if dark { Theme::Light } else { Theme::Dark })))
                }
                QuickTile::Screenshot => (None, Act::Url("ms-screenclip:".into())),
                QuickTile::Picker => (None, Act::ColorPicker),
                QuickTile::NightLight => (None, Act::Url("ms-settings:nightlight".into())),
                QuickTile::Cast => (None, Act::Url("ms-settings-connectabledevices:devicediscovery".into())),
                QuickTile::Accessibility => (None, Act::Url("ms-settings:easeofaccess".into())),
            };
            small(ui, r, glyph, label, on, act);
        }
        a.cut_top(8.0);
    }
    a.cut_top(4.0);
    if !st.cfg.bar.order.contains(&Island::Tray) {
        tray_icons(ui, &mut a, false);
    }
    let mut foot = a.cut_top(36.0);
    let edit = tr("Edit quick tiles");
    ui.icon_button(foot.cut_left(36.0), g::EDIT, edit, Act::Open(What::Quick(Quick::EditTiles))).tip = Some(edit.into());
    foot.cut_left(4.0);
    ui.icon_button(foot.cut_right(36.0), g::POWER, tr("Power"), Act::Open(What::Menu(Menu::Power)));
    ui.icon_button(foot.cut_right(36.0), g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::General)));
    ui.icon_button(foot.cut_right(36.0), g::LOCK, tr("Lock"), Act::Session(Session::Lock));
    if let Some(b) = &st.battery {
        ui.p.icon(battery_glyph(b), foot.cut_left(24.0), 18.0, c.text);
        foot.cut_left(6.0);
        let left = b.minutes.map(|m| format!(" · {}", smooth_core::date::span(m as i64 * 60))).unwrap_or_default();
        ui.text(&format!("{}%{left}", b.percent), foot, 12.5, 400, c.dim);
    } else if !st.sound.input.id.is_empty() {
        let tip = mic_tip(st);
        ui.icon_button(foot.cut_left(32.0), mic_icon(st), &tip, Act::MicMute).tip = Some(tip.clone());
    }
}

fn wifi(ui: &mut Ui, mut a: Rect) {
    let st = ui.st;
    let on = st.net.wifi.unwrap_or(false);
    head(ui, &mut a, "Wi-Fi", st.net.wifi.map(|on| (on, Act::Wifi(!on))));
    let foot = a.cut_bottom(36.0);
    ui.button(foot, None, tr("Network settings"), Kind::Normal, Act::Url("ms-settings:network-wifi".into()));
    a.cut_bottom(10.0);
    if !on {
        ui.empty(a, g::WIFI[0], tr("Wi-Fi is off"), "");
    } else if st.net.blocked {
        ui.empty(rect(a.x, a.y, a.w, a.h - 40.0), g::PLACE, tr("Windows hides the network list"), tr("Allow location access for desktop apps"));
        ui.button(rect(a.cx() - 90.0, a.bottom() - 110.0, 180.0, 34.0), None, tr("Open settings"), Kind::Normal, Act::Url("ms-settings:privacy-location".into()));
    } else if st.net.networks.is_empty() {
        ui.empty(a, g::WIFI[4], tr("Looking for networks…"), "");
    } else {
        let ask = st.wifi_ask.is_some() as u8 as f32 * 46.0;
        ui.out.body = Some((a, st.net.networks.len() as f32 * 48.0 + ask));
    }
}

fn bluetooth(ui: &mut Ui, mut a: Rect) {
    let st = ui.st;
    let on = st.net.bluetooth.unwrap_or(false);
    head(ui, &mut a, "Bluetooth", st.net.bluetooth.map(|on| (on, Act::Bluetooth(!on))));
    let foot = a.cut_bottom(36.0);
    ui.button(foot, Some(g::ADD), tr("Devices"), Kind::Normal, Act::Url("ms-settings:bluetooth".into()));
    a.cut_bottom(10.0);
    if !on {
        ui.empty(a, g::BLUETOOTH, tr("Bluetooth is off"), "");
    } else if st.net.devices.is_empty() {
        ui.empty(a, g::BLUETOOTH, tr("No paired devices"), "");
    } else {
        ui.out.body = Some((a, st.net.devices.len() as f32 * 48.0));
    }
}

fn power(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    head(ui, &mut a, tr("Power"), None);
    if let Some(b) = &st.battery {
        let mut r = a.cut_top(64.0);
        a.cut_top(12.0);
        ui.card(r);
        r = r.inset(16.0, 0.0);
        let ring = r.cut_left(44.0);
        let col = if b.percent <= 15 && !b.plugged { c.bad } else { c.good };
        ui.p.ring(ring.cx(), ring.cy(), 18.0, 4.5, b.percent as f32 / 100.0, col, c.track);
        r.cut_left(12.0);
        ui.text(&format!("{}%", b.percent), rect(r.x, r.cy() - 21.0, r.w, 22.0), 17.0, 600, c.text);
        let sub = if b.charging {
            tr("Charging").to_string()
        } else if b.plugged {
            tr("Plugged in").to_string()
        } else {
            b.minutes.map_or(tr("On battery").to_string(), |m| format!("{} {}", smooth_core::date::span(m as i64 * 60), tr("left")))
        };
        ui.text(&sub, rect(r.x, r.cy() + 2.0, r.w, 18.0), 12.5, 400, c.dim);
    }
    if let Some(m) = available_mode(st) {
        ui.text(tr("Mode"), a.cut_top(28.0).inset(4.0, 0.0), 12.5, 600, c.dim);
        let items: Vec<_> = [Mode::Efficiency, Mode::Balanced, Mode::Performance].into_iter().map(|x| (mode_name(x).to_string(), x == m, Act::Mode(x))).collect();
        ui.segments(a.cut_top(40.0), &items);
        a.cut_top(12.0);
    }
    ui.text(tr("Plan"), a.cut_top(28.0).inset(4.0, 0.0), 12.5, 600, c.dim);
    for p in &st.plans {
        let r = a.cut_top(42.0).inset(0.0, 2.0);
        choice(ui, r, &p.name, p.active, Act::Plan(p.id));
    }
    a.cut_top(8.0);
    ui.button(a.cut_top(36.0), None, tr("Power settings"), Kind::Normal, Act::Url("powercfg.cpl".into()));
}

fn choice(ui: &mut Ui, r: Rect, label: &str, on: bool, act: Act) {
    let c = ui.c;
    ui.p.fill(r, 12.0, if on { c.accent.alpha(0.22) } else { c.card });
    let mut a = r.inset(14.0, 0.0);
    if on {
        ui.p.icon(g::CHECK, a.cut_right(20.0), 13.0, c.accent);
    }
    ui.text(label, a, 13.0, if on { 600 } else { 400 }, c.text);
    ui.spot(r, label, 12.0, act).role = Role::Radio(on);
}

pub fn body(ui: &mut Ui, q: Quick) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    match q {
        Quick::Tray => tray_icons(ui, &mut a, true),
        Quick::EditTiles => {
            for &tile in QuickTile::ALL {
                let (glyph, label) = tile_info(tile);
                let shown = !st.cfg.bar.hidden_tiles.contains(&tile);
                let r = a.cut_top(EDIT_ROW).inset(0.0, 2.0);
                ui.p.fill(r, 12.0, c.card);
                let mut text = r.inset(12.0, 0.0);
                ui.p.icon(glyph, text.cut_left(24.0), 16.0, if shown { c.accent } else { c.dim });
                text.cut_left(10.0);
                text.cut_right(54.0);
                ui.text(label, text, 13.0, 400, c.text);
                let change = Act::Set(Rc::new(move |cfg| {
                    let hidden = &mut cfg.bar.hidden_tiles;
                    if hidden.contains(&tile) {
                        hidden.retain(|t| *t != tile);
                    } else {
                        hidden.push(tile);
                    }
                }));
                ui.toggle(r, 12.0, 12.0, shown, label, change);
            }
        }
        Quick::Wifi => {
            for w in &st.net.networks {
                let r = a.cut_top(48.0).inset(0.0, 2.0);
                let ask = w.secure && !w.known;
                ui.spot(r, &w.ssid, 12.0, if w.connected { Act::Disconnect } else { Act::Connect(w.ssid.clone(), ask) }).role = Role::Radio(w.connected);
                let mut r = r.inset(12.0, 0.0);
                ui.p.icon(g::WIFI[(w.signal as usize / 25).clamp(1, 4)], r.cut_left(20.0), 16.0, if w.connected { c.accent } else { c.text });
                r.cut_left(12.0);
                if w.secure {
                    ui.p.icon(g::LOCK, r.cut_right(18.0), 11.0, c.faint);
                }
                if w.connected {
                    ui.text(&w.ssid, rect(r.x, r.y + 4.0, r.w, 20.0), 13.0, 600, c.text);
                    ui.text(tr("Connected"), rect(r.x, r.y + 22.0, r.w, 16.0), 11.5, 400, c.dim);
                } else if st.net.failed.as_deref() == Some(&w.ssid) {
                    ui.text(&w.ssid, rect(r.x, r.y + 4.0, r.w, 20.0), 13.0, 400, c.text);
                    ui.text(tr("Could not connect"), rect(r.x, r.y + 22.0, r.w, 16.0), 11.5, 400, c.warn);
                } else {
                    ui.text(&w.ssid, r, 13.0, 400, c.text);
                }
                if st.wifi_ask.as_deref() == Some(&w.ssid) {
                    let mut f = a.cut_top(46.0).inset(0.0, 4.0);
                    ui.button(f.cut_right(90.0), None, tr("Connect"), Kind::Primary, Act::Submit(Field::WifiPassword));
                    f.cut_right(8.0);
                    ui.field(f, Field::WifiPassword, tr("Password"), Some(g::KEY), 13.0);
                }
            }
        }
        Quick::Bluetooth => {
            for d in &st.net.devices {
                let mut r = a.cut_top(48.0).inset(12.0, 2.0);
                ui.p.icon(g::BLUETOOTH, r.cut_left(20.0), 15.0, if d.connected { c.accent } else { c.dim });
                r.cut_left(12.0);
                if let Some(b) = d.battery {
                    ui.right(&format!("{b}%"), r.cut_right(44.0), 12.5, 600, c.dim);
                }
                ui.text(&d.name, rect(r.x, r.y + 4.0, r.w, 20.0), 13.0, 600, c.text);
                ui.text(if d.connected { tr("Connected") } else { tr("Paired") }, rect(r.x, r.y + 22.0, r.w, 16.0), 11.5, 400, c.dim);
            }
        }
        Quick::Input => {
            let mic = &st.sound.input;
            let mut line = a.cut_top(40.0);
            let tip = mic_tip(st);
            ui.icon_button(line.cut_left(40.0), mic_icon(st), &tip, Act::MicMute).tip = Some(tip.clone());
            if !mic.id.is_empty() {
                ui.slider(line, mic.volume, None, tr("Microphone"), Slide::Mic);
            } else {
                ui.text(tr("Not available"), line, 13.0, 400, c.dim);
            }
            let level = a.cut_top(22.0).inset(5.0, 8.0);
            ui.p.fill(level, 3.0, c.track);
            ui.p.fill(rect(level.x, level.y, level.w * mic.peak.clamp(0.0, 1.0), level.h), 3.0, c.good);
            ui.text(tr("Input"), a.cut_top(32.0), 13.0, 600, c.dim);
            for d in &mic.devices {
                choice(ui, a.cut_top(44.0).inset(0.0, 2.0), &d.name, d.id == mic.id, Act::Output(d.id.clone()));
            }
            for m in &st.in_use.microphone {
                ui.text(&format!("{} {}", st.app_name(m), tr("is listening")), a.cut_top(26.0), 12.5, 400, c.warn);
            }
        }
        Quick::Sound => {
            ui.text(tr("Play through"), a.cut_top(28.0).inset(4.0, 0.0), 12.5, 600, c.dim);
            for d in &st.sound.devices {
                let r = a.cut_top(44.0).inset(0.0, 2.0);
                choice(ui, r, &d.name, d.id == st.sound.device, Act::Output(d.id.clone()));
            }
            a.cut_top(12.0);
            ui.text(tr("Apps"), a.cut_top(28.0).inset(4.0, 0.0), 12.5, 600, c.dim);
            a.cut_top(4.0);
            if st.sound.sessions.is_empty() {
                ui.text(tr("Nothing is playing"), a.cut_top(40.0).inset(4.0, 0.0), 13.0, 400, c.faint);
            }
            for s in &st.sound.sessions {
                let mut r = a.cut_top(56.0).inset(4.0, 2.0);
                let name = if s.exe.is_empty() { tr("System sounds").to_string() } else { st.app_name(&s.exe) };
                let i = r.cut_left(32.0).center(30.0, 30.0);
                if s.exe.is_empty() {
                    ui.p.icon(g::SPEAKER, i, 18.0, c.dim);
                } else {
                    ui.picture(&IconRef::App(s.exe.clone()), i);
                }
                ui.spot(i, &format!("{} {name}", if s.muted { tr("Unmute") } else { tr("Mute") }), 9.0, Act::MuteApp(s.exe.clone(), !s.muted)).role = Role::Toggle(s.muted);
                r.cut_left(12.0);
                let mut top = r.cut_top(24.0);
                if s.muted || st.cfg.general.slider_percent {
                    ui.right(&if s.muted { tr("Muted").to_string() } else { percent(s.volume) }, top.cut_right(64.0), 11.5, 400, c.dim);
                }
                ui.text(&name, top, 12.5, 600, c.text);
                let line = r.cut_top(18.0);
                let v = if s.muted { 0.0 } else { s.volume };
                let b = rect(line.x, line.cy() - 3.0, line.w, 6.0);
                ui.p.fill(b, 3.0, c.track);
                ui.p.fill(rect(b.x, b.y, (b.w * v).max(6.0), 6.0), 3.0, c.accent);
                ui.p.circle(b.x + 6.0 + (b.w - 12.0) * v, b.cy(), 7.0, c.accent.mix(c.text, 0.35));
                let s = ui.spot(line, &name, 0.0, Act::Slide(Slide::App(s.exe.clone())));
                s.role = Role::Slider;
                s.glow = None;
                s.value = v;
            }
        }
        _ => {}
    }
}
