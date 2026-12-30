//! One screen: its two windows, the islands and whatever is open above them.
use crate::clips::Flight;
use crate::layout;
use crate::state::*;
use crate::surface::{px, Cx, Place, Surface};
use crate::ui::{Ctx, Spot};
use crate::views;
use crate::win;
use smooth_compose::parts::{Frame, Lens};
use smooth_compose::play::{Away, Carrier, Held, Touch};
use smooth_compose::{Backdrop, Bitmap, Gfx, GlassStyle, Layer, Thumbs};
use smooth_core::config::{BarAlign, Edge, Island};
use smooth_core::{rect, Rect};
use smooth_motion::Motion;
use smooth_platform::taskbar::Strip;
use smooth_platform::util::Monitor;
use smooth_platform::wins::Landing;
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;

fn dragged_left(slot: Rect, x: f32, screen_width: f32) -> f32 {
    // The slot may jump at each swap. Snap to it only after release.
    (x - slot.w * 0.5).clamp(0.0, (screen_width - slot.w).max(0.0))
}

#[test]
fn wide_island_tracks_pointer_across_neighbour_swaps() {
    for left in [200.0, 254.0, 308.0, 254.0, 200.0] {
        let slot = rect(left, 8.0, 600.0, 46.0);
        assert_eq!(dragged_left(slot, 529.0, 1920.0), 229.0);
        assert_eq!(dragged_left(slot, 530.0, 1920.0), 230.0);
        assert_eq!(dragged_left(slot, 0.0, 1920.0), 0.0);
        assert_eq!(dragged_left(slot, 1920.0, 1920.0), 1320.0);
    }
}

#[test]
fn small_island_tracks_pointer_across_neighbour_swaps() {
    for width in [46.0, 60.0, 84.0] {
        for left in [200.0, 254.0, 308.0, 254.0, 200.0] {
            let slot = rect(left, 8.0, width, 46.0);
            for x in [230.0, 244.0, 245.0, 245.5, 245.0, 244.0] {
                assert_eq!(dragged_left(slot, x, 1920.0), x - width * 0.5);
            }
            assert_eq!(dragged_left(slot, 0.0, 1920.0), 0.0);
            assert_eq!(dragged_left(slot, 1920.0, 1920.0), 1920.0 - width);
        }
    }
}

/// Limit the spring analytically for both edges. Coordinates are physical pixels.
fn vertical_spring(motion: Motion, from: Rect, to: Rect, top: f32, bottom: f32, width: f32) -> Option<smooth_motion::Spring> {
    let base = motion.morph(true)?;
    if motion.style == smooth_motion::Style::Calm { return Some(base); }
    let mut ratio = 0.045_f32;
    for (travel, gap) in [(from.y - to.y, to.y - top), (to.bottom() - from.bottom(), bottom - to.bottom()),
        (from.x - to.x, to.x), (to.right() - from.right(), width - to.right())] {
        if travel > 0.0 {
            ratio = ratio.min((gap - 3.0).clamp(0.0, 8.0) / travel);
        }
    }
    if ratio < 0.0001 { return Some(base); }
    let log = -ratio.ln();
    Some(smooth_motion::Spring::new(base.omega * 1.3, log / log.hypot(std::f32::consts::PI)))
}

#[test]
fn vertical_rebound_clears_both_rows() {
    for speed in [smooth_motion::Speed::Relaxed, smooth_motion::Speed::Normal, smooth_motion::Speed::Snappy] {
        let motion = Motion { speed, ..Default::default() };
        let a = rect(250.0, 60.0, 400.0, 430.0);
        let b = rect(500.0, 750.0, 200.0, 180.0);
        for (from, to) in [(a,b), (b,a)] {
            let spring = vertical_spring(motion, from, to, 50.0, 940.0, 1920.0).unwrap();
            let mut peak = 0.0_f32;
            for step in 0..1000 {
                let t = step as f32 / 1000.0;
                let y = spring.sample(from.y, 0.0, to.y, t).0;
                let h = spring.sample(from.h, 0.0, to.h, t).0;
                let x = spring.sample(from.cx(), 0.0, to.cx(), t).0;
                let progress = (x - from.cx()) / (to.cx() - from.cx());
                let expected = from.cy() + progress * (to.cy() - from.cy());
                assert!((y + h * 0.5 - expected).abs() < 0.01);
                assert!(y >= 52.99 && y + h <= 937.01);
                peak = peak.max((to.y - y).max(y + h - to.bottom()));
            }
            assert!(peak > 5.0);
        }
        assert_eq!(vertical_spring(motion, a, b, 50.0, 932.0, 1920.0).unwrap().overshoot(), 0.0);
    }
}

// Match Glass::pin: the page keeps its final dimensions while the glass morphs.
// DWM is outside the glass clip, so wait until the entire slot is inside it.
fn pinned_preview(live: Rect, target: Rect, anchor: (f32, f32), slot: Rect) -> Option<Rect> {
    let x = live.x + (live.w - target.w) * anchor.0;
    let y = live.y + (live.h - target.h) * anchor.1;
    let r = slot.offset(x.round(), y.round());
    (r.x >= live.x && r.y >= live.y && r.right() <= live.right() && r.bottom() <= live.bottom()).then_some(r)
}

#[test]
fn preview_tracks_current_anchor_and_never_escapes() {
    let target = rect(900.0, 400.0, 300.0, 200.0);
    let slot = rect(12.0, 40.0, 276.0, 148.0);
    for x in [20.0, 370.0, 120.0, 900.0] {
        let live = rect(x, 400.0, 300.0, 200.0);
        assert_eq!(pinned_preview(live, target, (0.5, 1.0), slot), Some(slot.offset(x, 400.0)));
    }
    let small = rect(100.0, 400.0, 160.0, 200.0);
    assert!(pinned_preview(small, target, (0.5, 1.0), slot).is_none());
    let tall = rect(100.0, 300.0, 300.0, 300.0);
    assert_eq!(pinned_preview(tall, target, (0.5, 1.0), slot).unwrap().y, 440.0);
    assert_eq!(pinned_preview(tall, target, (0.5, 0.0), slot).unwrap().y, 340.0);
}

/// Something open on a screen.
#[derive(Clone, Debug, PartialEq)]
pub struct Panel {
    pub what: What,
    pub monitor: isize,
    /// What it belongs to: an island, a button, the point of a click.
    pub from: Rect,
}

/// A window taken from the bar by its picture, on its way to another place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cargo {
    pub win: isize,
    /// The pointer, on the desktop, and where on the picture it holds it, in units of the interface.
    pub at: (i32, i32),
    pub grip: (f32, f32),
    /// The part of the desktop where letting go puts it back.
    pub home: Rect,
    /// Where it goes when it is let go now, if anywhere.
    pub to: Option<Landing>,
}

/// Resolve the live island even when a subpage was opened from another popup.
pub fn anchor_island(w: &What) -> Option<Island> {
    match w {
        What::Settings(_) => Some(Island::Settings),
        What::Quick(Quick::Tray) => Some(Island::Tray),
        What::Home | What::Languages | What::Weather | What::Quick(_) | What::Code | What::Clips | What::Shot | What::Update => Some(Island::Status),
        What::Start | What::Windows(_) => Some(Island::Apps),
        What::Widget(i) => Some(*i),
        _ => None,
    }
}
pub fn in_the_middle(w: &What) -> bool {
    matches!(w, What::Welcome(_) | What::Switcher)
}

/// How much of the bar a screen shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Here,
    /// One edge is obstructed. Keep the previous membership for exit animations.
    Partial { edge: Edge, hidden: u32 },
    /// Only the pill, because it has something to say.
    Pill,
    /// Nothing of it, but there is a panel in the middle of the screen.
    Panel,
    /// Nothing at all, and the window is gone too.
    Gone,
}

/// What decides about that.
#[derive(Clone, Copy, Debug, Default)]
pub struct Scene {
    /// The bar is not wanted right now.
    pub away: bool,
    /// The pointer called it back.
    pub revealed: bool,
    /// Something belonging to the bar is open.
    pub used: bool,
    pub middle: bool,
    pub news: bool,
}
impl Side {
    pub fn covered_rows(bar: &smooth_core::config::Bar, scene: Scene, active: Option<Edge>, languages: bool, blocked: impl Fn(Edge) -> bool) -> Self {
        Self::covered(bar, scene, |e| {
            active != Some(e) && !(languages && bar.edge_of(Island::Status) == e) && blocked(e)
        })
    }

