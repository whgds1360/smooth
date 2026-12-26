//! Where the islands of one screen go.
use crate::state::State;
use crate::ui::Ctx;
use crate::views::bar;
use smooth_compose::painter::Shared;
use smooth_core::config::{Bar, BarAlign, Edge, Island};
use smooth_core::layout::{fit_apps, grow, row, Item, Placed};
use smooth_core::{rect, Rect};
use std::cmp::Ordering;

pub const GAP: f32 = 8.0;
pub const MARGIN: f32 = 8.0;
/// The strip kept free for the bar.
pub const STRIP: f32 = bar::PILL_H + MARGIN * 2.0 - 4.0;

/// Pack each edge first. A centred group moves only when an edge would cover it.
fn arrange(items: &[Item<Island>], bar: &Bar, width: f32) -> Vec<Placed<Island>> {
    use BarAlign::*;
    let group = |a| items.iter().copied().filter(|i| bar.align(i.kind) == a).collect::<Vec<_>>();
    let (left, center, right, spread) = (group(Left), group(Center), group(Right), group(Spread));
    if center.len() == items.len() {
        return row(items, width, GAP);
    }
    let space = |v: &[Item<Island>]| v.iter().map(|i| i.w + GAP).sum::<f32>();
    let mut placed = Vec::new();
    let mut pack = |v: &[Item<Island>], mut x: f32, extra: f32| {
        for i in v {
            placed.push(Placed { kind: i.kind, x: x.round(), w: i.w });
            x += i.w + GAP + extra;
        }
    };
    let start = MARGIN + space(&left);
    let end = width - MARGIN + GAP - space(&right);
    pack(&left, MARGIN, 0.0);
    if center.is_empty() {
        let free = (end - start - space(&spread)).max(0.0);
        let x = if spread.len() == 1 { start + free / 2.0 } else { start };
        pack(&spread, x, free / spread.len().saturating_sub(1).max(1) as f32);
    } else {
        let (before, after) = spread.split_at(spread.len().div_ceil(2));
        let lo = start + space(before);
        let hi = end - space(after) - space(&center);
        let x = ((width + GAP - space(&center)) / 2.0).clamp(lo, hi.max(lo));
        pack(before, start, (x - lo) / before.len().max(1) as f32);
        pack(&center, x, 0.0);
        let gap = (hi - x).max(0.0) / after.len().max(1) as f32;
        pack(after, x + space(&center) + gap, gap);
    }
    pack(&right, end, 0.0);
    placed
}

/// Places in units of the interface, on a screen of `w`×`h` such units. Fills in `ctx.apps`.
/// `grown`: an island that has turned into a panel of that size; the others make room for it.
pub fn islands(st: &State, sh: &Shared, ctx: &mut Ctx, grown: Option<(Island, (f32, f32))>) -> Vec<(Island, Rect)> {
    split(st, sh, ctx, grown, false)
}

pub fn split(st: &State, sh: &Shared, ctx: &mut Ctx, grown: Option<(Island, (f32, f32))>, preview: bool) -> Vec<(Island, Rect)> {
    let mut result = Vec::new();
    for edge in Edge::ALL.iter().copied() {
        let order: Vec<_> = st.cfg.bar.order.iter().copied().filter(|&i| st.cfg.bar.edge_of(i) == edge).collect();
        if order.is_empty() { continue; }
        let mut local = *ctx;
        result.extend(edge_row(st, sh, &mut local, grown.filter(|(i, _)| order.contains(i)), &order, edge, preview));
        if order.contains(&Island::Apps) { ctx.apps = local.apps; }
    }
    result
}

