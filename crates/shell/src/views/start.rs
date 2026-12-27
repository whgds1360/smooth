//! Start and search are one panel: typing turns the first into the second.
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::Shared;
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};

const PAD: f32 = 18.0;
const FOOT: f32 = 40.0;
const COLS: usize = 6;
const TILE: f32 = 92.0;
pub const ROWS: usize = 7;
const ROW: f32 = 50.0;
/// The card next to the results: its picture, names and button, and a line for everything else that can be done.
const CARD: f32 = 198.0;
const LINE: f32 = 34.0;

/// What is pinned in Start: the user's choice, or else the taskbar's pins.
pub fn pinned(st: &State) -> Vec<String> {
    match &st.cfg.bar.start_pins {
        Some(p) => p.clone(),
        None => st.pins().to_vec(),
    }
}
/// Preview and commit use the same insertion order, including across rows.
pub fn reorder(pins: &mut Vec<String>, source: &str, target: &str) -> bool {
    let index = |id: &str| pins.iter().position(|p| p == id);
    let (Some(from), Some(to)) = (index(source), index(target)) else { return false };
    smooth_core::layout::move_item(pins, from, to);
    from != to
}

/// The apps listed below the pins.
fn listed(st: &State) -> &[smooth_platform::apps::App] {
    if st.cfg.search.all_apps {
        &st.apps
    } else {
        &[]
    }
}
fn searching(st: &State) -> bool {
    !st.draft(Field::Search).trim().is_empty()
}

const CELL: f32 = 100.0;

fn columns(st: &State, w: f32) -> usize {
    let auto = ((w / CELL) as usize).clamp(3, COLS);
    st.cfg.bar.start_grid.fixed(st.cfg.bar.grid_columns).unwrap_or(auto).min(((w / 80.0) as usize).max(1))
}

