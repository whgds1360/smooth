use crate::{
    frame::label as t,
    library::{key, Control as C, Entry},
    state::*,
    ui::*,
};
use smooth_core::{color::rgb, i18n::tr, rect, Rect};

pub fn sort_name(n: usize) -> &'static str {
    match n {
        1 => t("По названию", "By name", "Nazwa"),
        2 => t("Недавние", "Recent", "Ostatnie"),
        3 => t("Сначала избранные", "Favorites first", "Ulubione najpierw"),
        _ => t("По дате добавления", "Date added", "Data dodania"),
    }
}
pub fn star_name(yes: bool) -> &'static str {
    if yes {
        t("Убрать из избранного", "Remove from favorites", "Usuń z ulubionych")
    } else {
        t("Добавить в избранное", "Add to favorites", "Dodaj do ulubionych")
    }
}
fn star(ui: &mut Ui, r: Rect, yes: bool, name: &str, act: Act) {
    ui.p.icon(if yes { '\u{E735}' } else { '\u{E734}' }, r, 16., if yes { rgb(0xffcc53) } else { rgb(0xfafafa) });
    ui.spot(r, name, 12., act).tip = Some(name.to_string());
}
fn list(st: &State) -> Vec<&Entry> {
    let b = &st.cfg.bar;
    let fav = |e: &Entry| b.wallpaper_favorites.contains(&key(&e.path));
    let mut all: Vec<_> = st.library.entries.iter().filter(|e| !st.library.favorites_only || fav(e)).collect();
    match b.wallpaper_sort {
        1 => {}
        2 => all.sort_by_cached_key(|e| {
            let k = key(&e.path);
            b.wallpaper_recent.iter().position(|v| v == &k).unwrap_or(usize::MAX)
        }),
        3 => all.sort_by_cached_key(|e| !fav(e)),
        _ => all.sort_by_key(|e| std::cmp::Reverse(e.added)),
    }
    all
}
fn grid(st: &State, ctx: Ctx) -> (usize, usize) {
    let b = &st.cfg.bar;
    if b.wallpaper_auto {
        (if ctx.w < 500. { 2 } else { 3 }, (((ctx.h - 300.) / 100.) as usize).clamp(2, 4))
    } else {
        (b.wallpaper_columns.clamp(2, 5), b.wallpaper_rows.clamp(2, 5))
    }
}
pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    let (cols, rows) = grid(st, ctx);
    let (w, h): (f32, f32) = if st.library.preferences {
        (450., 82. + if st.cfg.bar.wallpaper_auto { 200. } else { 300. })
    } else if st.library.settings {
        let width = (if ctx.w >= 970. {
            940f32
        } else if ctx.w >= 710. {
            680.
        } else {
            440.
        })
        .min(ctx.w - 24.);
        let height = st.library.player.as_ref().map_or(0., |p| layout(p, &st.library.expanded, width - 36.).1);
        (width, 130. + height)
    } else {
        ((cols as f32 * 142. + 28.).max(440.), 188. + rows as f32 * 88.)
    };
    (w.min(ctx.w - 24.), h.min(ctx.h - 90.))
}
fn preview(ui: &mut Ui, e: &Entry, r: Rect) -> bool {
    if let Some(b) = e.preview.as_ref().and_then(|v| ui.st.icon(&format!("wall:{v}"))) {
        ui.p.image(&b, r, 10., 1.);
        true
    } else {
        ui.p.fill(r, 10., ui.c.card);
        false
    }
}
pub fn draw(ui: &mut Ui, mut a: Rect) {
    let st = ui.st;
    let lib = &st.library;
    let mut h = a.cut_top(36.);
    a.cut_top(10.);
    if lib.preferences {
        h.cut_left(5.);
        ui.icon_button(h.cut_left(36.), g::BACK, tr("Back"), Act::WallPreferences);
        ui.text(t("Настройки виджета", "Widget settings", "Ustawienia widżetu"), h, 16., 600, ui.c.text);
        return super::settings::widget_preferences(ui, a);
    }
    if lib.settings {
        if let Some(p) = &lib.player {
            ui.icon_button(h.cut_left(38.), g::BACK, tr("Back"), Act::WallpaperControl(C::Settings));
            ui.text(&p.title, h, 16., 600, ui.c.text);
            let mut foot = a.cut_bottom(38.);

            ui.button(foot.cut_right(120.), None, t("Сбросить", "Reset", "Resetuj"), Kind::Normal, Act::WallpaperControl(C::Reset));
            a.cut_bottom(10.);
            let height = layout(p, &st.library.expanded, a.w).1;
            ui.out.body = Some((a, height));
            return;
        }
    }
    ui.icon_button(h.cut_right(34.), g::SETTINGS, tr("Settings"), Act::WallPreferences);
    star(ui, h.cut_right(34.), lib.favorites_only, t("Только избранные", "Favorites only", "Tylko ulubione"), Act::WallFilter);
    let sort = h.cut_right(174f32.min(h.w * 0.65));
    ui.button(sort, Some('\u{E70D}'), sort_name(st.cfg.bar.wallpaper_sort), Kind::Normal, Act::Open(What::Menu(Menu::WallSort)));
    ui.text(tr("Wallpaper"), h, 16., 600, ui.c.text);
    let foot = a.cut_bottom(36.);
    if st.frame.ready && st.frame.path.is_some() {
        ui.button(foot, Some('\u{E8A7}'), t("Открыть Frame Rust", "Open Frame Rust", "Otwórz Frame Rust"), Kind::Normal, Act::WallpaperControl(C::Show));
    } else {
        ui.button(foot, None, t("Настройки плагина", "Plugin settings", "Ustawienia wtyczki"), Kind::Normal, Act::Open(What::Settings(Page::Plugins)));
    }
    a.cut_bottom(10.);
    let row = a.cut_bottom(52.);
    ui.p.fill(row, 14., ui.c.card);
    if let Some(p) = &lib.player {
        let mut line = row.inset(6., 0.);
        ui.icon_button(line.cut_left(34.).center(32., 32.), if p.paused { g::PLAY } else { g::PAUSE }, if p.paused { tr("Resume") } else { tr("Pause") }, Act::WallpaperControl(C::Pause));
        let pic = line.cut_left(62.).center(56., 36.);
        if let Some(e) = lib.entries.iter().find(|e| e.path == p.path) {
            preview(ui, e, pic);
        }
        ui.spot(pic, tr("Settings"), 10., Act::WallpaperControl(C::Settings));
        ui.icon_button(line.cut_right(34.).center(32., 32.), g::SETTINGS, tr("Settings"), Act::WallpaperControl(C::Settings));
        let k = key(&p.path);
        let fav = st.cfg.bar.wallpaper_favorites.contains(&k);
        star(ui, line.cut_right(32.).center(30., 30.), fav, star_name(fav), Act::WallStar(k));
        let mut text = line.inset(6., 6.);
        ui.text(&p.title, text.cut_top(22.), 13., 600, ui.c.text);
        ui.text(if p.paused { t("На паузе", "Paused", "Pauza") } else { t("Сейчас на экране", "Now playing", "Teraz") }, text, 12., 400, ui.c.dim);
    } else {
        ui.center(t("Выберите обои из библиотеки", "Choose a wallpaper", "Wybierz tapetę"), row, 13., 400, ui.c.dim)
    }
    a.cut_bottom(8.);
    let count = list(st).len();
    if count == 0 {
        ui.center(if lib.entries.is_empty() { &lib.status } else { t("В избранном пока нет обоев", "No favorites yet", "Brak ulubionych") }, a, 13., 400, ui.c.dim);
    } else {
        let (cols, rows) = grid(st, ui.ctx);
        ui.out.body = Some((a, count.div_ceil(cols) as f32 * a.h / rows as f32))
    }
}
pub fn body(ui: &mut Ui, mut a: Rect) {
    let st = ui.st;
    if st.library.settings {
        controls(ui, a);
        return;
    }
    let (cols, rows) = grid(st, ui.ctx);
    let stride = (size(st, ui.ctx).1 - 188.) / rows as f32;
    for group in list(st).chunks(cols) {
        for (e, mut r) in group.iter().zip(a.cut_top(stride).columns(cols, 8.)) {
            r.cut_bottom(7.);

            let k = key(&e.path);
            let active = st.library.player.as_ref().is_some_and(|p| p.path == e.path);
            if ui.p.sees(r) {
                preview(ui, e, r);
            }
            if active {
                ui.p.stroke(r.inset(1., 1.), 10., 2., ui.c.accent)
            }
            let spot = ui.spot(r, &e.title, 10., if active { Act::WallpaperControl(C::Settings) } else { Act::LiveWallpaper(e.path.clone()) });
            spot.alt = Act::Open(What::Menu(Menu::WallStar(k.clone())));

            if !st.cfg.bar.wallpaper_hover {
                spot.glow = None
            }
            if st.cfg.bar.wallpaper_names {
                let label = rect(r.x + 3., r.bottom() - 24., r.w - 6., 21.);
                ui.p.fill(label, 7., rgb(0x000000).alpha(0.7));
                if st.cfg.look.marquee && st.look.animations && ui.p.measure(&e.title, 11., 500) > label.w - 10. {
                    ui.out.hover_titles.push((ui.out.spots.len() - 1, label, e.title.clone()));
                }
                ui.text(&e.title, label.inset(5., 0.), 11., 500, rgb(0xffffff));
            }
            let s = rect(r.x + 5., r.y + 5., 25., 25.);
            ui.p.fill(s, 12., rgb(0x000000).alpha(0.54));
            let fav = st.cfg.bar.wallpaper_favorites.contains(&k);
            star(ui, s, fav, star_name(fav), Act::WallStar(k));
        }
    }
}