fn edge_row(st: &State, sh: &Shared, ctx: &mut Ctx, grown: Option<(Island, (f32, f32))>, order: &[Island], edge: Edge, preview: bool) -> Vec<(Island, Rect)> {
    let mid = order.iter().position(|i| *i == Island::Pill).unwrap_or(0);
    let mut items: Vec<_> = order.iter().map(|i| Item { kind: *i, w: if *i == Island::Apps { 0.0 } else { bar::size(st, sh, *ctx, *i).0 } }).collect();
    // A hidden pill still anchors Start and the other panels opened by a key.
    if !preview && st.cfg.bar.hide_pill && !matches!(grown, Some((Island::Pill, _))) {
        items.retain(|i| i.kind != Island::Pill);
    }
    // The apps take what the others leave.
    let n = st.tasks.len();
    while order.contains(&Island::Apps) {
        let others: f32 = items.iter().filter(|i| i.kind != Island::Apps).map(|i| i.w + GAP).sum();
        let (least, room) = (10.0 + bar::SLOT, ctx.w - MARGIN * 2.0 - others);
        // Centered Start needs an equal number of slots on both sides, including More.
        let available = if st.cfg.bar.start_align == smooth_core::config::StartAlign::Center {
            let pairs = ((room - least) / (2.0 * bar::SLOT)).floor().max(0.0);
            least + pairs * 2.0 * bar::SLOT
        } else {
            room
        };
        ctx.apps = fit_apps(n, bar::SLOT, least, available);
        if ctx.apps >= n.min(4) && room >= least {
            break;
        }
        // Too tight: apps matter more than the widgets, and those furthest from the pill go first.
        let far = |i: &Item<Island>| order.iter().position(|o| *o == i.kind).unwrap_or(mid).abs_diff(mid);
        let Some(out) = items.iter().filter(|i| !i.kind.fixed() && i.kind != Island::Tray).max_by_key(|i| far(i)).map(|i| i.kind) else { break };
        items.retain(|i| i.kind != out);
    }
    for i in items.iter_mut().filter(|i| i.kind == Island::Apps) {
        i.w = bar::size(st, sh, *ctx, Island::Apps).0;
    }
    let mut placed = arrange(&items, &st.cfg.bar, ctx.w);
    if let Some((i, s)) = grown {
        // A panel stays over its island, and one from the side opens away from the pill.
        let mid = placed.iter().position(|p| p.kind == Island::Pill).unwrap_or(0);
        let at = placed.iter().position(|p| p.kind == i).unwrap_or(mid);
        let hold = match at.cmp(&mid) {
            Ordering::Less => 1.0,
            Ordering::Equal => 0.5,
            Ordering::Greater => 0.0,
        };
        placed = grow(&placed, i, s.0, hold, ctx.w, GAP, MARGIN);
    }
    let bottom = edge == Edge::Bottom;
    let line = if bottom { ctx.h - MARGIN - bar::PILL_H / 2.0 } else { MARGIN + bar::PILL_H / 2.0 };
    let place = |p: Placed<Island>| {
        let rest = if p.kind == Island::Pill { bar::PILL_H } else { bar::H };
        let h = match grown {
            Some((i, s)) if i == p.kind => s.1,
            _ if p.kind == Island::Pill => bar::size(st, sh, *ctx, Island::Pill).1,
            _ => bar::H,
        };
        // Panels grow away from the edge.
        (p.kind, rect(p.x, if bottom { line + rest / 2.0 - h } else { line - rest / 2.0 }, p.w, h))
    };
    placed.into_iter().map(place).collect()
}