fn recent_columns(w: f32) -> usize {
    if w >= 420.0 { 2 } else { 1 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_core::config::{Lang, StartGrid};

    #[test]
    fn moving_pins_preserves_other_apps() {
        let mut pins = ["a", "b", "c", "d", "e"].map(String::from).to_vec();
        assert!(reorder(&mut pins, "a", "d"));
        assert_eq!(pins, ["b", "c", "d", "a", "e"]);
        assert!(reorder(&mut pins, "a", "b"));
        assert!(!reorder(&mut pins, "b", "b"));
        assert!(!reorder(&mut pins, "b", "gone"));
        assert!(!reorder(&mut pins, "gone", "b"));
        assert_eq!(pins, ["a", "b", "c", "d", "e"]);
    }

    #[test]
    fn hiding_pins_preserves_order_and_search_expands_from_compact_mode() {
        let sh = smooth_compose::Gfx::fonts().unwrap();
        let ctx = Ctx { apps: 0, monitor: 0, w: 1366.0, h: 768.0 };
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: Lang::Ru };
        let mut st = State::new(Default::default(), look);
        st.cfg.bar.start_pins = Some(vec!["b".into(), "a".into()]);
        st.cfg.search.recent = false;
        st.cfg.search.all_apps = false;
        assert!(st.cfg.search.show_pinned);
        for grid in [StartGrid::Auto, StartGrid::Manual] {
            st.cfg.bar.start_grid = grid;
            st.cfg.search.show_pinned = false;
            assert_eq!(list_height(&st, 320.0), 0.0);
            let compact = fit(&st, &sh, ctx, 52.0);
            assert_eq!(compact.1, 2.0 * PAD + 48.0);
            st.drafts.insert(Field::Search, smooth_core::edit::TextBox::new("2+2"));
            assert_eq!(fit(&st, &sh, ctx, 52.0), compact);
            st.search_expanded = true;
            assert!(fit(&st, &sh, ctx, 52.0).1 > compact.1);
            st.search_expanded = false;
            st.drafts.remove(&Field::Search);
            st.cfg.search.show_pinned = true;
            assert_eq!(pinned(&st), ["b", "a"]);
            assert!(fit(&st, &sh, ctx, 52.0).1 > compact.1);
        }
    }

    #[test]
    fn search_size_is_independent_of_result_count() {
        let sh = smooth_compose::Gfx::fonts().unwrap();
        let ctx = Ctx { apps: 0, monitor: 0, w: 1366.0, h: 900.0 };
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: Lang::Ru };
        let mut st = State::new(Default::default(), look);
        for width in [52.0, 800.0] {
            for expanded in [false, true] {
                st.search_expanded = expanded;
                st.drafts.insert(Field::Search, smooth_core::edit::TextBox::new("abc"));
                st.results.clear();
                let empty = fit(&st, &sh, ctx, width);
                st.results = crate::search::results(&st, "abc").into_iter().cycle().take(ROWS).collect();
                assert_eq!(fit(&st, &sh, ctx, width), empty);
            }
        }
    }

    #[test]
    fn grid_fits_search_and_limits_visible_rows() {
        let sh = smooth_compose::Gfx::fonts().unwrap();
        let ctx = Ctx { apps: 0, monitor: 0, w: 1366.0, h: 768.0 };
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: Lang::Ru };
        let mut st = State::new(Default::default(), look);
        st.cfg.bar.start_pins = Some(vec!["app".into(); 25]);
        for &grid in StartGrid::ALL {
            st.cfg.bar.start_grid = grid;
            let (width, height) = fit(&st, &sh, ctx, 52.0);
            let w = width - 2.0 * PAD;
            assert!(w >= sh.measure(tr("Search apps, files and the web"), 15.0, 400, None).0 + 54.0);
            assert_eq!(columns(&st, w), grid.fixed(st.cfg.bar.grid_columns).unwrap_or(3));
            assert_eq!(height, 2.0 * PAD + 60.0 + 30.0 + TILE * 3.0 + 50.0);
            assert!(list_height(&st, w) > 30.0 + TILE * 3.0);
            if grid != StartGrid::Auto {
                assert_eq!(fit(&st, &sh, ctx, 850.0), (width, height));
            }
        }
        st.cfg.bar.start_grid = StartGrid::Manual;
        for n in 1..=9 {
            st.cfg.bar.grid_columns = n;
            st.cfg.bar.grid_rows = n;
            let (width, height) = fit(&st, &sh, ctx, 52.0);
            assert_eq!(columns(&st, width - 2.0 * PAD), n);
            assert_eq!(height, (176.0 + n as f32 * TILE).min(ctx.h - 90.0));
        }
    }
}

fn list_height(st: &State, w: f32) -> f32 {
    let rows = |n: usize| n.div_ceil(columns(st, w)) as f32 * TILE;
    let pins = if st.cfg.search.show_pinned { 30.0 + rows(pinned(st).len().max(1)) } else { 0.0 };
    let files = if recent(st) > 0 { 34.0 + recent(st).div_ceil(recent_columns(w)) as f32 * 48.0 } else { 0.0 };
    let apps = if listed(st).is_empty() { 0.0 } else { 34.0 + rows(listed(st).len()) };
    pins + files + apps
}

fn search_only(st: &State) -> bool {
    !st.search_expanded && !st.cfg.search.show_pinned && recent(st) == 0 && listed(st).is_empty()
}

fn result_height(st: &State, w: f32) -> f32 {
    let rows = st.results.len().min(ROWS) as f32 * ROW;
    let card = st.results.iter().take(ROWS).map(|h| CARD + h.more.len() as f32 * LINE).fold(CARD + 3.0 * LINE, f32::max);
    if w < 560.0 { rows + 12.0 + card } else { rows.max(card) }
}