struct Section {
    id: usize,
    group: usize,
    title: String,
    fields: Vec<usize>,
    card: Rect,
}
fn sections(fields: &[crate::library::FieldOption]) -> Vec<Section> {
    let new = |id, group, title: &str| Section { id, group, title: title.into(), fields: vec![], card: rect(0., 0., 0., 0.) };
    let mut list = vec![
        new(0, 3, t("Воспроизведение", "Playback", "Odtwarzanie")),
        new(1, 0, t("Изображение", "Image", "Obraz")),
        new(2, 1, t("Цвет", "Color", "Kolor")),
        new(3, 2, t("Дополнительно", "Additional", "Dodatkowe")),
    ];
    for (i, f) in fields.iter().enumerate() {
        match f.group {
            3 => list[0].fields.push(i),
            0 | 1 => list[f.group + 1].fields.push(i),
            _ if f.kind == "text" => list.push(new(i + 4, 2, &f.title)),
            _ => list.last_mut().unwrap().fields.push(i),
        }
    }
    list.retain(|s| s.group == 3 || !s.fields.is_empty());
    list
}
fn layout(p: &crate::library::Player, expanded: &std::collections::BTreeSet<usize>, width: f32) -> (Vec<Section>, f32) {
    let n = if width >= 855. {
        3
    } else if width >= 595. {
        2
    } else {
        1
    };
    let mut cols = rect(0., 0., width, 1e7).columns(n, 12.);
    let mut cards = sections(&p.fields);
    for s in &mut cards {
        let mut h = 44.;
        if expanded.contains(&s.id) {
            if s.group == 3 {
                h += 188. + (p.supports_speed as u8 + p.supports_fps as u8) as f32 * 40. + if p.can_music { 46. } else { 0. };
            }
            h += s.fields.iter().map(|&i| p.fields[i].height()).sum::<f32>();
        }
        let col = cols.iter_mut().min_by(|x, y| x.y.total_cmp(&y.y)).unwrap();
        s.card = col.cut_top(h);
        col.cut_top(12.);
    }
    let h = cards.iter().map(|s| s.card.bottom()).fold(0., f32::max);
    (cards, h)
}
fn controls(ui: &mut Ui, a: Rect) {
    let st = ui.st;
    let Some(p) = &st.library.player else { return };
    let d = st.library.draft.unwrap_or(p.options);
    let c = ui.c;
    for Section { id, group, title, mut card, fields: indices } in layout(p, &st.library.expanded, a.w).0 {
        card.x += a.x;
        card.y += a.y;
        let fields = indices.into_iter().map(|i| (i, &p.fields[i]));
        ui.p.fill(card, 14., c.card);
        let mut area = card.inset(12., 8.);
        let open = st.library.expanded.contains(&id);
        let mut head = area.cut_top(28.);
        ui.p.icon(if open { '\u{E70E}' } else { '\u{E70D}' }, head.cut_right(22.), 13., c.dim);
        ui.text(&title, head, 14., 600, c.text);
        let header = ui.spot(rect(card.x, card.y, card.w, if open { 36. } else { 44. }), &title, 12., Act::WallSection(id));
        header.tip = Some(title);
        if !open {
            continue;
        }
        if group == 3 {
            let pic = area.cut_top(94.);
            if let Some(item) = st.library.entries.iter().find(|e| e.path == p.path) {
                preview(ui, item, pic);
            }
            let mut row = area.cut_top(46.);
            ui.button(
                row.cut_left(112.).center(110., 32.),
                Some(if p.paused { g::PLAY } else { g::PAUSE }),
                if p.paused { tr("Resume") } else { tr("Pause") },
                Kind::Normal,
                Act::WallpaperControl(C::Pause),
            );
            row.cut_left(12.);
            let sound = t("Звук", "Sound", "Dźwięk");
            ui.text(sound, row, 13., 400, c.text);
            ui.toggle(row, 0., 10., !p.options.muted, sound, Act::WallpaperControl(C::Mute));
            ui.text(tr("Volume"), area.cut_top(18.), 12., 400, c.text);
            thin(ui, area.cut_top(22.), p.options.volume as f32 / 100., tr("Volume"), Slide::WallpaperVolume, format!("{}%", p.options.volume));
            area.cut_top(5.);
            if p.supports_speed {
                let name = t("Скорость", "Speed", "Prędkość");
                ui.text(name, area.cut_top(18.), 12., 400, c.text);
                thin(ui, area.cut_top(22.), (d.speed - 25) as f32 / 175., name, Slide::WallpaperSpeed, format!("{}%", d.speed));
            }
            if p.supports_fps {
                ui.text("FPS", area.cut_top(18.), 12., 400, c.text);
                thin(ui, area.cut_top(22.), (d.fps - 1) as f32 / 239., "FPS", Slide::WallpaperFps, d.fps.to_string());
            }
            if p.can_music {
                let mut row = area.cut_top(46.);
                if p.music.is_some() {
                    ui.icon_button(row.cut_right(36.), g::CLOSE, tr("Remove"), Act::WallpaperControl(C::Music(false)));
                }
                let name = p.music.as_ref().and_then(|v| v.file_name()?.to_str()).unwrap_or(t("Добавить музыку", "Add music", "Dodaj muzykę"));
                ui.button(row.inset(0., 7.), None, name, Kind::Normal, Act::WallpaperControl(C::Music(true)));
            }
        }
        for (i, f) in fields {
            let mut row = area.cut_top(f.height());
            let act = Act::WallpaperControl(C::Change(i));
            if f.kind == "text" {
                ui.text(&f.title, row, 13., 600, c.text);
            } else if f.kind == "color" {
                let color = f.rgb();
                let hex = color.iter().fold(0u32, |acc, v| (acc << 8) | (v * 255.).round() as u32);
                let mut head = row.cut_top(24.);
                ui.p.fill(head.cut_right(34.).inset(0., 3.), 6., rgb(hex));
                ui.right(&format!("#{hex:06X}"), head.cut_right(76.).inset(6., 0.), 12., 400, c.dim);
                ui.text(&f.title, head, 12., 400, c.text);
                for (n, v) in color.into_iter().enumerate() {
                    let mut line = row.cut_top(26.);
                    ui.text(["R", "G", "B"][n], line.cut_left(20.), 12., 600, c.dim);
                    thin(ui, line, v, &f.title, Slide::WallRgb(i, n), format!("{:.0}", 255. * v));
                }
            } else if f.is_input() {
                ui.text(&f.title, row.cut_top(21.), 12., 400, c.text);
                ui.field(row.cut_top(34.), Field::WallText(i), &f.title, None, 13.);
            } else if let Some((lo, hi, _)) = f.range {
                let v = f.value.as_f64().unwrap_or(lo);
                let l = row.cut_top(21.);
                let txt = if group == 1 && f.id == "hue" {
                    format!("{v:.0}°")
                } else if group == 2 {
                    format!("{v:.2}")
                } else {
                    format!("{:.0}%", 100. * v)
                };

                ui.text(&f.title, l, 12., 400, c.text);
                thin(ui, row.cut_top(22.), ((v - lo) / (hi - lo)) as f32, &f.title, Slide::WallpaperField(i), txt);
            } else if f.choices.is_empty() {
                let b = f.value.as_bool().unwrap_or(false);
                ui.toggle(row, 0., 10., b, &f.title, act);
                row.cut_right(49.);
                ui.text(&f.title, row, 12., 400, c.text);
            } else {
                let name = f.choices.iter().find(|(_, v)| v == &f.value).map(|(s, _)| s.as_str()).unwrap_or("…");
                let button = if group == 2 {
                    ui.text(&f.title, row.cut_top(21.), 12., 400, c.text);
                    row.cut_top(34.)
                } else {
                    let button = row.cut_right(134.).inset(0., 8.);
                    ui.text(&f.title, row, 12., 400, c.text);
                    button
                };
                ui.button(button, Some('\u{E70D}'), name, Kind::Normal, Act::Open(What::Menu(Menu::WallChoice(i))));
            }
        }
    }
}