    pub fn covered(bar: &smooth_core::config::Bar, scene: Scene, blocked: impl Fn(Edge) -> bool) -> Self {
        let hidden = |e| bar.occupied(e) && blocked(e);
        let edge = match (hidden(Edge::Top), hidden(Edge::Bottom)) {
            (false, false) => return Side::Here,
            (true, false) if bar.occupied(Edge::Bottom) => Edge::Top,
            (false, true) if bar.occupied(Edge::Top) => Edge::Bottom,
            _ => return Side::of(Scene { away: true, ..scene }),
        };
        if scene.used { return Side::Here; }
        let hidden = Island::ALL.iter().copied()
            .filter(|&i| bar.edge_of(i) == edge && !(scene.news && i == Island::Status))
            .fold(0u32, |bits, i| bits | (1 << i as u32));
        Side::Partial { edge, hidden }
    }

    pub fn hidden_at(self, edge: Edge) -> bool {
        match self {
            Side::Here => false,
            Side::Partial { edge: blocked, .. } => edge == blocked,
            _ => true,
        }
    }

    pub fn of(s: Scene) -> Side {
        match s {
            _ if !s.away || s.revealed || s.used => Side::Here,
            _ if s.news => Side::Pill,
            _ if s.middle => Side::Panel,
            _ => Side::Gone,
        }
    }
    pub fn shows(self, i: Island) -> bool {
        match self {
            Side::Here => true,
            Side::Partial { hidden, .. } => hidden & (1 << i as u32) == 0,
            Side::Pill => i == Island::Status,
            Side::Panel | Side::Gone => false,
        }
    }
}

#[derive(Default, Clone)]
pub struct Shown {
    pub panel_click: Option<(f32, f32)>,
    pub settings_pos: Option<(f32, f32)>,
    pub panel: Option<Panel>,
    pub menu: Option<Panel>,
    pub tip: Option<Panel>,
    pub languages: Option<Panel>,
    /// The colour preview outlives hover and the bar itself.
    pub picker: Option<Panel>,
    /// An island under the pointer while it is being dragged, and the pointer's place.
    pub held: Option<(Island, f32, f32, isize)>,
    pub magnet: Option<(Edge, BarAlign)>,
    pub cargo: Option<Cargo>,
}

/// The layers of a screen, from the top.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Menu,
    Sheet,
    Pop,
    Bar(Island),
}

pub struct Overlay {
    pub m: Monitor,
    pub scale: f32,
    pub ctx: Ctx,
    pub show: isize,
    pub input: isize,
    gfx: Rc<Gfx>,
    _target: DesktopWindowTarget,
    /// The islands, and what opens above them.
    bars: ContainerVisual,
    guides: ContainerVisual,
    outlines: Vec<Frame>,
    raised_island: Option<Island>,
    panels: ContainerVisual,
    touch: Touch,
    style: GlassStyle,
    wall: Option<Layer>,
    lens: Lens,
    thumbs: Thumbs,
    thumbs_at: Option<Instant>,
    preview_ready: Instant,
    preview_fade: Duration,
    dimmed: Vec<Island>,
    strip: Option<Strip>,
    top_strip: Option<Strip>,
    replacing_taskbar: bool,
    pub bar: Vec<(Island, Surface)>,
    /// What takes each of them over the edge and back.
    carriers: Vec<(Island, Carrier)>,
    pop: Option<Surface>,
    sheet: Option<Surface>,
    menu: Option<Surface>,
    tip: Option<Surface>,
    languages: Option<Surface>,
    /// The picture under the pointer, and the outline and the shade of the place the window goes to.
    cargo: Option<Surface>,
    target: Option<[Frame; 2]>,
    leaving: Vec<(Surface, Option<Carrier>)>,
    /// Drag previews fading out after a drop, and when to remove them.
    fading_drags: Vec<(ContainerVisual, Instant)>,
    /// Only one screenshot can own the pill. Fading clipboard drags are independent.
    shot_flight: Option<ContainerVisual>,
    /// What is being dragged out of the stash.
    held: Option<Held>,
    region: Vec<(i32, i32, i32, i32, i32)>,
    pub side: Side,
    /// The pill is out without the others, so it takes the middle of the screen.
    alone: bool,
    /// What was out of sight goes to its new place unseen.
    unseen: bool,
    /// Something is full screen here, and the edge belongs to it.
    kept_off: bool,
    hide_at: Option<Instant>,
}

impl Overlay {
    pub fn new(gfx: &Rc<Gfx>, st: &State, m: &Monitor) -> Result<Overlay> {
        let (show, input) = win::pair(m.x, m.y, m.w, m.h)?;
        Self::inside(gfx, st, m, show, input).inspect_err(|_| {
            win::destroy(input);
            win::destroy(show);
        })
    }
    fn inside(gfx: &Rc<Gfx>, st: &State, m: &Monitor, show: isize, input: isize) -> Result<Overlay> {
        let scale = m.scale * st.cfg.general.size.factor();
        let c = &gfx.compositor;
        // Not the topmost layer: live pictures of windows go above it.
        let target = unsafe { c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(smooth_platform::util::hwnd(show), false)? };
        let root = c.CreateContainerVisual()?;
        target.SetRoot(&root)?;
        let (bars, panels) = (c.CreateContainerVisual()?, c.CreateContainerVisual()?);
        let glow = st.pal.accent;
        let touch = Touch::new(gfx, (620.0 * scale, 150.0 * scale), glow.alpha(0.55))?;
        root.Children()?.InsertAtTop(&touch.visual)?;
        root.Children()?.InsertAtTop(&bars)?;
        let guides = c.CreateContainerVisual()?;
        root.Children()?.InsertAtTop(&guides)?;
        root.Children()?.InsertAtTop(&panels)?;
        let o = Overlay {
            ctx: Ctx { apps: 0, monitor: m.id, w: m.w as f32 / scale, h: m.h as f32 / scale },
            m: m.clone(),
            scale,
            show,
            input,
            gfx: gfx.clone(),
            _target: target,
            bars,
            guides,
            outlines: Vec::new(),
            raised_island: None,
            panels,
            touch,
            style: GlassStyle::new(gfx, Backdrop::Solid, scale, Self::shadow(st))?,
            wall: None,
            lens: Lens::new(gfx)?,
            thumbs: Thumbs::new(show),
            thumbs_at: None,
            preview_ready: Instant::now(),
            preview_fade: Duration::ZERO,
            dimmed: vec![],
            strip: None,
            top_strip: None,
            replacing_taskbar: false,
            bar: vec![],
            carriers: vec![],
            pop: None,
            sheet: None,
            menu: None,
            tip: None,
            languages: None,
            cargo: None,
            target: None,
            leaving: vec![],
            fading_drags: vec![],
            shot_flight: None,
            held: None,
            region: vec![],
            side: Side::Here,
            alone: false,
            unseen: false,
            kept_off: false,
            hide_at: None,
        };
        win::visible(show, true);
        win::visible(input, true);
        Ok(o)
    }
    fn shadow(st: &State) -> f32 {
        if st.pal.dark {
            1.0
        } else {
            0.55
        }
    }
    /// Pixels of the window as units of the interface.
    pub fn point(&self, x: i32, y: i32) -> (f32, f32) {
        (x as f32 / self.scale, y as f32 / self.scale)
    }

    /// Glass made of a blurred picture of the wallpaper; `None` for live blur or a plain colour.
    pub fn restyle(&mut self, st: &State, motion: Motion, solid: bool, wall: Option<&Rc<Bitmap>>) -> Result<()> {
        let backdrop = match wall {
            _ if solid => Backdrop::Solid,
            Some(b) => {
                let l = self.gfx.layer()?;
                l.paint(b.w as f32, b.h as f32, 1.0, |p| p.image(b, p.area(), 0.0, 1.0))?;
                l.stretch()?;
                let brush = l.brush().cast()?;
                self.wall = Some(l);
                Backdrop::Wallpaper(brush)
            }
            None => Backdrop::Live,
        };
        self.style = GlassStyle::new(&self.gfx, backdrop, self.scale, Self::shadow(st))?;
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        for s in self.bar.iter_mut().map(|b| &mut b.1).chain([&mut self.pop, &mut self.sheet, &mut self.menu, &mut self.tip, &mut self.languages, &mut self.cargo].into_iter().flatten()) {
            s.redo(&cx, &self.style)?;
        }
        self.target = None;
        Ok(())
    }