pub fn fit(st: &State, sh: &Shared, ctx: Ctx, island: f32) -> (f32, f32) {
    // Field padding, magnifier, gap and a small allowance for text rounding.
    let prompt = sh.measure(tr("Search apps, files and the web"), 15.0, 400, None).0.ceil() + 28.0 + 18.0 + 8.0 + 6.0;
    let grid = st.cfg.bar.start_grid.fixed(st.cfg.bar.grid_columns);
    let preferred = grid.map_or_else(|| (island - 2.0 * PAD).min(COLS as f32 * CELL), |n| n as f32 * CELL);
    let width = (preferred.max(3.0 * CELL).max(prompt) + 2.0 * PAD).min(ctx.w - 24.0);
    let w = width - 2.0 * PAD;
    if search_only(st) { return (width, 2.0 * PAD + 48.0); }
    let initial = {
        let rows = if grid.is_some() { st.cfg.bar.grid_rows } else { 3 };
        let limit = 30.0 + rows as f32 * TILE;
        let visible = if grid.is_some() && st.cfg.search.show_pinned { limit } else { list_height(st, w).min(limit) };
        visible + 10.0 + 40.0
    };
    let content = if st.search_expanded && searching(st) {
        // Keep the viewport stable as matches arrive and never shrink a large grid.
        let full = if w < 560.0 { ROWS as f32 * ROW + 12.0 + CARD + 3.0 * LINE } else { ROWS as f32 * ROW + 32.0 };
        initial.max(full)
    } else {
        initial
    };
    (width, (2.0 * PAD + 60.0 + content).min(760.0).min(ctx.h - 90.0))
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let area = ui.p.area();
    let mut a = area.inset(PAD, PAD);
    let mut top = a.cut_top(48.0);
    if searching(st) {
        let button = top.cut_right(44.0);
        let (icon, label) = if st.search_expanded { (g::UP, tr("Collapse search results")) } else { (g::DOWN, tr("Expand search results")) };
        ui.icon_button(button.center(38.0, 38.0), icon, label, Act::ExpandSearch).tip = Some(label.into());
    }
    ui.field(top, Field::Search, tr("Search apps, files and the web"), Some(g::SEARCH), 15.0);
    if search_only(st) { return; }
    a.cut_top(12.0);
    if searching(st) {
        if !st.search_expanded {
            ui.out.body = Some((a, a.h));
            return;
        }
        if a.w >= 560.0 {
            let mut foot = a.cut_bottom(20.0);
            hints(ui, &mut foot);
            a.cut_bottom(12.0);
        }
        ui.out.body = Some((a, result_height(st, a.w)));
        return;
    }
    let mut foot = a.cut_bottom(FOOT);
    a.cut_bottom(10.0);
    ui.out.body = Some((a, list_height(st, a.w)));

    let me = foot.cut_left((foot.w - 120.0).min(260.0));
    let pic = rect(me.x, me.cy() - 15.0, 30.0, 30.0);
    ui.p.fill(pic, 15.0, c.accent);
    let name = if st.user.is_empty() { &st.cfg.general.name } else { &st.user };
    let initial: String = name.chars().next().unwrap_or('S').to_uppercase().collect();
    ui.center(&initial, pic, 13.5, 600, c.on_accent);
    if me.w > 60.0 {
        ui.text(name, rect(pic.right() + 10.0, me.y, me.w - 40.0, me.h), 13.0, 600, c.text);
    }
    ui.spot(me.inset(-4.0, 1.0), tr("Account settings"), 16.0, Act::Url("ms-settings:yourinfo".into()));
    for (gl, l, act) in [
        // Behind a menu, so that no single click turns the computer off.
        (g::POWER, tr("Power"), Act::Open(What::Menu(Menu::Power))),
        (g::LOCK, tr("Lock"), Act::Session(Session::Lock)),
        (g::SETTINGS, tr("Windows settings"), Act::Url("ms-settings:".into())),
    ] {
        let b = foot.cut_right(FOOT);
        ui.icon_button(b.center(36.0, 36.0), gl, l, act).tip = Some(l.into());
    }
}
fn recent(st: &State) -> usize {
    if st.cfg.search.recent {
        st.recent.len().min(6)
    } else {
        0
    }
}