#[test]
fn favorites_are_a_filter_or_a_sort() {
    let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: smooth_core::config::Lang::En };
    let mut st = State::new(Default::default(), look);
    for title in ["a", "b", "c"] {
        st.library.entries.push(Entry { title: title.into(), path: title.into(), added: None, preview: None });
    }
    st.cfg.bar.wallpaper_favorites.push("b".into());
    st.cfg.bar.wallpaper_sort = 3;
    assert_eq!(list(&st).len(), 3);
    assert_eq!(list(&st)[0].title, "b");
    st.library.favorites_only = true;
    assert_eq!(list(&st).len(), 1);
    st.library.favorites_only = false;
    st.cfg.bar.wallpaper_recent.push("c".into());
    st.cfg.bar.wallpaper_sort = 2;
    assert_eq!(list(&st)[0].title, "c");
}
fn thin(ui: &mut Ui, mut r: Rect, v: f32, label: &str, slide: Slide, value: String) {
    if ui.st.cfg.general.slider_percent || !value.ends_with('%') {
        ui.right(&value, r.cut_right(56.), 12., 600, ui.c.dim);
    }
    let track = r.inset(7., 0.);
    let v = v.clamp(0., 1.);
    let y = track.cy();
    let x = track.x + v * track.w;
    ui.p.fill(rect(track.x, y - 2., track.w, 4.), 2., ui.c.text.alpha(0.23));
    if v > 0. {
        ui.p.fill(rect(track.x, y - 2., track.w * v, 4.), 2., ui.c.accent);
    }
    ui.p.circle(x, y + 1., 8.5, rgb(0).alpha(0.22));
    ui.p.circle(x, y, 7.5, rgb(0xffffff));
    let s = ui.spot(track, label, 10., Act::Slide(slide));
    s.role = Role::Slider;
    s.value = v;
    s.glow = None;
}

