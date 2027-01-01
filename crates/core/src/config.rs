//! Settings. One TOML file; anything missing or wrong falls back to its default.
use crate::color::Color;
use crate::feeds::Town;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

macro_rules! choice {
    ($(#[$m:meta])* $n:ident { $($v:ident),+ }) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "kebab-case")]
        pub enum $n { #[default] $($v),+ }
        impl $n { pub const ALL: &'static [$n] = &[$($n::$v),+]; }
    };
}

choice!(StartGrid { Auto, Three, Four, Five, Six, Manual });

impl StartGrid {
    pub fn fixed(self, custom: usize) -> Option<usize> {
        match self {
            Self::Auto => None,
            Self::Three => Some(3),
            Self::Four => Some(4),
            Self::Five => Some(5),
            Self::Six => Some(6),
            Self::Manual => Some(custom),
        }
    }
}

choice!(StartAlign { Left, Center, Right });

impl StartAlign {
    pub fn slot(self, count: usize) -> usize {
        match self {
            Self::Left => 0,
            Self::Center => count / 2,
            Self::Right => count,
        }
    }

    pub fn menu_x(self, x: f32, width: f32, menu: f32) -> f32 {
        x + (width - menu)
            * match self {
                Self::Left => 0.0,
                Self::Center => 0.5,
                Self::Right => 1.0,
            }
    }
}

choice!(BarAlign { Center, Left, Right, Spread });
choice!(Edge { Bottom, Top });
choice!(QuickTile { Quiet, Focus, Theme, Screenshot, Picker, NightLight, Cast, Accessibility });
choice!(
    /// When the bar leaves by itself.
    Hide { Never, Covered, Always }
);
choice!(
    /// Which limit of an account stands for all of them.
    Number { Fullest, Session, Week }
);
choice!(
    /// What the numbers and rings of the AI limits stand for.
    Count { Left, Used }
);
choice!(
    /// How much of the AI limits the bar shows: only rings, one inside the other, or also words.
    Detail { Rings, Numbers, Names }
);
choice!(
    /// Which news of the agents in T3 Code the pill tells: none, only when one cannot go on alone, or also when one is done.
    Agents { Off, Needed, All }
);
choice!(
    /// Where an AI account is shown.
    Seat { Bar, Panel, Hidden }
);
choice!(Glass { Live, Wallpaper, Solid });
choice!(Theme { Dark, Light, Auto });
choice!(MotionStyle { Springy, Calm });
choice!(IslandMotion { Cursor, Together, Center, Instant });
choice!(PopupMotion { Click, Center, Slide, Fade, Instant });
choice!(MotionSpeed { Normal, Relaxed, Snappy });
choice!(Clock { Auto, H24, H12 });
choice!(Units { Celsius, Fahrenheit });
choice!(Lang { Auto, En, Pl, Ru });
choice!(StatusGroup { Weather, Language, Microphone, System, Music, Clock });

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Size {
    #[default]
    Normal,
    Small,
    Large,
    Larger,
    #[serde(untagged)]
    Percent(u8),
}
choice!(Engine { Google, DuckDuckGo, Bing, Brave });

impl Size {
    pub fn percent(self) -> u8 {
        match self {
            Size::Small => 88,
            Size::Normal => 100,
            Size::Large => 114,
            Size::Larger => 130,
            Size::Percent(p) => p.clamp(88, 130),
        }
    }
    pub fn factor(self) -> f32 {
        self.percent() as f32 / 100.0
    }
    pub fn position(self) -> f32 {
        (self.percent() - 88) as f32 / 42.0
    }
    pub fn from_position(v: f32) -> Self {
        Self::Percent(88 + (42.0 * v.clamp(0.0, 1.0)).round() as u8)
    }
}

impl Engine {
    pub fn url(self, q: &str) -> String {
        let base = match self {
            Engine::Google => "https://www.google.com/search?q=",
            Engine::DuckDuckGo => "https://duckduckgo.com/?q=",
            Engine::Bing => "https://www.bing.com/search?q=",
            Engine::Brave => "https://search.brave.com/search?q=",
        };
        format!("{base}{}", crate::search::encode(q))
    }
    pub fn name(self) -> &'static str {
        match self {
            Engine::Google => "Google",
            Engine::DuckDuckGo => "DuckDuckGo",
            Engine::Bing => "Bing",
            Engine::Brave => "Brave",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Island {
    Tray,
    Status,
    Pill,
    Apps,
    Memory,
    Cpu,
    Disk,
    Network,
    Ai,
    Github,
    ScreenTime,
    Wallpaper,
    Settings,
}

impl Island {
    pub const ALL: &'static [Island] =
        &[Island::Tray, Island::Status, Island::Apps, Island::Memory, Island::Cpu, Island::Disk, Island::Network, Island::Ai, Island::Github, Island::ScreenTime, Island::Wallpaper, Island::Settings];
    /// The pill and the apps are the bar itself; the rest can be switched off.
    pub fn fixed(self) -> bool {
        matches!(self, Island::Pill | Island::Apps | Island::Status)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub general: General,
    pub look: Look,
    pub bar: Bar,
    pub home: Home,
    pub weather: WeatherCfg,
    pub search: SearchCfg,
    pub alerts: Alerts,
    pub games: Games,
    pub feeds: Feeds,
    pub ai: Ai,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct General {
    pub language: Lang,
    pub name: String,
    pub size: Size,
    pub slider_percent: bool,
    pub window_previews: bool,
    pub layout_switcher: bool,
    pub replace_taskbar: bool,
    pub mini_bin: bool,
    pub win_key: bool,
    pub alt_tab: bool,
    pub media_keys: bool,
    /// Win+V opens our list of copied things.
    pub clips_key: bool,
    pub clock: Clock,
    pub week_starts_monday: bool,
    pub welcomed: bool,
    /// Ask GitHub for new versions.
    pub updates: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub theme: Theme,
    pub glass: Glass,
    /// 0.3 (clear) – 0.95 (nearly solid).
    pub tint: f32,
    /// `#rrggbb`; empty follows the wallpaper.
    pub accent: String,
    pub font: String,
    pub style: MotionStyle,
    pub island_motion: IslandMotion,
    pub popup_motion: PopupMotion,
    pub speed: MotionSpeed,
    pub accent_selection: bool,
    pub accent_explorer: bool,
    pub accent_console: bool,
    pub minimal_explorer: bool,
    pub transparent_explorer: bool,
    pub explorer_transparency: u8,
    pub transparent_console: bool,
    pub marquee: bool,
    pub album_colour: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bar {
    pub edge: Edge,
    pub edges: BTreeMap<Island, Edge>,
    pub start_align: StartAlign,
    pub center_start: bool,
    pub start_grid: StartGrid,
    pub grid_columns: usize,
    pub grid_rows: usize,
    pub pinned_tiles: bool,
    pub rounded_tiles: bool,
    pub order: Vec<Island>,
    pub tray_size: Size,
    pub wallpaper_auto: bool,
    pub wallpaper_columns: usize,
    pub wallpaper_rows: usize,
    pub wallpaper_names: bool,
    pub wallpaper_hover: bool,
    pub wallpaper_sort: usize,
    pub wallpaper_favorites: Vec<String>,
    pub wallpaper_recent: Vec<String>,
    pub tray_auto: bool,
    pub tray_columns: usize,
    pub tray_rows: usize,
    pub hidden_tiles: Vec<QuickTile>,
    pub show_date: bool,
    pub show_language: bool,
    pub show_mic: bool,
    pub separate_mic: bool,
    pub show_cover: bool,
    pub status_order: Vec<StatusGroup>,
    pub alignment: BTreeMap<Island, BarAlign>,
    pub all_screens: bool,
    pub hide: Hide,
    /// Only while the bar never hides.
    pub reserve_space: bool,
    pub magnify: bool,
    pub labels: bool,
    /// App ids. `None` until the first change: then the taskbar's own pins are used.
    pub pins: Option<Vec<String>>,
    pub hidden_apps: Vec<String>,
    pub icons: BTreeMap<String, String>,
    pub start_pins: Option<Vec<String>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Home {
    pub media: bool,
    pub timer: bool,
    pub stash: bool,
    pub todo: bool,
    pub notifications: bool,
    pub calendar: bool,
    pub focus_minutes: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WeatherCfg {
    pub town: Option<Town>,
    pub units: Units,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchCfg {
    pub engine: Engine,
    pub files: bool,
    pub show_pinned: bool,
    pub recent: bool,
    /// Every app below the pins in Start; without it the search still finds them.
    pub all_apps: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Alerts {
    pub do_not_disturb: bool,
    pub in_pill: bool,
    pub codes: bool,
    pub seconds: u32,
    pub agents: Agents,
    /// Screenshots wait in the pill for a moment, to be dragged somewhere.
    pub shots: bool,
    pub muted: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Games {
    pub step_aside: bool,
    pub exes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Feeds {
    pub github: String,
    pub calendars: Vec<String>,
    pub clipboard: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ai {
    /// Read what T3 Code knows.
    pub t3: bool,
    pub codex: bool,
    /// Files and https addresses with numbers of one's own.
    pub sources: Vec<String>,
    pub number: Number,
    pub count: Count,
    pub detail: Detail,
    pub warn: bool,
    /// By account. For the others see `usage::seats`.
    pub accounts: BTreeMap<String, Seat>,
}

impl Default for General {
    fn default() -> Self {
        Self {
            language: Lang::Auto,
            name: String::new(),
            size: Size::Normal,
            slider_percent: true,
            window_previews: true,
            layout_switcher: true,
            replace_taskbar: true,
            mini_bin: false,
            win_key: true,
            alt_tab: true,
            media_keys: true,
            clips_key: true,
            clock: Clock::Auto,
            week_starts_monday: true,
            welcomed: false,
            updates: true,
        }
    }
}
impl Default for Look {
    fn default() -> Self {
        Self {
            theme: Theme::Auto,
            glass: Glass::Live,
            tint: 0.62,
            accent: String::new(),
            font: String::new(),
            style: MotionStyle::Springy,
            island_motion: IslandMotion::Cursor,
            popup_motion: PopupMotion::Click,
            speed: MotionSpeed::Normal,
            accent_selection: false,
            accent_explorer: false,
            accent_console: false,
            minimal_explorer: false,
            transparent_explorer: false,
            explorer_transparency: 15,
            transparent_console: false,
            marquee: true,
            album_colour: true,
        }
    }
}
impl Bar {
    pub fn drop_row(&mut self, i: Island, edge: Edge, other: Option<Island>, after: bool) {
        if !self.order.contains(&i) || other.is_some_and(|o| o == i || !self.order.contains(&o) || self.edge_of(o) != edge) {
            return;
        }
        self.order.retain(|&x| x != i);
        let at = other.and_then(|o| self.order.iter().position(|&x| x == o)).map_or(0, |index| index + usize::from(after));
        self.order.insert(at, i);
        self.edges.insert(i, edge);
    }

    pub fn edge_of(&self, i: Island) -> Edge {
        self.edges.get(&i).copied().unwrap_or(self.edge)
    }

    pub fn occupied(&self, edge: Edge) -> bool {
        self.order.iter().any(|&i| self.edge_of(i) == edge)
    }

    /// A bar that can slide away always floats over the work area.
    pub fn reserves_space(&self) -> bool {
        self.hide == Hide::Never && self.reserve_space
    }

    /// Keep a hidden pill in its slot when two visible neighbours trade places.
    pub fn neighbour(&self, island: Island, earlier: bool) -> Option<Island> {
        let at = self.order.iter().position(|i| *i == island)?;
        let same = |i: &&Island| self.edge_of(**i) == self.edge_of(island) && self.align(**i) == self.align(island);
        if earlier {
            self.order[..at].iter().rev().find(same).copied()
        } else {
            self.order[at + 1..].iter().find(same).copied()
        }
    }

    pub fn move_island(&mut self, island: Island, earlier: bool) {
        if let Some(other) = self.neighbour(island, earlier) {
            let at = |i| self.order.iter().position(|x| *x == i).unwrap();
            let (a, b) = (at(island), at(other));
            self.order.swap(a, b);
        }
    }

    pub fn align(&self, i: Island) -> BarAlign {
        self.alignment.get(&i).copied().unwrap_or_default()
    }
}

impl Default for Bar {
    fn default() -> Self {
        use Island::*;
        Self {
            edge: Edge::Bottom,
            edges: BTreeMap::new(),
            start_align: StartAlign::Left,
            center_start: false,
            start_grid: StartGrid::Auto,
            grid_columns: 3,
            grid_rows: 3,
            pinned_tiles: false,
            rounded_tiles: true,
            tray_size: Size::Normal,
            wallpaper_auto: true,
            wallpaper_columns: 3,
            wallpaper_rows: 3,
            wallpaper_names: false,
            wallpaper_hover: true,
            wallpaper_sort: 0,
            wallpaper_favorites: vec![],
            wallpaper_recent: vec![],
            tray_auto: true,
            tray_columns: 4,
            tray_rows: 2,
            hidden_tiles: vec![],
            show_date: true,
            show_language: true,
            show_mic: true,
            separate_mic: false,
            show_cover: true,
            status_order: StatusGroup::ALL.to_vec(),
            alignment: BTreeMap::new(),
            order: vec![Disk, Memory, Cpu, Status, Apps, Ai, Wallpaper],
            all_screens: true,
            hide: Hide::Never,
            reserve_space: true,
            magnify: true,
            labels: true,
            pins: None,
            hidden_apps: vec![],
            icons: BTreeMap::new(),
            start_pins: None,
        }
    }
}
impl Default for Home {
    fn default() -> Self {
        Self { media: true, timer: true, stash: true, todo: true, notifications: true, calendar: true, focus_minutes: 25 }
    }
}
impl Default for WeatherCfg {
    fn default() -> Self {
        Self { town: None, units: Units::Celsius }
    }
}
impl Default for SearchCfg {
    fn default() -> Self {
        Self { engine: Engine::Google, files: true, show_pinned: true, recent: true, all_apps: true }
    }
}
impl Default for Alerts {
    fn default() -> Self {
        Self { do_not_disturb: false, in_pill: true, codes: true, seconds: 6, agents: Agents::Off, shots: true, muted: vec![] }
    }
}
impl Default for Games {
    fn default() -> Self {
        Self { step_aside: true, exes: vec![] }
    }
}
impl Default for Feeds {
    fn default() -> Self {
        Self { github: String::new(), calendars: vec![], clipboard: true }
    }
}

impl Default for Ai {
    fn default() -> Self {
        Self { t3: true, codex: true, sources: vec![], number: Number::Fullest, count: Count::Left, detail: Detail::Rings, warn: true, accounts: BTreeMap::new() }
    }
}
impl Ai {
    /// What to show for a limit of which this share, 0–1, is used.
    pub fn shown(&self, used: f32) -> f32 {
        match self.count {
            Count::Left => 1.0 - used,
            Count::Used => used,
        }
    }
}
impl Config {
    /// One bad value must not throw away the whole file, so each section is read on its own.
    pub fn parse(text: &str) -> Config {
        let Ok(t) = text.parse::<toml::Table>() else { return Config::default() };
        fn section<T: for<'a> Deserialize<'a> + Default + Serialize>(t: &toml::Table, k: &str) -> T {
            let Some(v) = t.get(k) else { return T::default() };
            if let Ok(x) = v.clone().try_into() {
                return x;
            }
            // Drop the keys that do not parse, keep the rest.
            let mut good = toml::Table::new();
            for (key, val) in v.as_table().into_iter().flatten() {
                let mut one = toml::Table::new();
                one.insert(key.clone(), val.clone());
                if toml::Value::Table(one).try_into::<T>().is_ok() {
                    good.insert(key.clone(), val.clone());
                }
            }
            toml::Value::Table(good).try_into().unwrap_or_default()
        }
        let mut c = Config {
            general: section(&t, "general"),
            look: section(&t, "look"),
            bar: section(&t, "bar"),
            home: section(&t, "home"),
            weather: section(&t, "weather"),
            search: section(&t, "search"),
            alerts: section(&t, "alerts"),
            games: section(&t, "games"),
            feeds: section(&t, "feeds"),
            ai: section(&t, "ai"),
        };
        c.repair();
        c
    }
    pub fn repair(&mut self) {
        self.bar.wallpaper_columns = self.bar.wallpaper_columns.clamp(2, 5);
        self.bar.wallpaper_rows = self.bar.wallpaper_rows.clamp(2, 5);
        self.bar.wallpaper_sort = self.bar.wallpaper_sort.min(3);
        if let Some(cols) = self.bar.start_grid.fixed(self.bar.grid_columns) {
            self.bar.grid_columns = cols;
            self.bar.start_grid = StartGrid::Manual;
        }
        self.bar.tray_columns = self.bar.tray_columns.clamp(1, 9);
        self.bar.tray_rows = self.bar.tray_rows.clamp(1, 9);
        self.bar.grid_columns = self.bar.grid_columns.clamp(1, 9);
        self.bar.grid_rows = self.bar.grid_rows.clamp(1, 9);
        let mut groups = Vec::new();
        if !self.bar.status_order.contains(&StatusGroup::Language) {
            if let Some(i) = self.bar.status_order.iter().position(|g| *g == StatusGroup::System) {
                self.bar.status_order.insert(i, StatusGroup::Language);
            }
        }
        if !self.bar.status_order.contains(&StatusGroup::Microphone) {
            if let Some(i) = self.bar.status_order.iter().position(|g| *g == StatusGroup::System) {
                self.bar.status_order.insert(i, StatusGroup::Microphone);
            }
        }
        for &group in self.bar.status_order.iter().chain(StatusGroup::ALL) {
            if !groups.contains(&group) {
                groups.push(group);
            }
        }
        self.bar.status_order = groups;
        let mut seen = std::collections::HashSet::new();
        self.bar.order.retain(|i| *i != Island::Pill && seen.insert(*i));
        self.bar.edges.remove(&Island::Pill);
        self.bar.alignment.remove(&Island::Pill);
        for (must, at) in [(Island::Status, 0), (Island::Apps, usize::MAX)] {
            if !self.bar.order.contains(&must) {
                self.bar.order.insert(at.min(self.bar.order.len()), must);
            }
        }
        if !matches!(self.look.explorer_transparency, 9 | 15 | 25) {
            self.look.explorer_transparency = 15;
        }
        self.look.tint = if self.look.tint.is_finite() { self.look.tint.clamp(0.3, 0.95) } else { 0.62 };
        if !self.look.accent.is_empty() && Color::parse(&self.look.accent).is_none() {
            self.look.accent.clear();
        }
        self.alerts.seconds = self.alerts.seconds.clamp(2, 60);
        self.home.focus_minutes = self.home.focus_minutes.clamp(1, 240);
    }
    pub fn load(path: &Path) -> Config {
        let Some(t) = crate::store::read(path) else { return Config::default() };
        if t.parse::<toml::Table>().is_err() {
            // A slip made by hand would otherwise be lost for good with the next change.
            let _ = std::fs::copy(path, path.with_extension("broken.toml"));
        }
        Config::parse(&t)
    }
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let text = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        crate::store::write_atomic(path, text.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn old_pill_settings_preserve_the_clock_position() {
        let mut old = Config::default();
        old.bar.order = vec![Island::Apps, Island::Pill, Island::Status];
        old.bar.edges.insert(Island::Status, Edge::Top);
        old.bar.alignment.insert(Island::Pill, BarAlign::Left);
        let saved = toml::to_string_pretty(&old).unwrap();
        let new = Config::parse(&saved);
        assert_eq!(new.bar.order, [Island::Apps, Island::Status]);
        assert_eq!(new.bar.edge_of(Island::Status), Edge::Top);
        assert!(!new.bar.alignment.contains_key(&Island::Pill));
        assert!(new.bar.show_date && new.bar.show_cover);
        assert!(new.bar.show_language && new.general.window_previews && new.general.layout_switcher);
    }

    #[test]
    fn start_uses_apps_bounds() {
        for (align, slot, x) in [(StartAlign::Left, 0, 100.0), (StartAlign::Center, 4, 160.0), (StartAlign::Right, 8, 220.0)] {
            assert_eq!(align.slot(8), slot);
            assert_eq!(align.menu_x(100.0, 580.0, 460.0), x);
            assert_eq!(align.slot(0), 0);
        }
    }

    use super::*;
    #[test]
    fn hidden_bars_ignore_the_saved_space_preference() {
        for reserve_space in [true, false] {
            let mut bar = Bar { reserve_space, ..Bar::default() };
            for hide in [Hide::Never, Hide::Covered, Hide::Always, Hide::Never] {
                bar.hide = hide;
                assert_eq!(bar.reserves_space(), reserve_space && hide == Hide::Never);
            }
        }
    }

    #[test]
    fn dragging_between_and_within_rows_preserves_alignment() {
        use Island::*;
        let mut b = Bar::default();
        b.order = vec![Status, Pill, Apps];
        b.alignment.insert(Pill, BarAlign::Right);
        b.drop_row(Pill, Edge::Top, None, false);
        b.drop_row(Apps, Edge::Top, Some(Pill), true);
        assert_eq!(b.order, [Pill, Apps, Status]);
        b.drop_row(Apps, Edge::Top, Some(Pill), false);
        assert_eq!(b.order, [Apps, Pill, Status]);
        assert_eq!(b.align(Pill), BarAlign::Right);
        assert_eq!(b.edge_of(Apps), Edge::Top);
        assert_eq!(b.edge_of(Status), Edge::Bottom);
    }

    #[test]
    fn order_skips_hidden_islands_and_other_groups() {
        use Island::*;
        let mut c = Config::default();
        let b = &mut c.bar;
        b.order = vec![Status, Apps, Tray];
        b.alignment.insert(Apps, BarAlign::Left);
        assert_eq!(b.neighbour(Status, true), None);
        b.move_island(Tray, true);
        assert_eq!(b.order, [Tray, Apps, Status]);
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
        c.bar.move_island(Tray, false);
        assert_eq!(c.bar.order, [Status, Apps, Tray]);
    }
    #[test]
    fn round_trip() {
        let mut c = Config::default();
        c.bar.edges.insert(Island::Apps, Edge::Top);
        c.bar.start_align = StartAlign::Right;
        c.bar.center_start = true;
        c.bar.start_grid = StartGrid::Manual;
        c.bar.grid_columns = 5;
        c.bar.grid_rows = 4;
        c.bar.pinned_tiles = true;
        c.bar.rounded_tiles = false;
        c.bar.tray_size = Size::Large;
        c.general.size = Size::Percent(107);
        c.general.slider_percent = false;
        c.look.island_motion = IslandMotion::Together;
        c.look.popup_motion = PopupMotion::Slide;
        c.general.layout_switcher = false;
        c.general.window_previews = false;
        c.bar.show_language = false;
        c.search.show_pinned = false;
        c.bar.status_order.reverse();
        c.bar.hidden_tiles = vec![QuickTile::Focus, QuickTile::Cast];
        c.bar.show_cover = false;
        c.bar.show_date = false;
        c.bar.order.push(Island::Tray);
        c.bar.alignment.insert(Island::Status, BarAlign::Right);
        c.bar.icons.insert("app".into(), "C:\\x.png".into());
        c.weather.town = Some(Town { name: "Łódź".into(), region: "PL".into(), lat: 51.7, lon: 19.4 });
        c.bar.pins = Some(vec!["a".into()]);
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
    }
    #[test]
    fn scale_and_groups_survive_legacy_settings() {
        let mut c = Config::parse("[general]\nsize = \"large\"");
        assert_eq!(c.general.size.percent(), 114);
        for p in 88..=130 {
            assert_eq!(Size::from_position(Size::Percent(p).position()).percent(), p);
        }
        c.bar.status_order = vec![StatusGroup::Clock, StatusGroup::Clock];
        c.repair();
        assert_eq!(c.bar.status_order, [StatusGroup::Clock, StatusGroup::Weather, StatusGroup::Language, StatusGroup::Microphone, StatusGroup::System, StatusGroup::Music]);
        use StatusGroup::*;
        c.bar.status_order = vec![Music, Clock, System, Weather];
        c.repair();
        assert_eq!(c.bar.status_order, [Music, Clock, Language, Microphone, System, Weather]);
        c.bar.status_order = vec![Language, Music, Clock, System, Weather];
        c.repair();
        assert_eq!(c.bar.status_order, [Language, Music, Clock, Microphone, System, Weather]);
    }
    #[test]
    fn one_bad_value_costs_one_value() {
        let c = Config::parse("[look]\ntint = \"lots\"\nglass = \"solid\"\n[general]\nname = \"Ola\"\nsize = \"gigantic\"\n[bar]\norder = [\"cpu\", \"cpu\"]\n");
        assert_eq!((c.look.glass, c.look.tint, c.general.name.as_str(), c.general.size), (Glass::Solid, 0.62, "Ola", Size::Normal));
        assert!(!c.bar.order.contains(&Island::Pill));
        for must in [Island::Apps, Island::Status] {
            assert_eq!(c.bar.order.iter().filter(|i| **i == must).count(), 1);
        }
        assert_eq!(Config::parse("not toml ["), Config::default());
    }
    #[test]
    fn limits_count_down_unless_told_otherwise() {
        let ai = |s: &str| Config::parse(s).ai;
        assert_eq!((ai("").shown(0.25), ai("[ai]\ncount = \"used\"\n").shown(0.25)), (0.75, 0.25));
    }
    #[test]
    fn a_broken_file_is_kept() {
        let p = std::env::temp_dir().join(format!("smooth-{}.toml", std::process::id()));
        std::fs::write(&p, "[look\ntint = 0.5").unwrap();
        assert_eq!(Config::load(&p), Config::default());
        let copy = p.with_extension("broken.toml");
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), "[look\ntint = 0.5");
        let _ = (std::fs::remove_file(p), std::fs::remove_file(copy));
    }
    #[test]
    fn values_are_clamped() {
        let c = Config::parse("[look]\ntint = 9.0\naccent = \"red\"\n[alerts]\nseconds = 0\n");
        assert_eq!((c.look.tint, c.look.accent.as_str(), c.alerts.seconds), (0.95, "", 2));
    }
}

#[test]
fn wallpaper_shared_preferences_roundtrip() {
    let mut cfg = Config::default();
    cfg.bar.wallpaper_auto = false;
    cfg.bar.wallpaper_rows = 4;
    cfg.bar.wallpaper_columns = 5;
    cfg.bar.wallpaper_names = true;
    cfg.bar.wallpaper_hover = false;
    cfg.bar.wallpaper_sort = 3;
    cfg.bar.wallpaper_favorites.push("demo".into());
    let mut loaded: Config = serde_json::from_value(serde_json::to_value(&cfg).unwrap()).unwrap();
    assert_eq!(cfg.bar, loaded.bar);
    loaded.bar.wallpaper_rows = 0;
    loaded.bar.wallpaper_columns = 999;
    loaded.repair();
    assert_eq!((loaded.bar.wallpaper_columns, loaded.bar.wallpaper_rows), (5, 2));
}