fn tile(ui: &mut Ui, r: Rect, id: &str, original: Option<&str>) {
    let name = ui.st.app_name(id);
    let tiled = original.is_some() && ui.st.cfg.bar.pinned_tiles;
    let (q, radius) = if tiled {
        let q = r.inset(2.0, 2.0);
        let radius = if ui.st.cfg.bar.rounded_tiles { 12.0 } else { 0.0 };
        ui.p.fill(q, radius, ui.c.track);
        (q, radius)
    } else {
        (r.inset(4.0, 3.0), 16.0)
    };
    if original.is_some() && ui.st.moving_pin.as_ref().is_some_and(|(source, _)| source == id) {
        ui.p.stroke(q.inset(1.0, 1.0), radius, 2.0, ui.c.accent);
    }
    let spot = ui.spot(q, &name, radius, Act::Launch(id.into()));
    // Keep drop targets stable while the preview moves the icons.
    spot.drag = original.map(String::from);
    spot.alt = Act::Open(What::Menu(Menu::StartApp(id.into())));
    let key = ui.st.cfg.bar.icons.get(id).map_or(id, |s| s.as_str());
    ui.picture(&IconRef::App(key.into()), rect(q.cx() - 20.0, q.y + 12.0, 40.0, 40.0));
    if tiled {
        ui.text(&name, rect(q.x + 8.0, q.bottom() - 26.0, q.w - 16.0, 20.0), 12.0, 400, ui.c.text);
    } else {
        ui.center(&name, rect(q.x + 5.0, q.bottom() - 28.0, q.w - 10.0, 20.0), 12.0, 400, ui.c.text);
    }
}

pub fn body(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    if searching(st) {
        return results(ui, a);
    }
    let cols = columns(st, a.w);
    let files = recent_columns(a.w);
    if st.cfg.search.show_pinned {
        ui.text(tr("Pinned"), a.cut_top(30.0).inset(6.0, 0.0), 13.0, 600, c.dim);
        let mut pins = pinned(st);
        let mut original = pins.clone().into_iter();
        if let Some((source, Some(target))) = &st.moving_pin {
            reorder(&mut pins, source, target);
        }
        if pins.is_empty() {
            ui.text(tr("Right-click an app to pin it here"), a.cut_top(TILE).inset(6.0, 0.0), 13.0, 400, c.faint);
        }
        for row in pins.chunks(cols) {
            for (id, r) in row.iter().zip(a.cut_top(TILE).columns(cols, 0.0)) {
                tile(ui, r, id, original.next().as_deref());
            }
        }
    }
    if recent(st) > 0 {
        ui.text(tr("Recent"), a.cut_top(34.0).inset(6.0, 0.0), 13.0, 600, c.dim);
        for row in st.recent[..recent(st)].chunks(files) {
            for ((name, path), mut r) in row.iter().zip(a.cut_top(48.0).columns(files, 6.0)) {
                r = r.inset(2.0, 2.0);
                ui.spot(r, name, 12.0, Act::Url(path.clone())).alt = Act::Open(What::Menu(Menu::File(path.clone())));
                r.cut_left(8.0);
                ui.picture(&IconRef::File(path.clone()), r.cut_left(28.0).center(26.0, 26.0));
                r.cut_left(10.0);
                ui.text(name, r, 12.5, 400, c.text);
            }
        }
    }
    // The list takes a moment after the start.
    if !listed(st).is_empty() {
        ui.text(tr("All apps"), a.cut_top(34.0).inset(6.0, 0.0), 13.0, 600, c.dim);
    }
    for row in listed(st).chunks(cols) {
        for (app, r) in row.iter().zip(a.cut_top(TILE).columns(cols, 0.0)) {
            tile(ui, r, &app.id, None);
        }
    }
}

fn hints(ui: &mut Ui, foot: &mut Rect) {
    let c = ui.c;
    for (key, what) in [("Enter", tr("Open")), ("Ctrl + Enter", tr("As administrator")), ("↑ ↓", tr("Choose")), ("Esc", tr("Close"))] {
        let w = ui.p.measure(key, 11.0, 600) + 12.0;
        if foot.w < w + ui.p.measure(what, 11.5, 400) + 25.0 { break; }
        let k = foot.cut_left(w);
        ui.p.fill(k, 6.0, c.track);
        ui.center(key, k, 11.0, 600, c.dim);
        foot.cut_left(7.0);
        let w = ui.p.measure(what, 11.5, 400) + 18.0;
        ui.text(what, foot.cut_left(w), 11.5, 400, c.faint);
    }
}