#[test]
fn widget_height_tracks_manual_grid_rows() {
    let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: smooth_core::config::Lang::En };
    let mut st = State::new(Default::default(), look);
    let ctx = Ctx { apps: 10, monitor: 0, w: 1920., h: 1080. };
    st.library.preferences = true;
    st.cfg.bar.wallpaper_auto = true;
    assert_eq!(size(&st, ctx).1, 282.);
    st.cfg.bar.wallpaper_auto = false;
    assert_eq!(size(&st, ctx).1, 382.);
}

#[test]
fn headings_keep_long_groups_together() {
    use serde_json::json;
    let mut defs = vec![json!({"key":"before","propType":"bool"}), json!({"key":"style","label":"Style","propType":"text"})];
    for i in 0..50 {
        defs.push(json!({"key":i.to_string(),"propType":"slider"}));
    }
    defs.push(json!({"key":"format","label":"Format","propType":"text"}));
    defs.push(json!({"key":"last","propType":"color"}));
    let p = crate::library::test_player(defs);
    let mut open = std::collections::BTreeSet::new();
    let (cards, compact) = layout(&p, &open, 904.);
    assert_eq!(compact, 100.);
    assert_eq!(cards[3].fields.len(), 1);
    assert_eq!(cards[4].title, "Style");
    assert_eq!(cards[4].fields.len(), 50);
    assert_eq!(cards[5].title, "Format");
    assert_eq!(cards[5].fields.len(), 1);
    open.insert(cards[4].id);
    assert_eq!(layout(&p, &open, 904.).1, compact + 50. * 48.);
    open.clear();
    assert_eq!(layout(&p, &open, 904.).1, compact);
}