    /// Keep maximised windows off the bar.
    pub fn reserve(&mut self, st: &State, on: bool, replacing: bool) {
        if self.replacing_taskbar != replacing {
            self.replacing_taskbar = replacing;
            self.mask(st);
        }
        let height = (layout::STRIP * self.scale).round() as i32;
        for (edge, slot, window) in [(Edge::Bottom, &mut self.strip, self.show), (Edge::Top, &mut self.top_strip, self.input)] {
            if on && st.cfg.bar.occupied(edge) {
                slot.get_or_insert_with(|| Strip::new(window, win::STRIP)).set(&self.m, edge == Edge::Top, height);
            } else {
                *slot = None;
            }
        }
    }
    /// The part of the monitor the bar needs, down to the edge: `left, top, right, bottom`.
    pub fn area(&self, edge: Edge) -> (i32, i32, i32, i32) {
        // Include contact at the inner boundary of the strip, even at fractional DPI.
        let (m, h) = (&self.m, ((layout::STRIP + 4.0 - layout::MARGIN) * self.scale).ceil() as i32 + 1);
        match edge {
            Edge::Bottom => (m.x, m.y + m.h - h, m.x + m.w, m.y + m.h),
            Edge::Top => (m.x, m.y, m.x + m.w, m.y + h),
        }
    }
    pub fn forget_strip(&mut self) {
        self.strip = None;
        self.top_strip = None;
    }

    /// Bring everything on this screen in line with the state.
    fn snap_guides(&mut self, st: &State, motion: Motion, target: Option<(Edge, BarAlign, f32)>) -> Result<()> {
        let time = motion.content_in();
        let Some((edge, active, width)) = target else {
            for frame in &self.outlines { frame.hide(time)?; }
            return Ok(());
        };
        let k = self.scale;
        let area = (self.m.w as f32, self.m.h as f32);
        let margin = layout::MARGIN;
        let w = width.max(76.0).min((self.ctx.w - 4.0 * margin) / 3.0);
        let h = views::bar::PILL_H;
        let y = if edge == Edge::Top { margin } else { self.ctx.h - margin - h };
        // Three quiet outlines and a stronger outline for the actual drop group.
        for (index, group) in [BarAlign::Left, BarAlign::Center, BarAlign::Right, active].into_iter().enumerate() {
            let selected = index == 3;
            let x = match group {
                BarAlign::Left => margin,
                BarAlign::Right => self.ctx.w - margin - w,
                _ => (self.ctx.w - w) * 0.5,
            };
            if self.outlines.len() == index {
                let col = st.pal.accent.alpha(if selected { 0.95 } else { 0.45 });
                let frame = Frame::new(&self.gfx, area, if selected { 2.5 * k } else { 1.5 * k }, col)?;
                self.guides.Children()?.InsertAtTop(&frame.visual)?;
                self.outlines.push(frame);
            }
            let frame = &self.outlines[index];
            if frame.at().is_none() {
                frame.color(&self.gfx, st.pal.accent.alpha(if selected { 0.95 } else { 0.45 }))?;
            }
            frame.go(px(rect(x, y, w, h), k), h * k * 0.5, None, time)?;
        }
        Ok(())
    }

    pub fn refresh(&mut self, st: &State, motion: Motion, shown: &Shown, dirty: u32) -> Result<()> {
        let sh = self.gfx.shared.clone();
        let monitor = self.m.id;
        let mine = |p: &Option<Panel>| p.clone().filter(|p| p.monitor == monitor);
        let (panel, menu, tip) = (mine(&shown.panel), mine(&shown.menu), mine(&shown.picker).or_else(|| mine(&shown.tip)));
        let mut places = layout::islands(st, &sh, &mut self.ctx, None);
        if self.alone {
            if let Some(p) = places.iter_mut().find(|p| p.0 == Island::Status) {
                p.1.x = ((self.ctx.w - p.1.w) / 2.0).round();
            }
        }
        let dragging = shown.held.filter(|h| h.3 == self.m.id);
        let target = dragging.and_then(|(i, ..)| {
            let (edge, active) = shown.magnet?;
            let width = places.iter().find(|p| p.0 == i)?.1.w;
            Some((edge, active, width))
        });
        self.snap_guides(st, motion, target)?;
        if let Some((i, x, dy, _)) = dragging {
            if let Some(p) = places.iter_mut().find(|p| p.0 == i) {
                p.1.y = (p.1.y + dy).clamp(0.0, (self.ctx.h - p.1.h).max(0.0));
                p.1.x = dragged_left(p.1, x, self.ctx.w);
            }
        }
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        let size = (self.m.w as f32, self.m.h as f32);
        let first = self.bar.is_empty();
        let unseen = std::mem::take(&mut self.unseen);

        let mut old = std::mem::take(&mut self.bar);
        for (i, r) in &places {
            let edge = if st.cfg.bar.edge_of(*i) == Edge::Bottom { (0.5, 1.0) } else { (0.5, 0.0) };
            let what = What::Island(*i);
            match old.iter().position(|b| b.0 == *i) {
                Some(k) => {
                    let (_, mut s) = old.remove(k);
                    if s.glass.anchor() != edge {
                        s.glass.set_anchor(edge.0, edge.1)?;
                    }
                    let held = dragging.is_some_and(|h| h.0 == *i);
                    // Growing swings a little, going back does not.
                    let spring = match panel {
                        _ if held || unseen => None,
                        None if r.w <= s.rect.w && r.h <= s.rect.h => motion.retreat(),
                        _ => motion.panel(),
                    };
                    s.update(&cx, &what, *r, dirty, spring, None)?;
                    if held && self.raised_island != Some(*i) {
                        s.glass.lift(0.0, motion.feedback())?;
                        // Panels lie above the other islands.
                        if let Some((_, c)) = self.carriers.iter().find(|c| c.0 == *i) {
                            self.bars.Children()?.Remove(&c.visual)?;
                            self.bars.Children()?.InsertAtTop(&c.visual)?;
                        }
                    }
                    if *i == Island::Apps {
                        s.page.turn(&cx, panel.as_ref().is_some_and(|p| p.what == What::Start))?;
                    }
                    self.bar.push((*i, s));
                }
                None => {
                    let s = Surface::new(&cx, &self.style, size, &what, *r, edge)?;
                    let c = Carrier::new(&self.gfx, &s.glass)?;
                    self.bars.Children()?.InsertAtTop(&c.visual)?;
                    if first || !self.side.shows(*i) {
                        c.stow()?;
                        s.glass.show()?;
                    } else {
                        s.glass.pop_in(px(*r, self.scale).center_point(), motion.popover())?;
                    }
                    self.carriers.push((*i, c));
                    self.bar.push((*i, s));
                }
            }
        }
        self.raised_island = dragging.map(|h| h.0);
        for (i, s) in old {
            s.glass.pop_out(motion.popover())?;
            let c = self.carriers.iter().position(|c| c.0 == i).map(|k| self.carriers.remove(k).1);
            self.leaving.push((s, c));
        }

        if first {
            self.carry(st, motion, None, |i| self.side.shows(i).then_some(true));
        }
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };

        // What floats: at most one popover, one sheet, one menu, one tooltip.
        let floating = |p: &Option<Panel>, sheet: bool| p.clone().filter(|p| in_the_middle(&p.what) == sheet);
        let apps = places.iter().find(|i| i.0 == Island::Apps && st.cfg.bar.magnify).map(|i| i.1);
        let source = |p: &Panel| {
            let Some(i) = anchor_island(&p.what) else { return p.from };
            let find = |id| places.iter().find(|(k, _)| *k == id).map(|(_, r)| *r);
            let mut r = find(i).or_else(|| find(Island::Status)).unwrap_or(p.from);
            if matches!(p.what, What::Windows(_)) && p.from.w > 0.0 {
                r.x = p.from.x;
                r.w = p.from.w;
            }
            r
        };
        let power = menu.as_ref().filter(|m| matches!(m.what, What::Menu(Menu::Power)))
            .map(|m| views::size(st, &sh, cx.ctx, &m.what));
        let start_rect = |p: &Panel| {
            let mut anchor = source(p);
            let mut s = views::start::fit(st, &sh, cx.ctx, anchor.w);
            if let Some((w, h)) = power {
                s.0 = s.0.max(w + 24.0);
                s.1 = s.1.max(h + 24.0);
            }
            let bar = &st.cfg.bar;
            anchor.x = if bar.center_start {
                let inset = 5.0 + views::bar::SLOT / 2.0;
                let center = match bar.start_align {
                    smooth_core::config::StartAlign::Left => anchor.x + inset,
                    smooth_core::config::StartAlign::Center => anchor.cx(),
                    smooth_core::config::StartAlign::Right => anchor.right() - inset,
                };
                center - s.0 / 2.0
            } else {
                bar.start_align.menu_x(anchor.x, anchor.w, s.0)
            };
            anchor.w = s.0;
            layout::popover(st, cx.ctx, anchor, s)
        };
        let rect_of = |p: &Panel| {
            let s = views::size(st, &sh, cx.ctx, &p.what);
            match &p.what {
                What::Settings(_) => {
                    let (x, y) = shown.settings_pos.unwrap_or(((cx.ctx.w - s.0) / 2.0, (cx.ctx.h - s.1) / 2.0));
                    rect(x.clamp(8.0, (cx.ctx.w - s.0 - 8.0).max(8.0)), y.clamp(8.0, (cx.ctx.h - s.1 - 8.0).max(8.0)), s.0, s.1)
                }
                w if in_the_middle(w) => layout::middle(cx.ctx, s),
                What::Start => {
                    start_rect(p)
                }
                What::Menu(Menu::Power) if panel.as_ref().is_some_and(|p| p.what == What::Start) => {
                    let parent = start_rect(panel.as_ref().unwrap());
                    rect(parent.right() - s.0 - 12.0, parent.bottom() - s.1 - 12.0, s.0, s.1)
                }
                What::Menu(_) => layout::at(st, cx.ctx, p.from.x, p.from.y, s),
                // Magnified apps reach above the bar.
                What::Tip(_) => layout::above(st, cx.ctx, p.from, s, if apps.is_some_and(|a| a.contains(p.from.cx(), p.from.cy())) { 19.0 } else { 9.0 }),
                _ => layout::popover(st, cx.ctx, source(p), s),
            }
        };
        let edge_anchor = |p: &Option<Panel>| {
            if p.as_ref().is_some_and(|p| matches!(p.what, What::Settings(_))) { return (0.5, 0.5); }
            if p.as_ref().is_some_and(|p| source(p).cy() >= cx.ctx.h / 2.0) { (0.5, 1.0) } else { (0.5, 0.0) }
        };
        let menu_origin = menu.as_ref().map(|p| &p.what).or_else(|| self.menu.as_ref().map(|s| &s.what)).and_then(|what| {
            let find = |s: &Surface| s.page.order().into_iter().find_map(|place| {
                let spot = s.page.spot(place)?;
                let opens = |act: &Act| matches!(act, Act::Open(w) if w == what);
                if !opens(&spot.act) && !opens(&spot.alt) { return None; }
                let r = s.page.place(place)?;
                if matches!(place, Place::Body(_)) && !s.page.in_view(r) { return None; }
                Some((s.rect.x + r.cx(), s.rect.y + r.cy()))
            });
            if let Some(parent) = self.pop.as_ref().filter(|s| panel.as_ref().is_some_and(|p| p.what == s.what)) {
                if let Some(at) = find(parent) { return Some(at); }
            }
            if matches!(what, What::Menu(Menu::App(_) | Menu::Power)) && self.pop.is_none() {
                return self.bar.iter().filter(|(i, _)| *i == Island::Apps && self.side.shows(*i)).find_map(|(_, s)| find(s));
            }
            None
        });
        // Resolve the current target again on close: an island can move or disappear.
        let origin = |what: &What| -> Option<(f32, f32)> {
            if matches!(what, What::Menu(_)) {
                return menu_origin;
            }
            let id = anchor_island(what)?;
            let (_, bar) = self.bar.iter().find(|(i, _)| *i == id && self.side.shows(*i))?;
            let spot = bar.page.out.spots.iter().find(|spot| match (&spot.act, what) {
                (Act::App(a), What::Windows(b)) => a == b,
                (Act::Toggle(What::Settings(_)), What::Settings(_)) => true,
                (Act::Toggle(What::Quick(Quick::Main)), What::Quick(_)) => true,
                (Act::Toggle(target) | Act::Open(target), _) => target == what,
                _ => false,
            })?;
            Some((bar.rect.x + spot.r.cx(), bar.rect.y + spot.r.cy()))
        };
        use smooth_core::config::PopupMotion as P;
        let springy = motion.style == smooth_motion::Style::Springy && !motion.reduced;
        let mode = |what: &What| if *what == What::Languages {
            // Keep the near edge fixed instead of sliding through the status row.
            match st.cfg.look.popup_motion { P::Slide => P::Fade, P::Click => P::Center, mode => mode }
        } else if anchor_island(what).is_some() || matches!(what, What::Menu(_)) {
            st.cfg.look.popup_motion
        } else { P::Click };
        let slide = |r: Rect| if r.cy() < cx.ctx.h / 2.0 { -22.0 * self.scale } else { 22.0 * self.scale };
        let pivot = |what: &What, r: Rect| {
            let point = origin(what);
            match mode(what) {
                P::Center => Some((r.cx(), if r.cy() < cx.ctx.h / 2.0 { r.y } else { r.bottom() })),
                P::Click if !matches!(what, What::Menu(_)) => point.and_then(|p| shown.panel_click.or(Some(p))),
                _ => point,
            }
        };
        let languages = mine(&shown.languages);
        let slots = [(&mut self.pop, floating(&panel, false), edge_anchor(&panel)), (&mut self.sheet, floating(&panel, true), (0.5, 0.5)), (&mut self.menu, menu, (0.0, 0.0)), (&mut self.tip, tip.clone(), edge_anchor(&tip)), (&mut self.languages, languages.clone(), edge_anchor(&languages))];
        for (slot, want, anchor) in slots {
            match (slot.as_mut(), want) {
                (Some(s), Some(p)) => {
                    let r = rect_of(&p);
                    if s.what != p.what && matches!(p.what, What::Windows(_)) {
                        self.thumbs.clear();
                        self.thumbs_at = None;
                        self.preview_ready = self.preview_ready.max(Instant::now() + motion.content_out());
                        self.preview_fade = motion.content_in().mul_f32(0.65);
                    }
                    let changed_edge = s.glass.anchor() != anchor;
                    if changed_edge { s.glass.set_anchor(anchor.0, anchor.1)?; }
                    let spring = if anchor_island(&p.what).is_some() && (changed_edge || s.what != p.what) {
                        motion.morph(changed_edge)
                    } else if changed_edge || matches!(p.what, What::Menu(_)) && s.what != p.what {
                        None
                    } else if s.what == p.what {
                        motion.follow()
                    } else {
                        motion.panel()
                    };
                    let vertical = if changed_edge && anchor_island(&p.what).is_some() && anchor_island(&s.what).is_some() {
                        let mut top = 0.0_f32;
                        let mut bottom = cx.ctx.h * self.scale;
                        for (island, bounds) in &places {
                            let row = px(*bounds, self.scale);
                            if st.cfg.bar.edge_of(*island) == Edge::Top { top = top.max(row.bottom()); }
                            else { bottom = bottom.min(row.y); }
                        }
                        vertical_spring(motion, s.glass.shape(Instant::now()).rect, px(r, self.scale), top, bottom, cx.ctx.w * self.scale)
                    } else { None };
                    s.update(&cx, &p.what, r, dirty, spring, vertical)?;
                }
                (None, Some(p)) => {
                    let r = rect_of(&p);
                    let s = Surface::new(&cx, &self.style, size, &p.what, r, anchor)?;
                    self.panels.Children()?.InsertAtTop(&s.glass.root)?;
                    let at = match &p.what {
                        What::Menu(_) => (p.from.x, p.from.y),
                        _ if anchor == (0.5, 0.5) => (r.cx(), r.cy()),
                        _ => (source(&p).cx(), if anchor.1 == 1.0 { r.bottom() } else { r.y }),
                    };
                    let time = if p.what == What::Switcher { motion.popover().mul_f32(0.6) } else { motion.popover() };
                    let time = if mode(&p.what) == P::Instant { Duration::ZERO } else { time };
                    if matches!(p.what, What::Windows(_)) {
                        let grow = matches!(mode(&p.what), P::Center | P::Click) && pivot(&p.what, r).is_some();
                        self.preview_ready = Instant::now() + time.mul_f32(if grow { 1.6 } else { 1.0 });
                        self.preview_fade = motion.content_in().mul_f32(0.5);
                    }
                    if matches!(mode(&p.what), P::Slide | P::Fade | P::Instant) {
                        s.glass.panel_fade(true, if mode(&p.what) == P::Slide { slide(r) } else { 0.0 }, time, springy)?;
                    } else if let Some((x, y)) = pivot(&p.what, r) {
                        s.glass.expand_from((x * self.scale, y * self.scale), time.mul_f32(1.6), 0.04, springy)?;
                    } else {
                        s.glass.expand_from((at.0 * self.scale, at.1 * self.scale), time, 0.93, springy && anchor_island(&p.what).is_some())?;
                    }
                    *slot = Some(s);
                }
                (Some(_), None) => {
                    let s = slot.take().unwrap();
                    if matches!(s.what, What::Windows(_)) {
                        self.thumbs.clear();
                        self.thumbs_at = None;
                    }
                    if matches!(mode(&s.what), P::Slide | P::Fade | P::Instant) {
                        let time = if mode(&s.what) == P::Instant { Duration::ZERO } else { motion.popover() };
                        s.glass.panel_fade(false, if mode(&s.what) == P::Slide { slide(s.rect) } else { 0.0 }, time, springy)?;
                    } else if let Some((x, y)) = pivot(&s.what, s.rect) {
                        s.glass.shrink(Some((x * self.scale, y * self.scale)), motion.popover().mul_f32(1.3), springy)?;
                    } else if matches!(s.what, What::Windows(_)) {
                        s.glass.fade_in_place(motion.popover())?;
                    } else {
                        s.glass.pop_out(motion.popover().mul_f32(0.8))?;
                    }
                    self.leaving.push((s, None));
                }
                (None, None) => {}
            }
        }
        self.haul(st, motion, shown.cargo.as_ref(), dirty)?;
        if self.cargo.is_none() {
            self.pictures(motion);
        }
        self.mask(st);
        Ok(())
    }

    /// The picture of a carried window, if any of it is on this screen.
    fn card(&self, c: &Cargo) -> Option<Rect> {
        let (x, y) = self.point(c.at.0 - self.m.x, c.at.1 - self.m.y);
        let (w, h) = views::widgets::PREVIEW;
        let r = rect(x - c.grip.0, y - c.grip.1, w, h);
        (r.right() > 0.0 && r.x < self.ctx.w && r.bottom() > 0.0 && r.y < self.ctx.h).then_some(r)
    }
    pub fn concerns(&self, c: &Cargo) -> bool {
        c.to.is_some_and(|l| l.monitor == self.m.id) || self.card(c).is_some()
    }
    /// The pointer moves with a window, or without one again. Screens next to each other each show
    /// their part of the picture.
    pub fn haul(&mut self, st: &State, motion: Motion, cargo: Option<&Cargo>, dirty: u32) -> Result<()> {
        if cargo.is_none() && self.cargo.is_none() && self.target.is_none() {
            return Ok(());
        }
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        let size = (self.m.w as f32, self.m.h as f32);
        let card = cargo.and_then(|c| Some((What::Carried(c.win), self.card(c)?)));
        match (self.cargo.as_mut(), &card) {
            (Some(s), Some((what, r))) => s.update(&cx, what, *r, dirty, None, None)?,
            (None, Some((what, r))) => {
                // At once: it takes the place of what the pointer was on.
                let s = Surface::new(&cx, &self.style, size, what, *r, (0.0, 0.0))?;
                self.panels.Children()?.InsertAtTop(&s.glass.root)?;
                s.glass.show()?;
                self.cargo = Some(s);
            }
            (Some(_), None) => {
                let s = self.cargo.take().unwrap();
                s.glass.pop_out(motion.popover())?;
                self.leaving.push((s, None));
                self.thumbs.clear();
            }
            (None, None) => {}
        }
        if self.cargo.is_some() {
            self.thumbs_at = None;
            let list = self.wanted_pictures();
            self.thumbs.show(&list, 9.0 * self.scale);
        }

        let k = self.scale;
        let to = cargo.and_then(|c| c.to).filter(|l| l.monitor == self.m.id).map(|l| l.seen.offset(-self.m.x as f32, -self.m.y as f32).inset(3.0 * k, 3.0 * k));
        match (to, &self.target) {
            (Some(to), t) => {
                if t.is_none() {
                    let accent = st.pal.accent;
                    let f = [Frame::new(&self.gfx, size, (2.0 * k).round(), accent)?, Frame::new(&self.gfx, size, 0.0, accent.alpha(0.12))?];
                    for f in &f {
                        self.panels.Children()?.InsertAtBottom(&f.visual)?;
                    }
                    self.target = Some(f);
                }
                for f in self.target.iter().flatten() {
                    // It opens out of the picture.
                    if let (None, Some((_, r))) = (f.at(), &card) {
                        f.go(px(*r, k), 15.0 * k, None, motion.popover())?;
                    }
                    f.go(to, 11.0 * k, motion.follow(), motion.popover())?;
                }
            }
            (None, Some(t)) => {
                for f in t {
                    f.hide(motion.popover())?;
                }
            }
            (None, None) => {}
        }
        Ok(())
    }
    /// The open popover and what is between it and the edge, on the desktop.
    pub fn nest(&self, _st: &State) -> Option<Rect> {
        let r = self.pop.as_ref()?.rect;
        let r = if r.cy() >= self.ctx.h / 2.0 { rect(r.x, r.y, r.w, self.ctx.h - r.y) } else { rect(r.x, 0.0, r.w, r.bottom()) };
        Some(px(r, self.scale).offset(self.m.x as f32, self.m.y as f32))
    }
    /// Live pictures of windows belong to the compositor, not to our glass, so they are placed by hand.
    fn pictures(&mut self, motion: Motion) {
        if self.pop.as_ref().is_some_and(|s| matches!(s.what, What::Windows(_))) {
            self.thumbs_at = Some(self.preview_ready.max(Instant::now()));
            return;
        }
        let list = self.wanted_pictures();
        if list.is_empty() {
            self.thumbs.clear();
            self.thumbs_at = None;
        } else {
            self.thumbs_at.get_or_insert_with(|| Instant::now() + if self.sheet.is_some() { motion.content_out() / 2 } else { motion.popover() });
        }
    }
    fn wanted_pictures(&self) -> Vec<(isize, Rect)> {
        let k = self.scale;
        [&self.sheet, &self.pop, &self.cargo].into_iter().flatten().flat_map(|s| s.page.out.thumbs.iter().map(move |(h, r)| (*h, px(r.offset(s.rect.x, s.rect.y), k)))).collect()
    }

    pub fn dim_selected(&mut self, st: &State, icons: &[[i32;4]]) {
        let mut next = Vec::new();
        for (i,s) in &self.bar {
            let r = px(s.rect,self.scale);
            let area = (self.m.x+r.x.floor() as i32,self.m.y+r.y.floor() as i32,
                self.m.x+r.right().ceil() as i32,self.m.y+r.bottom().ceil() as i32);
            let dim = self.side.shows(*i) && icons.iter().any(|&[l,t,x,y]| intersects_drag((l,t),(x-1,y-1),area));
            if dim { next.push(*i); }
            if dim != self.dimmed.contains(i) { let _ = s.glass.root.SetOpacity(if dim {0.25} else {1.0}); }
        }
        if next != self.dimmed { self.dimmed = next; self.mask(st); }
    }
    /// Take clicks exactly where there is glass.
    fn mask(&mut self, st: &State) {
        let k = self.scale;
        let mut v: Vec<_> = vec![];
        for &edge in Edge::ALL {
            if st.cfg.bar.occupied(edge) {
                let side = if self.side.hidden_at(edge) { Side::Gone } else { Side::Here };
                if let Some(strip) = edge_strip(side, self.kept_off, self.replacing_taskbar, edge, k, self.m.w, self.m.h) {
                    v.push(strip);
                }
            }
        }
        let resting: Vec<Rect> = self.bar.iter().filter(|b| !self.dimmed.contains(&b.0) && self.side.shows(b.0) && matches!(b.1.what, What::Island(_))).map(|b| b.1.rect).collect();
        for r in resting {
            let r = px(self.to_the_edge(st, r), k);
            v.push((r.x as i32, r.y as i32, r.right() as i32, r.bottom() as i32, 0));
        }
        for s in self.bar.iter().filter(|b| !self.dimmed.contains(&b.0) && self.side.shows(b.0)).map(|b| &b.1).chain([&self.pop, &self.sheet, &self.menu].into_iter().flatten()) {
            let r = px(s.rect, k);
            v.push((r.x as i32, r.y as i32, r.right() as i32, r.bottom() as i32, (views::radius(&s.what, s.rect.h) * k) as i32));
        }
        if v != self.region {
            win::region(self.input, &v);
            self.region = v;
        }
    }

    /// The part between the middle of an island and the edge of the screen. It belongs to the island
    /// too: the edge is easy to hit, and the pointer is there when it has called the bar.
    fn to_the_edge(&self, _st: &State, r: Rect) -> Rect {
        match if r.cy() >= self.ctx.h / 2.0 { Edge::Bottom } else { Edge::Top } {
            Edge::Bottom => rect(r.x, r.cy(), r.w, self.ctx.h - r.cy()),
            Edge::Top => rect(r.x, 0.0, r.w, r.cy()),
        }
    }

    /// The places whose list changed under its chrome since anyone asked.
    pub fn swapped(&mut self) -> Vec<Slot> {
        let mut out = vec![];
        for (i, s) in &mut self.bar {
            if std::mem::take(&mut s.swapped) {
                out.push(Slot::Bar(*i));
            }
        }
        for (slot, s) in [(Slot::Pop, &mut self.pop), (Slot::Sheet, &mut self.sheet), (Slot::Menu, &mut self.menu)] {
            if let Some(s) = s {
                if std::mem::take(&mut s.swapped) {
                    out.push(slot);
                }
            }
        }
        for s in [&mut self.tip, &mut self.languages, &mut self.cargo].into_iter().flatten() {
            s.swapped = false;
        }
        out
    }
    pub fn surface(&self, s: Slot) -> Option<&Surface> {
        match s {
            Slot::Menu => self.menu.as_ref(),
            Slot::Sheet => self.sheet.as_ref(),
            Slot::Pop => self.pop.as_ref(),
            Slot::Bar(i) => self.bar.iter().find(|b| b.0 == i).map(|b| &b.1),
        }
    }
    /// Do something to a surface that may paint.
    pub fn with<R>(&mut self, st: &State, motion: Motion, s: Slot, f: impl FnOnce(&Cx, &mut Surface) -> R) -> Option<R> {
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        let surface = match s {
            Slot::Menu => self.menu.as_mut(),
            Slot::Sheet => self.sheet.as_mut(),
            Slot::Pop => self.pop.as_mut(),
            Slot::Bar(i) => self.bar.iter_mut().find(|b| b.0 == i).map(|b| &mut b.1),
        }?;
        Some(f(&cx, surface))
    }
    /// What is at a point, from the top layer down.
    pub fn hit(&self, st: &State, x: f32, y: f32) -> Option<(Slot, Option<Place>)> {
        let mut slots = vec![Slot::Menu, Slot::Sheet, Slot::Pop];
        // An open panel covers its neighbours.
        let (open, rest): (Vec<_>, Vec<_>) = self.bar.iter().filter(|b| !self.dimmed.contains(&b.0) && self.side.shows(b.0)).partition(|b| !matches!(b.1.what, What::Island(_)));
        slots.extend(open.into_iter().chain(rest).map(|b| Slot::Bar(b.0)));
        slots.into_iter().find_map(|s| {
            let f = self.surface(s)?;
            let below = || matches!(f.what, What::Island(_)).then(|| self.to_the_edge(st, f.rect)).filter(|e| e.contains(x, y)).map(|_| (x - f.rect.x, f.rect.h / 2.0));
            let (lx, ly) = f.local(x, y).or_else(below)?;
            Some((s, f.page.hit(lx, ly)))
        })
    }
    pub fn spot(&self, s: Slot, p: Place) -> Option<(&Spot, Rect)> {
        let f = self.surface(s)?;
        Some((f.page.spot(p)?, f.page.place(p)?.offset(f.rect.x, f.rect.y)))
    }
    pub fn island(&self, i: Island) -> Option<Rect> {
        self.bar.iter().find(|b| b.0 == i).map(|b| b.1.rect)
    }

    /// The pointer is over the apps, at `x` in units of the interface, or no longer there.
    pub fn magnify(&self, x: Option<f32>, motion: Motion) {
        let _ = match x {
            Some(x) => {
                let left = self.island(Island::Apps).map_or(0.0, |r| r.x);
                self.lens.follow((x - left) * self.scale)
            }
            None => Ok(()),
        }
        .and_then(|_| self.lens.strength(x.is_some() as u8 as f32, motion.popover()));
    }
    pub fn lens_to(&self, x: f32) {
        let left = self.island(Island::Apps).map_or(0.0, |r| r.x);
        let _ = self.lens.follow((x - left) * self.scale);
    }

    pub fn levels(&self, v: &[f32; 5], time: Duration) {
        for (_, s) in &self.bar {
            s.page.levels(v, time);
        }
    }
    pub fn has_wave(&self) -> bool {
        self.bar.iter().any(|b| self.side.shows(b.0) && b.1.page.has_wave())
    }

    /// Send islands over the edge (`false`) or bring them back (`true`), in a wave that starts at
    /// `from`, a place along the bar, or ends there. Returns how long the last one is on its way.
    fn carry(&self, st: &State, motion: Motion, from: Option<f32>, which: impl Fn(Island) -> Option<bool>) -> Duration {
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        use smooth_core::config::IslandMotion as I;
        let mode = st.cfg.look.island_motion;
        let motion = Motion { reduced: motion.reduced || mode == I::Instant, ..motion };
        let together = matches!(mode, I::Together | I::Instant);
        let x = if mode == I::Cursor { from } else { None }.unwrap_or(self.ctx.w / 2.0);
        // The pill alone comes out from below itself.
        let far = |r: Rect| if self.alone || together { 0.0 } else { (r.x - x).max(x - r.right()).max(0.0) };
        let list: Vec<_> = self.bar.iter().filter_map(|(i, s)| Some((*i, s, &self.carriers.iter().find(|c| c.0 == *i)?.1, which(*i)?))).collect();
        let (first, last) = list.iter().map(|l| far(l.1.rect)).fold((f32::MAX, 0.0f32), |a, f| (a.0.min(f), a.1.max(f)));
        let mut longest = Duration::ZERO;
        for (i, s, c, on) in list {
            let dy = if st.cfg.bar.edge_of(i) == Edge::Bottom { 76.0 } else { -76.0 } * self.scale;
            let f = far(s.rect);
            // Gathered under the pointer, from where they spread out.
            let pull = if self.alone || mode != I::Cursor { 0.0 } else { ((x - s.rect.cx()) * 0.24).clamp(-150.0, 150.0) * self.scale };
            let _ = if on {
                let after = motion.wave(f - first);
                if i == Island::Apps && !together {
                    let _ = s.page.emerge(&cx, x - s.rect.x, after);
                }
                // What grows from less swings further, so the place of the pointer stands out.
                let near = (1.0 - f / 600.0).max(0.0);
                c.enter(Away { x: pull, y: dy, scale: if together { 1.0 } else { 0.66 - 0.36 * near } }, motion.emerge(near), after, motion.content_out())
            } else {
                // The furthest go first, the last one is where the pointer was.
                let after = motion.wave((last - f) * 0.4);
                longest = longest.max(after);
                c.leave(Away { x: pull * 0.6, y: dy, scale: if together { 1.0 } else { 0.72 } }, motion.sink(), after, motion.popover())
            };
        }
        longest + motion.popover()
    }

    /// Step aside, or come back. `from`: where along the bar the pointer is, if it is on this screen.
    pub fn step_aside(&mut self, st: &State, motion: Motion, side: Side, from: Option<f32>) {
        let was = std::mem::replace(&mut self.side, side);
        if was == side {
            return;
        }
        if side.shows(Island::Status) {
            let alone = side == Side::Pill;
            self.unseen |= !was.shows(Island::Status) && self.alone != alone;
            self.alone = alone;
        }
        let time = self.carry(st, motion, from, |i| Some(side.shows(i)).filter(|on| *on != was.shows(i)));
        if side == Side::Gone {
            // Gone from the screen altogether, so the system can hand it to the video or the game.
            self.hide_at = Some(Instant::now() + time + Duration::from_millis(60));
            if !self.kept_off {
                win::raise(self.input);
            }
        } else if was == Side::Gone {
            self.wake();
        }
        self.mask(st);
    }
    fn wake(&mut self) {
        self.hide_at = None;
        win::visible(self.show, true);
        win::raise(self.show);
        win::raise(self.input);
    }
    /// Leave the edge to what is full screen: neither the pointer nor clicks end up with us there.
    pub fn keep_off(&mut self, st: &State, on: bool) {
        if std::mem::replace(&mut self.kept_off, on) != on {
            self.mask(st);
        }
    }
    pub fn on_edge_strip(&self, edge: Edge, (x, y): (i32, i32)) -> bool {
        let strip = edge_strip(self.side, self.kept_off, self.replacing_taskbar, edge, self.scale, self.m.w, self.m.h);
        inside_strip(strip, x - self.m.x, y - self.m.y)
    }
    /// The pointer touches the edge where the bar is hidden: answer at once.
    pub fn touched(&mut self, edge: Edge, motion: Motion, x: f32) {
        let time = motion.bloom();
        if time.is_zero() || self.side == Side::Here {
            return;
        }
        if self.side == Side::Gone {
            self.wake();
            self.hide_at = Some(Instant::now() + time);
        }
        let _ = self.touch.at(x * self.scale, if edge == Edge::Bottom { self.m.h as f32 } else { 0.0 }, time);
    }
    /// An island rises to meet the pointer.
    pub fn lift(&self, st: &State, i: Island, up: bool, motion: Motion) {
        let Some(s) = self.surface(Slot::Bar(i)).filter(|s| i != Island::Apps && (!up || matches!(s.what, What::Island(_)))) else { return };
        let dy = if st.cfg.bar.edge_of(i) == Edge::Bottom { -3.0 } else { 3.0 } * self.scale;
        let _ = s.glass.lift(if up && !motion.reduced { dy.round() } else { 0.0 }, motion.follow());
    }
    /// Would something of this size show here, with the pointer there on the desktop?
    pub fn touches(&self, (w, h): (f32, f32), at: (i32, i32)) -> bool {
        // As it leans, it takes a little more.
        let (x, y, r) = (at.0 - self.m.x, at.1 - self.m.y, (w.max(h) * self.scale) as i32 + 40);
        x > -r && x < self.m.w + r && y > -r && y < self.m.h + r
    }
    /// Something of the stash hangs on the pointer. Screens next to each other show their part of it.
    pub fn hold(&mut self, motion: Motion, b: &Bitmap, size: (f32, f32), at: (i32, i32), lean: f32) -> Result<()> {
        let k = self.scale;
        if self.held.is_none() {
            if !self.touches(size, at) {
                return Ok(());
            }
            let (w, h) = ((size.0 * k).round(), (size.1 * k).round());
            // By its lower part, so that the place it goes to can be seen.
            let v = Held::new(&self.gfx, b, (w, h), (w / 2.0, h * 0.86), k, motion.follow())?;
            self.panels.Children()?.InsertAtTop(&v.root)?;
            self.held = Some(v);
            // Over windows that stay on top as well.
            self.raise();
        }
        let v = self.held.as_ref().unwrap();
        v.at((at.0 - self.m.x) as f32, (at.1 - self.m.y) as f32)?;
        v.lean(lean, motion.swing())
    }
    /// The button is up. What was held goes into the program below, or is gone at once.
    pub fn let_go(&mut self, motion: Motion, gently: bool) {
        let Some(v) = self.held.take() else { return };
        let time = if gently { motion.popover() } else { Duration::ZERO };
        if !time.is_zero() {
            let _ = v.leave(motion.retreat(), time);
        }
        self.fading_drags.push((v.root, Instant::now() + time));
    }
    pub fn end_flight(&mut self) -> bool {
        let Some(v) = self.shot_flight.take() else { return false };
        let _ = self.panels.Children().and_then(|c| c.Remove(&v));
        true
    }
    /// The picture of a screenshot flies from the pointer into the pill. Says when it is there; `None`
    /// if it cannot go.
    pub fn fly(&mut self, st: &State, motion: Motion, f: &Flight) -> Option<Duration> {
        if st.pill() != Pill::Shot {
            return None;
        }
        let (b, at) = (&f.picture, f.at);
        let time = motion.flight();
        let k = self.scale;
        let pill = self.surface(Slot::Bar(Island::Status)).filter(|s| !time.is_zero() && self.side.shows(Island::Status) && matches!(s.what, What::Island(_)))?.rect;
        let to = px(views::bar::shot_place(st)?.offset(pill.x, pill.y), k);
        // As large as the pointer can hold, and all of it on the screen.
        let w = (f.width * k).min(self.m.w as f32 / 3.0);
        let h = w * to.h / to.w;
        let on = |at: i32, size: f32, all: i32| (at as f32 - size / 2.0).clamp(12.0 * k, (all as f32 - size - 12.0 * k).max(12.0 * k));
        let from = rect(on(at.0 - self.m.x, w, self.m.w), on(at.1 - self.m.y, h, self.m.h), w, h);
        let v = smooth_compose::play::fly(&self.gfx, b, k, from, to, views::bar::SHOT_ROUND * k, f.fresh, time).ok()?;
        self.panels.Children().and_then(|c| c.InsertAtTop(&v)).ok()?;
        self.shot_flight = Some(v);
        Some(time)
    }
    /// Something has landed in an island: it gives way for a moment.
    pub fn land(&self, i: Island, motion: Motion) {
        if let Some(s) = self.surface(Slot::Bar(i)).filter(|_| !motion.reduced && self.side.shows(i)) {
            let _ = s.glass.press(true, None).and_then(|_| s.glass.press(false, motion.bounce()));
        }
    }
    /// For games: not even the thread at the edge stays.
    pub fn vanish(&self, gone: bool) {
        win::visible(self.input, !gone);
    }

    /// Finish what was scheduled. Returns when to look again.
    pub fn tick(&mut self, now: Instant) -> Option<Instant> {
        let mut next: Option<Instant> = None;
        let mut soon = |t: Option<Instant>| {
            if let Some(t) = t {
                next = Some(next.map_or(t, |n| n.min(t)));
            }
        };
        for s in self.bar.iter_mut().map(|b| &mut b.1).chain([&mut self.pop, &mut self.sheet, &mut self.menu, &mut self.tip, &mut self.languages, &mut self.cargo].into_iter().flatten()) {
            soon(s.tick(now));
        }
        self.leaving.retain_mut(|(s, c)| {
            let t = s.tick(now);
            soon(t);
            // A surface on its way out lives until its glass is hidden.
            let keep = s.glass.leaving();
            if !keep {
                let _ = match c {
                    Some(c) => self.bars.Children().and_then(|k| k.Remove(&c.visual)),
                    None => self.panels.Children().and_then(|k| k.Remove(&s.glass.root)),
                };
            }
            keep
        });
        if self.thumbs_at.is_some_and(|t| now >= t) {
            self.thumbs_at = None;
            if let Some(s) = self.pop.as_ref().filter(|s| matches!(s.what, What::Windows(_))) {
                let live = s.glass.shape(now).rect;
                let target = s.glass.target().rect;
                let list: Vec<_> = s.page.out.thumbs.iter().filter_map(|(id, r)| {
                    pinned_preview(live, target, s.glass.anchor(), px(*r, self.scale)).map(|r| (*id, r))
                }).collect();
                let alpha = if self.preview_fade.is_zero() { 1.0 } else {
                    (now.saturating_duration_since(self.preview_ready).as_secs_f32() / self.preview_fade.as_secs_f32()).min(1.0)
                };
                self.thumbs.present(&list, 9.0 * self.scale, alpha);
                if alpha < 1.0 || !s.glass.settled(now) {
                    self.thumbs_at = Some(now + Duration::from_millis(8));
                }
            } else {
                let list = self.wanted_pictures();
                self.thumbs.show(&list, 9.0 * self.scale);
            }
        }
        soon(self.thumbs_at);
        let panels = &self.panels;
        self.fading_drags.retain(|(v, t)| {
            if now >= *t {
                let _ = panels.Children().and_then(|c| c.Remove(v));
            }
            now < *t
        });
        soon(self.fading_drags.iter().map(|f| f.1).min());
        if self.hide_at.is_some_and(|t| now >= t) {
            self.hide_at = None;
            win::visible(self.show, false);
        }
        soon(self.hide_at);
        next
    }
    pub fn raise(&self) {
        if self.side != Side::Gone {
            win::raise(self.show);
            win::raise(self.input);
        } else if !self.kept_off {
            win::raise(self.input);
        }
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        self.thumbs.clear();
        self.strip = None;
        self.top_strip = None;
        crate::uia::forget(self.input);
        crate::drop::refuse(self.input);
        win::destroy(self.input);
        win::destroy(self.show);
    }
}