/// A panel of size `s` that floats next to `from`, away from the edge.
pub fn above(_st: &State, ctx: Ctx, from: Rect, s: (f32, f32), gap: f32) -> Rect {
    let x = (from.cx() - s.0 / 2.0).clamp(MARGIN, (ctx.w - s.0 - MARGIN).max(MARGIN));
    let bottom = ctx.h - MARGIN - bar::PILL_H;
    let y = if from.cy() >= ctx.h / 2.0 { from.y.min(bottom + 3.0) - gap - s.1 } else { from.bottom().max(MARGIN + bar::PILL_H - 3.0) + gap };
    rect(x, y.clamp(MARGIN, (ctx.h - s.1 - MARGIN).max(MARGIN)), s.0, s.1)
}
/// A menu at a point: beside the pointer, or next to the bar, never off the screen.
pub fn at(st: &State, ctx: Ctx, x: f32, y: f32, s: (f32, f32)) -> Rect {
    let bottom = y >= ctx.h / 2.0;
    if if bottom { y > ctx.h - STRIP } else { y < STRIP } {
        return above(st, ctx, rect(x, if bottom { ctx.h - STRIP } else { STRIP }, 0.0, 0.0), s, 4.0);
    }
    let top = if y + s.1 > ctx.h - MARGIN { y - s.1 } else { y };
    rect(x.clamp(MARGIN, (ctx.w - s.0 - MARGIN).max(MARGIN)), top.clamp(MARGIN, (ctx.h - s.1 - MARGIN).max(MARGIN)), s.0, s.1)
}
pub fn middle(ctx: Ctx, s: (f32, f32)) -> Rect {
    rect(((ctx.w - s.0) / 2.0).round(), ((ctx.h - s.1) / 2.0 - 12.0).max(MARGIN).round(), s.0, s.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_compose::Gfx;
    fn screen(w: f32, h: f32) -> (Ctx, State) {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: smooth_core::config::Lang::En };
        (Ctx { apps: 0, monitor: 0, w, h }, State::new(Default::default(), look))
    }
    fn shared() -> Shared {
        Gfx::fonts().unwrap()
    }
    #[test]
    fn start_wraps_and_stays_clear_of_both_edges() {
        let (ctx, mut st) = screen(1366.0, 768.0);
        st.cfg.bar.start_pins = Some(vec!["app".into(); 6]);
        let sh = shared();
        let fit = |w| crate::views::start::fit(&st, &sh, ctx, w);
        assert_eq!(fit(52.0), fit(94.0));
        assert!(fit(52.0).0 >= 336.0);
        assert!(fit(304.0).1 > fit(640.0).1);
        for w in [52.0, 94.0, 136.0, 304.0, 640.0, 850.0] {
            let size = fit(w);
            assert!(size.0 <= w.max(fit(52.0).0) && size.1 <= ctx.h - 90.0);
            for y in [MARGIN, ctx.h - MARGIN - bar::H] {
                let island = rect(0.0, y, w, bar::H);
                let menu = above(&st, ctx, island, size, 10.0);
                assert!(menu.bottom() <= island.y || menu.y >= island.bottom());
            }
        }
    }

    #[test]
    fn neighbours_make_room_for_an_open_panel() {
        let sh = shared();
        for (w, h) in [(1920.0, 1080.0), (2560.0, 1440.0), (1366.0, 768.0), (1080.0, 1920.0)] {
            for grown in [None, Some((Island::Pill, (456.0, 700.0))), Some((Island::Status, (384.0, 500.0)))] {
                let (mut ctx, st) = screen(w, h);
                let v = islands(&st, &sh, &mut ctx, grown);
                assert!(v.iter().any(|i| i.0 == Island::Pill));
                if let Some((i, s)) = grown {
                    let r = v.iter().find(|x| x.0 == i).unwrap().1;
                    assert_eq!((r.w, r.h), s);
                }
                for (i, r) in &v {
                    assert!(r.x >= 0.0 && r.right() <= w && r.y >= 0.0 && r.bottom() <= h, "{i:?} {r:?} on {w}x{h}");
                }
            }
        }
    }
    #[test]
    fn split_edges_preview_and_restore_hidden_pill() {
        let (mut ctx, mut st) = screen(1280.0, 720.0);
        let sh = shared();
        st.cfg.bar.hide_pill = true;
        st.cfg.bar.edges.insert(Island::Pill, Edge::Top);
        assert!(!st.cfg.bar.occupied(Edge::Top));
        let preview = split(&st, &sh, &mut ctx, None, true);
        assert!(preview.iter().any(|(i, r)| *i == Island::Pill && r.y < STRIP));
        assert!(preview.iter().any(|(i, r)| *i == Island::Apps && r.y > 600.0));
        assert!(!split(&st, &sh, &mut ctx, None, false).iter().any(|p| p.0 == Island::Pill));
        st.cfg.bar.edges.insert(Island::Apps, Edge::Top);
        assert!(Edge::ALL.iter().all(|&e| st.cfg.bar.occupied(e)));
        let row = islands(&st, &sh, &mut ctx, None);
        let apps = row.iter().find(|p| p.0 == Island::Apps).unwrap().1;
        assert!(above(&st, ctx, apps, (400.0, 350.0), 10.0).y >= apps.bottom());
    }

    #[test]
    fn a_hidden_pill_can_still_open_start() {
        let sh = shared();
        let (mut ctx, mut st) = screen(1366.0, 768.0);
        st.cfg.bar.hide_pill = true;
        assert!(!islands(&st, &sh, &mut ctx, None).iter().any(|p| p.0 == Island::Pill));
        assert!(islands(&st, &sh, &mut ctx, Some((Island::Pill, (456.0, 500.0)))).iter().any(|p| p.0 == Island::Pill));
    }
    #[test]
    fn alignment_keeps_the_clock_at_the_edge() {
        use Island::*;
        let mut bar = Bar::default();
        let items = [Status, Apps, Tray, Pill].map(|kind| Item { kind, w: 40.0 });
        bar.alignment.insert(Status, BarAlign::Right);
        bar.alignment.insert(Tray, BarAlign::Left);
        let v = arrange(&items, &bar, 800.0);
        assert_eq!((v[0].kind, v[0].x, v[3].kind, v[3].x), (Tray, 8.0, Status, 752.0));
        assert_eq!(v[1].x, 356.0);
        for i in items { bar.alignment.insert(i.kind, BarAlign::Spread); }
        let v = arrange(&items, &bar, 800.0);
        assert_eq!(v.iter().map(|p| p.x).collect::<Vec<_>>(), [8.0, 256.0, 504.0, 752.0]);
    }

    #[test]
    fn a_full_bar_gives_up_widgets_before_apps() {
        let sh = shared();
        let mut st = screen(0.0, 0.0).1;
        st.cfg.bar.order = Island::ALL.to_vec();
        for w in [1920.0, 1366.0, 1080.0, 800.0] {
            let mut ctx = screen(w, 900.0).0;
            let v = islands(&st, &sh, &mut ctx, None);
            for must in [Island::Pill, Island::Status, Island::Apps] {
                assert!(v.iter().any(|i| i.0 == must), "{must:?} on {w}");
            }
            let (first, last) = (v[0].1, v[v.len() - 1].1);
            assert!(first.x >= MARGIN && (first.x - (w - last.right())).abs() <= 1.0, "{first:?} {last:?} on {w}");
        }
    }
    #[test]
    fn panels_and_menus_stay_on_the_screen() {
        let (ctx, st) = screen(1366.0, 768.0);
        for x in [0.0, 700.0, 1366.0] {
            let r = above(&st, ctx, rect(x, 720.0, 40.0, 40.0), (400.0, 600.0), 10.0);
            assert!(r.x >= MARGIN && r.right() <= ctx.w - MARGIN && r.y >= MARGIN && r.bottom() < 720.0);
            let r = at(&st, ctx, x, 767.0, (200.0, 300.0));
            assert!(r.x >= MARGIN && r.right() <= ctx.w - MARGIN && r.bottom() <= ctx.h);
        }
    }
}