fn results(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let mut side = if !st.search_expanded {
        rect(0.0, 0.0, 0.0, 0.0)
    } else if a.w < 560.0 {
        let mut rest = a;
        rest.cut_top(st.results.len().min(ROWS) as f32 * ROW + 12.0);
        rest
    } else {
        let side = a.cut_right(a.w * 0.4);
        a.cut_right(14.0);
        side
    };
    if st.results.is_empty() {
        ui.empty(a, g::SEARCH, tr("Nothing found"), st.draft(Field::Search));
        return;
    }
    let count = if st.search_expanded { ROWS } else { (a.h / ROW).floor() as usize };
    for (i, h) in st.results.iter().take(count.min(ROWS)).enumerate() {
        let r = a.cut_top(ROW);
        let q = r.inset(0.0, 1.5);
        if i == st.selected {
            ui.out.ring = Some((q, 13.0));
        }
        let s = ui.spot(q, &format!("{}. {}", h.title, h.kind), 13.0, Act::Result(i));
        s.role = Role::Radio(i == st.selected);
        s.alt = match (&h.act, &h.icon) {
            (Act::Launch(id), _) => Act::Open(What::Menu(Menu::StartApp(id.clone()))),
            (_, IconRef::File(p)) => Act::Open(What::Menu(Menu::File(p.clone()))),
            _ => Act::None,
        };
        let mut r = q.inset(10.0, 0.0);
        ui.picture(&h.icon, r.cut_left(30.0).center(28.0, 28.0));
        r.cut_left(12.0);
        if r.w > 210.0 {
            let w = ui.p.measure(h.kind, 11.5, 400) + 4.0;
            ui.right(h.kind, r.cut_right(w), 11.5, 400, c.faint);
            r.cut_right(8.0);
        }
        if h.sub.is_empty() {
            ui.text(&h.title, r, 13.5, 600, c.text);
        } else {
            ui.text(&h.title, rect(r.x, r.y + 5.0, r.w, 20.0), 13.5, 600, c.text);
            ui.text(&h.sub, rect(r.x, r.y + 24.0, r.w, 17.0), 11.5, 400, c.dim);
        }
    }
    let Some(h) = st.results.get(st.selected) else { return };
    if side.w < 100.0 { return; }
    ui.card(side);
    side = side.inset(14.0, 16.0);
    let file = matches!(h.icon, IconRef::File(_));
    let pic = side.cut_top(if file { 76.0 } else { 62.0 });
    match &h.icon {
        IconRef::File(p) => ui.picture(&IconRef::File(format!("preview:{p}")), pic.center(110.0, 72.0)),
        i => ui.picture(i, pic.center(58.0, 58.0)),
    }
    side.cut_top(10.0);
    ui.center(&h.title, side.cut_top(24.0), 16.0, 600, c.text);
    ui.center(if h.sub.is_empty() { h.kind } else { &h.sub }, side.cut_top(20.0), 12.0, 400, c.dim);
    side.cut_top(12.0);
    ui.button(side.cut_top(36.0), None, tr("Open"), Kind::Primary, Act::Result(st.selected));
    for (gl, l, act) in &h.more {
        if side.h < LINE {
            break;
        }
        side.cut_top(2.0);
        let mut r = side.cut_top(32.0);
        let bad = *gl == g::DELETE;
        ui.spot(r, l, 10.0, act.clone());
        r.cut_left(10.0);
        ui.p.icon(*gl, r.cut_left(18.0), 14.0, if bad { c.bad } else { c.dim });
        r.cut_left(10.0);
        ui.text(l, r, 13.0, 400, if bad { c.bad } else { c.text });
    }
}