fn inside_strip(strip: Option<(i32, i32, i32, i32, i32)>, x: i32, y: i32) -> bool {
    strip.is_some_and(|(left, top, right, bottom, _)| (left..right).contains(&x) && (top..bottom).contains(&y))
}

#[test]
fn panel_motion_does_not_touch_the_edge_strip() {
    for scale in [1.0, 1.5, 2.0] {
        for &edge in Edge::ALL {
            let strip = edge_strip(Side::Panel, false, false, edge, scale, 1920, 1080);
            for y in [10, 300, 540, 640, 1070] {
                assert!(!inside_strip(strip, 600, y));
            }
            let y = if edge == Edge::Top { 0 } else { 1079 };
            assert!(inside_strip(strip, 600, y));
            assert!(!inside_strip(strip, 1920, y));
            assert!(!inside_strip(None, 600, y));
        }
    }
}

/// Keep the outer pixel at both ends of the bar after the islands finish
/// sliding in. A hidden bar has a slightly taller target for revealing it.
fn edge_strip(side: Side, fullscreen: bool, replacing: bool, edge: Edge, scale: f32, w: i32, h: i32) -> Option<(i32, i32, i32, i32, i32)> {
    if fullscreen || (side == Side::Here && !replacing) {
        return None;
    }
    let height = if side == Side::Here { 1 } else { (2.0 * scale).round().max(2.0) as i32 };
    let y = if edge == Edge::Bottom { h - height } else { 0 };
    Some((0, y, w, y + height, 0))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn both_corners_stay_covered_after_reveal_except_in_fullscreen_or_trial() {
        let strip = |side, full, replace, edge| edge_strip(side, full, replace, edge, 1.5, 1920, 1080);
        assert_eq!(strip(Side::Gone, false, true, Edge::Bottom), Some((0, 1077, 1920, 1080, 0)));
        assert_eq!(strip(Side::Here, false, true, Edge::Bottom), Some((0, 1079, 1920, 1080, 0)));
        assert_eq!(strip(Side::Here, false, true, Edge::Top), Some((0, 0, 1920, 1, 0)));
        assert_eq!(strip(Side::Here, true, true, Edge::Bottom), None);
        assert_eq!(strip(Side::Here, false, false, Edge::Bottom), None);
    }

    #[test]
    fn win32_input_region_covers_both_ends_but_leaves_the_desktop_above_free() {
        use windows::Win32::Graphics::Gdi::*;
        use windows::Win32::UI::WindowsAndMessaging::*;
        unsafe {
            let h = CreateWindowExW(WS_EX_TOOLWINDOW, w!("STATIC"), None, WS_POPUP, 0, 0, 1920, 1080, None, None, None, None).unwrap();
            let region = CreateRectRgn(0, 0, 0, 0);
            for side in [Side::Gone, Side::Here] {
                let strip = edge_strip(side, false, true, Edge::Bottom, 1.0, 1920, 1080).unwrap();
                win::region(smooth_platform::util::id(h), &[strip, (500, 1010, 1420, 1080, 20)]);
                GetWindowRgn(h, region);
                for x in [0, 1919] {
                    assert!(PtInRegion(region, x, 1079).as_bool());
                    assert!(!PtInRegion(region, x, 1076).as_bool());
                }
            }
            let _ = DeleteObject(region.into());
            DestroyWindow(h).unwrap();
        }
    }

    #[test]
    fn layout_temporarily_reveals_status_while_start_stays_open() {
        let mut bar = smooth_core::config::Bar::default();
        for (status, apps) in [(Edge::Top, Edge::Bottom), (Edge::Bottom, Edge::Top)] {
            bar.edges.insert(Island::Status, status);
            bar.edges.insert(Island::Apps, apps);
            let rows = |languages, hover| Side::covered_rows(&bar, Scene::default(), Some(apps), languages, |edge| !(hover && edge == status));
            for (languages, hover, visible) in [(false,false,false), (true,false,true), (true,true,true), (false,true,true), (false,false,false)] {
                let side = rows(languages, hover);
                assert!(side.shows(Island::Apps));
                assert_eq!(side.shows(Island::Status), visible);
            }
        }
    }

    #[test]
    fn covered_edges_hide_independently() {
        let mut bar = smooth_core::config::Bar::default();
        let scene = Scene::default();
        assert_eq!(Side::covered(&bar, scene, |e| e == Edge::Top), Side::Here);
        assert_eq!(Side::covered(&bar, scene, |_| true), Side::Gone);
        bar.edges.insert(Island::Apps, Edge::Top);
        for &edge in Edge::ALL {
            let side = Side::covered(&bar, scene, |e| e == edge);
            assert_eq!(side.shows(Island::Apps), edge != Edge::Top);
            assert_eq!(side.shows(Island::Status), edge != Edge::Bottom);
            assert!(side.hidden_at(edge));
        }
        assert_eq!(Side::covered(&bar, scene, |_| true), Side::Gone);
        assert_eq!(Side::covered(&bar, scene, |_| false), Side::Here);
    }

    #[test]
    fn the_bar_leaves_only_when_nobody_needs_it() {
        let away = Scene { away: true, ..Default::default() };
        assert_eq!(Side::of(Scene { news: true, middle: true, ..Default::default() }), Side::Here);
        assert_eq!(Side::of(away), Side::Gone);
        assert_eq!(Side::of(Scene { revealed: true, ..away }), Side::Here);
        assert_eq!(Side::of(Scene { used: true, news: true, ..away }), Side::Here);
        assert_eq!(Side::of(Scene { news: true, middle: true, ..away }), Side::Pill);
        assert_eq!(Side::of(Scene { middle: true, ..away }), Side::Panel);
        assert!(Side::Pill.shows(Island::Status) && !Side::Pill.shows(Island::Apps));
    }
}

fn intersects_drag((x, y): (i32, i32), (u, v): (i32, i32), (l, t, r, b): (i32, i32, i32, i32)) -> bool {
    x.min(u) < r && x.max(u) >= l && y.min(v) < b && y.max(v) >= t
}

#[test]
fn desktop_selection_only_dims_on_intersection() {
    let island = (800, 12, 1100, 60);
    assert!(!intersects_drag((0, 0), (799, 100), island));
    assert!(!intersects_drag((900, 60), (1000, 100), island));
    assert!(intersects_drag((1200, 100), (700, 0), island));
    assert!(intersects_drag((805, 15), (805, 15), island));
}
