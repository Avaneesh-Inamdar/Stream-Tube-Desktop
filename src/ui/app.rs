//! Application shell: routing, top bar, sidebar, overlays, keyboard shortcuts.
use super::pages::*;
use crate::i18n::{t, tf};
use super::*;
use crate::api::innertube;
use crate::api::{auth, types::{PlaylistItem, VideoItem}};
use crate::player::controller::{KeyboardFeedback, Player, new_tab_player, player, set_active_player, tab_players};
use crate::player::view::PlayerView;
use crate::store;
use gpui_kit::component::input::{Input, InputEvent, InputState};

// ───────────────────────── routes ─────────────────────────

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Route {
    Home,
    Explore(usize),
    Shorts(Option<String>),
    Subscriptions,
    Channels,
    History,
    Library,
    LocalPlaylist(i64),
    Playlist(String),
    Search(String),
    Channel(String),
    Watch { id: String, playlist: Option<String>, start: Option<f64> },
    Settings,
    Downloads,
}

impl Route {
    fn title(&self) -> String {
        match self {
            Route::Home => t("Home").into(),
            Route::Explore(i) => innertube::EXPLORE.get(*i).map(|e| t(e.0).to_string()).unwrap_or_default(),
            Route::Shorts(_) => "Shorts".into(),
            Route::Subscriptions => t("Subscriptions").into(),
            Route::Channels => t("Channels").into(),
            Route::History => t("History").into(),
            Route::Library => t("Playlists").into(),
            Route::LocalPlaylist(_) | Route::Playlist(_) => t("Playlist").into(),
            Route::Search(q) => q.clone(),
            Route::Channel(_) => t("Channel").into(),
            Route::Watch { .. } => t("Watch").into(),
            Route::Settings => t("Settings").into(),
            Route::Downloads => t("Downloads").into(),
        }
    }
}

#[derive(Clone, Copy, Default)]
pub struct UiState {
    pub fullscreen: bool,
    /// the Shorts page is showing
    pub shorts: bool,
    /// fullscreen layout inside the window, without OS fullscreen
    pub windowed: bool,
    pub sidebar_open: bool,
    pub content_width: Pixels,
    pub viewport: Size<Pixels>,
}
impl Global for UiState {}

const COLLAPSED_SIDEBAR_WIDTH: f32 = 88.0;

pub struct AppHandle(pub WeakEntity<AppView>);
impl Global for AppHandle {}

pub(crate) fn shortcut_key(key: &str) -> &str {
    // Match the US key positions when the platform reports Russian characters.
    match key {
        "ф" | "Ф" => "a",
        "и" | "И" => "b",
        "с" | "С" => "c",
        "в" | "В" => "d",
        "у" | "У" => "e",
        "а" | "А" => "f",
        "п" | "П" => "g",
        "р" | "Р" => "h",
        "ш" | "Ш" => "i",
        "о" | "О" => "j",
        "л" | "Л" => "k",
        "д" | "Д" => "l",
        "ь" | "Ь" => "m",
        "т" | "Т" => "n",
        "щ" | "Щ" => "o",
        "з" | "З" => "p",
        "й" | "Й" => "q",
        "к" | "К" => "r",
        "ы" | "Ы" => "s",
        "е" | "Е" => "t",
        "г" | "Г" => "u",
        "м" | "М" => "v",
        "ц" | "Ц" => "w",
        "ч" | "Ч" => "x",
        "н" | "Н" => "y",
        "я" | "Я" => "z",
        "б" => ",",
        "Б" => "<",
        "ю" => ".",
        "Ю" => ">",
        "э" => "'",
        "Э" => "\"",
        _ => key,
    }
}

#[cfg(test)]
mod shortcut_tests {
    use super::shortcut_key;

    #[::core::prelude::v1::test]
    fn accepts_russian_shortcut_keys() {
        assert_eq!(shortcut_key("л"), "k");
        assert_eq!(shortcut_key("Ш"), "i");
        assert_eq!(shortcut_key("е"), "t");
        assert_eq!(shortcut_key("б"), ",");
        assert_eq!(shortcut_key("Ю"), ">");
        assert_eq!(shortcut_key("э"), "'");
        assert_eq!(shortcut_key("left"), "left");
        assert_eq!(shortcut_key("m"), "m");
    }
}

/// The page a YouTube (or `streamtube:`) link opens, if it's one we understand.
pub fn route_from_link(arg: &str) -> Option<Route> {
    let arg = crate::links::normalize(arg);
    let search_arg = arg
        .contains("/results?")
        .then(|| arg.split(['?', '&']).find_map(|kv| kv.strip_prefix("search_query=")))
        .flatten()
        .map(|q| crate::api::http::urldecode(&q.replace('+', " ")))
        .filter(|q| !q.trim().is_empty());
    let param = |key: &str| {
        arg.split(['?', '&', '#']).skip(1).find_map(|kv| kv.strip_prefix(key).and_then(|v| v.strip_prefix('='))).map(str::to_string)
    };
    search_arg.map(Route::Search).or_else(|| {
        innertube::parse_youtube_url(&arg).map(|r| match r {
            // a shared position (t=90, t=1m30s) and the playlist it's played from
            innertube::ResolvedUrl::Video(id) => Route::Watch {
                id,
                playlist: param("list").filter(|l| !l.is_empty()),
                start: param("t").or_else(|| param("start")).and_then(|t| parse_link_time(&t)).filter(|t| *t > 0.0),
            },
            innertube::ResolvedUrl::Channel(id) => Route::Channel(id),
            innertube::ResolvedUrl::Playlist(id) => Route::Playlist(id),
        })
    })
}

/// "90", "90s", "1m30s" or "1h2m3s" in seconds.
fn parse_link_time(t: &str) -> Option<f64> {
    if let Ok(s) = t.trim_end_matches('s').parse::<f64>() {
        return Some(s);
    }
    let (mut total, mut num) = (0.0, String::new());
    for c in t.chars() {
        if c.is_ascii_digit() || c == '.' {
            num.push(c);
        } else {
            let n: f64 = num.parse().ok()?;
            num.clear();
            total += n * match c {
                'h' => 3600.0,
                'm' => 60.0,
                's' => 1.0,
                _ => return None,
            };
        }
    }
    (num.is_empty()).then_some(total)
}

const SESSION_TABS_KEY: &str = "session_tabs";

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
struct SavedTab {
    route: Route,
    #[serde(default)]
    pinned: bool,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    time: Option<f64>,
    #[serde(default)]
    paused: bool,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
struct SavedPlayback {
    id: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    channel_name: String,
    #[serde(default)]
    channel_id: Option<String>,
    #[serde(default)]
    is_short: bool,
    #[serde(default)]
    time: f64,
    #[serde(default)]
    paused: bool,
    #[serde(default)]
    owner_tab: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
struct SavedSession {
    tabs: Vec<SavedTab>,
    #[serde(default)]
    active_tab: usize,
    #[serde(default)]
    active_playback: Option<SavedPlayback>,
}

fn is_valid_route(route: &Route) -> bool {
    !matches!(route, Route::Channel(id) | Route::Playlist(id) | Route::Watch { id, .. } if id.is_empty())
}

fn media_route_video_id(route: &Route) -> Option<&str> {
    match route {
        Route::Watch { id, .. } if !id.is_empty() => Some(id.as_str()),
        Route::Shorts(Some(id)) if !id.is_empty() => Some(id.as_str()),
        _ => None,
    }
}

fn sanitize_saved_time(time: Option<f64>) -> Option<f64> {
    time.filter(|t| t.is_finite() && *t > 1.0)
}

fn normalize_saved_session(session: SavedSession, arg_route: Option<Route>) -> Option<SavedSession> {
    let mut index_map: Vec<Option<usize>> = vec![None; session.tabs.len()];
    let mut tabs = Vec::new();
    for (old_idx, mut tab) in session.tabs.into_iter().enumerate() {
        if !is_valid_route(&tab.route) {
            continue;
        }
        tab.time = sanitize_saved_time(tab.time);
        if tabs.len() >= MAX_TABS {
            break;
        }
        index_map[old_idx] = Some(tabs.len());
        tabs.push(tab);
    }
    if tabs.is_empty() {
        return None;
    }
    let mut active_tab = index_map
        .get(session.active_tab)
        .copied()
        .flatten()
        .unwrap_or_else(|| session.active_tab.min(tabs.len() - 1));
    let mut active_playback = session.active_playback.and_then(|mut pb| {
        if pb.id.is_empty() {
            return None;
        }
        pb.time = if pb.time.is_finite() && pb.time > 0.0 { pb.time } else { 0.0 };
        pb.owner_tab = pb.owner_tab.and_then(|old| index_map.get(old).copied().flatten());
        Some(pb)
    });
    if let Some(route) = arg_route.filter(is_valid_route) {
        if tabs.len() >= MAX_TABS {
            let drop_idx = tabs
                .iter()
                .rposition(|t| !t.pinned)
                .unwrap_or(tabs.len() - 1);
            tabs.remove(drop_idx);
            if drop_idx < active_tab {
                active_tab -= 1;
            } else if active_tab >= tabs.len() {
                active_tab = tabs.len().saturating_sub(1);
            }
        }
        let at = (active_tab + 1).min(tabs.len());
        tabs.insert(
            at,
            SavedTab {
                route,
                pinned: false,
                title: None,
                time: None,
                paused: false,
            },
        );
        active_tab = at;
        active_playback = None;
    }
    Some(SavedSession { tabs, active_tab, active_playback })
}

#[cfg(test)]
mod link_tests {
    use super::{
        MAX_TABS, Route, SavedPlayback, SavedSession, SavedTab, normalize_saved_session,
        owner_tab_matches_target, parse_link_time, route_from_link,
    };

    #[test]
    fn links_keep_time_and_playlist() {
        let r = route_from_link("streamtube://open?url=https%3A%2F%2Fwww.youtube.com%2Fwatch%3Fv%3DdQw4w9WgXcQ%26t%3D1m30s%26list%3DPL123");
        assert!(matches!(r, Some(Route::Watch { ref id, playlist: Some(ref l), start: Some(s) }) if id == "dQw4w9WgXcQ" && l == "PL123" && s == 90.0), "{r:?}");
        let r = route_from_link("https://youtu.be/dQw4w9WgXcQ?t=42");
        assert!(matches!(r, Some(Route::Watch { start: Some(s), playlist: None, .. }) if s == 42.0), "{r:?}");
        let r = route_from_link("https://www.youtube.com/watch?v=dQw4w9WgXcQ");
        assert!(matches!(r, Some(Route::Watch { start: None, playlist: None, .. })), "{r:?}");
        assert_eq!(parse_link_time("1h2m3s"), Some(3723.0));
        assert_eq!(parse_link_time("abc"), None);
    }

    #[test]
    fn owner_tab_reuse_requires_compatible_playlist() {
        let standalone = Route::Watch { id: "vidA".into(), playlist: None, start: None };
        let list_p = Route::Watch { id: "vidA".into(), playlist: Some("PL_P".into()), start: None };
        let list_q = Route::Watch { id: "vidA".into(), playlist: Some("PL_Q".into()), start: None };
        let other = Route::Watch { id: "vidB".into(), playlist: Some("PL_P".into()), start: None };
        let shorts = Route::Shorts(Some("vidA".into()));

        assert!(owner_tab_matches_target(&standalone, &standalone));
        assert!(owner_tab_matches_target(&list_p, &list_p));
        // Expanding mini player (playlist: None) reuses the active playlist owner tab
        assert!(owner_tab_matches_target(&list_p, &standalone));
        // Opening a link with list=P must not reuse a standalone or different-playlist tab
        assert!(!owner_tab_matches_target(&standalone, &list_p));
        assert!(!owner_tab_matches_target(&list_q, &list_p));
        assert!(!owner_tab_matches_target(&list_p, &other));
        // Shorts and Watch must not reuse each other
        assert!(owner_tab_matches_target(&shorts, &Route::Shorts(None)));
        assert!(!owner_tab_matches_target(&shorts, &standalone));
        assert!(!owner_tab_matches_target(&standalone, &shorts));
    }

    #[test]
    fn session_restore_preserves_tabs_active_tab_and_playback_state() {
        let session = SavedSession {
            tabs: vec![
                SavedTab {
                    route: Route::Watch { id: String::new(), playlist: None, start: None },
                    pinned: false,
                    title: None,
                    time: Some(20.0),
                    paused: true,
                },
                SavedTab {
                    route: Route::Watch { id: "vid1".into(), playlist: None, start: None },
                    pinned: true,
                    title: Some("First video".into()),
                    time: Some(42.5),
                    paused: true,
                },
                SavedTab {
                    route: Route::Shorts(Some("sh1".into())),
                    pinned: false,
                    title: Some("Short clip".into()),
                    time: Some(f64::NAN),
                    paused: false,
                },
            ],
            active_tab: 2,
            active_playback: Some(SavedPlayback {
                id: "vid1".into(),
                title: "First video".into(),
                channel_name: "Chan".into(),
                channel_id: None,
                is_short: false,
                time: 42.5,
                paused: true,
                owner_tab: Some(1),
            }),
        };
        let restored = normalize_saved_session(session, None).expect("valid session");
        assert_eq!(restored.tabs.len(), 2);
        assert_eq!(restored.active_tab, 1);
        assert_eq!(restored.tabs[0].title.as_deref(), Some("First video"));
        assert!(restored.tabs[0].pinned);
        assert_eq!(restored.tabs[0].time, Some(42.5));
        assert!(restored.tabs[0].paused);
        assert_eq!(restored.tabs[1].time, None);
        let pb = restored.active_playback.expect("playback kept");
        assert_eq!(pb.owner_tab, Some(0));
        assert!(pb.paused);
    }

    #[test]
    fn session_restore_with_cli_link_keeps_tabs_and_respects_max_tabs() {
        let tabs = (0..MAX_TABS)
            .map(|i| SavedTab {
                route: Route::Watch { id: format!("v{i}"), playlist: None, start: None },
                pinned: i == 0,
                title: Some(format!("Video {i}")),
                time: Some(10.0),
                paused: true,
            })
            .collect();
        let session = SavedSession {
            tabs,
            active_tab: 1,
            active_playback: Some(SavedPlayback {
                id: "v1".into(),
                title: "Video 1".into(),
                channel_name: String::new(),
                channel_id: None,
                is_short: false,
                time: 10.0,
                paused: false,
                owner_tab: Some(1),
            }),
        };
        let cli = Route::Watch { id: "cli_vid".into(), playlist: None, start: Some(90.0) };
        let restored = normalize_saved_session(session, Some(cli.clone())).expect("restored");
        assert_eq!(restored.tabs.len(), MAX_TABS);
        assert_eq!(restored.tabs[restored.active_tab].route, cli);
        assert!(!restored.tabs[restored.active_tab].paused);
        assert!(restored.tabs[0].pinned);
        assert!(restored.active_playback.is_none());
    }
}

#[derive(Clone)]
pub struct PendingPlaylistQueue {
    pub videos: Vec<crate::api::types::VideoItem>,
    pub start_idx: usize,
    pub continuation: Option<String>,
    pub authed: bool,
    pub shuffle: bool,
}

fn owner_tab_matches_target(owner_route: &Route, target_route: &Route) -> bool {
    match (owner_route, target_route) {
        (Route::Watch { id: oid, playlist: opl, .. }, Route::Watch { id, playlist, .. }) => {
            oid == id && (playlist.is_none() || opl == playlist)
        }
        (Route::Shorts(_), Route::Shorts(_)) => true,
        _ => false,
    }
}

pub fn navigate(route: Route, window: &mut Window, cx: &mut App) {
    // Ctrl+click (Cmd+click) on any card or link opens it in a new tab, like a browser
    if window.modifiers().secondary(cx) {
        open_in_new_tab(route, false, window, cx);
        return;
    }
    if let Some(app) = cx.try_global::<AppHandle>().and_then(|h| h.0.upgrade()) {
        app.update(cx, |a, cx| a.go(route, window, cx));
    }
}

/// Opens a page in a new tab, in the background unless `switch` is set.
pub fn open_in_new_tab(route: Route, switch: bool, window: &mut Window, cx: &mut App) {
    if let Some(app) = cx.try_global::<AppHandle>().and_then(|h| h.0.upgrade()) {
        app.update(cx, |a, cx| a.new_tab(route, switch, window, cx));
    }
}

pub fn save_session(cx: &App) {
    if let Some(app) = cx.try_global::<AppHandle>().and_then(|h| h.0.upgrade()) {
        app.read(cx).save_session(cx);
    }
}

pub fn remember_video_title(id: &str, title: &str, cx: &mut App) {
    if id.is_empty() || title.is_empty() {
        return;
    }
    if let Some(app) = cx.try_global::<AppHandle>().and_then(|h| h.0.upgrade()) {
        app.update(cx, |a, cx| a.set_video_title(id, title, cx));
    }
}

pub fn remember_channel_title(id: &str, name: &str, cx: &mut App) {
    if id.is_empty() || name.is_empty() {
        return;
    }
    if let Some(app) = cx.try_global::<AppHandle>().and_then(|h| h.0.upgrade()) {
        app.update(cx, |a, cx| a.set_channel_title(id, name, cx));
    }
}

/// Opens a watch route from a playlist page, installing its queue on the
/// destination tab's player (or deferring it when opened in a background tab).
pub fn open_playlist_watch(route: Route, queue: PendingPlaylistQueue, window: &mut Window, cx: &mut App) {
    let in_background = window.modifiers().secondary(cx);
    if let Some(app) = cx.try_global::<AppHandle>().and_then(|h| h.0.upgrade()) {
        app.update(cx, |a, cx| {
            if in_background {
                a.new_tab_with_queue(route, false, Some(queue), window, cx);
            } else {
                a.go_with_queue(route, Some(queue), window, cx);
            }
        });
    }
}

pub fn go_back(window: &mut Window, cx: &mut App) {
    if let Some(app) = cx.try_global::<AppHandle>().and_then(|h| h.0.upgrade()) {
        app.update(cx, |a, cx| a.back(window, cx));
    }
}

/// Leaves the watch page while keeping playback (mini player).
pub fn go_back_keep_playing(window: &mut Window, cx: &mut App) {
    exit_fullscreen(window, cx);
    if let Some(app) = cx.try_global::<AppHandle>().and_then(|h| h.0.upgrade()) {
        app.update(cx, |a, cx| {
            // skip earlier watch pages (videos picked from "Up next"): going back to one
            // would load that video instead of keeping this one in the mini player (#321)
            while matches!(a.history.last(), Some((Route::Watch { .. } | Route::Shorts(_), _))) {
                a.history.pop();
            }
            if a.history.is_empty() {
                a.go(Route::Home, window, cx);
            } else {
                a.back(window, cx);
            }
        });
    }
}

pub fn toggle_fullscreen(window: &mut Window, cx: &mut App) {
    window.toggle_fullscreen();
    let ui = cx.global_mut::<UiState>();
    if ui.windowed {
        // windowed fullscreen -> real fullscreen, the layout stays the same
        ui.windowed = false;
    } else {
        ui.fullscreen = !ui.fullscreen;
    }
    cx.refresh_windows();
}

pub fn toggle_theater_mode(cx: &mut App) {
    store::update_settings(|settings| settings.theater_mode = !settings.theater_mode);
    cx.refresh_windows();
}

/// The player fills the whole window (no top bar, sidebar or page) without going
/// to OS fullscreen, like the "Windowed FullScreen" browser extension.
pub fn toggle_windowed_fullscreen(window: &mut Window, cx: &mut App) {
    let ui = cx.global_mut::<UiState>();
    if ui.windowed {
        ui.windowed = false;
        ui.fullscreen = false;
    } else if ui.fullscreen {
        // real fullscreen -> windowed fullscreen
        window.toggle_fullscreen();
        ui.windowed = true;
    } else {
        ui.fullscreen = true;
        ui.windowed = true;
    }
    cx.refresh_windows();
}

/// Leaves either kind of fullscreen.
pub fn exit_fullscreen(window: &mut Window, cx: &mut App) {
    let ui = cx.global_mut::<UiState>();
    if ui.windowed {
        ui.windowed = false;
        ui.fullscreen = false;
        cx.refresh_windows();
    } else if ui.fullscreen {
        toggle_fullscreen(window, cx);
    }
}

/// Called by the player when the queue advances so the watch page follows.
pub fn sync_watch_route(id: String, cx: &mut App) {
    if let Some(app) = cx.try_global::<AppHandle>().and_then(|h| h.0.upgrade()) {
        app.update(cx, |a, cx| {
            if let Route::Watch { .. } = a.route {
                a.pending_watch_sync = Some(id);
                cx.notify();
            }
        });
    }
}

pub fn sync_shorts_route(page: EntityId, id: String, cx: &mut App) {
    if id.is_empty() {
        return;
    }
    if let Some(app) = cx.try_global::<AppHandle>().and_then(|h| h.0.upgrade()) {
        app.update(cx, |a, cx| a.update_shorts_route(page, id, cx));
    }
}

pub fn is_current_page(page: EntityId, cx: &App) -> bool {
    cx.try_global::<AppHandle>().and_then(|h| h.0.upgrade()).is_some_and(|app| app.read(cx).page.entity_id() == page)
}

pub fn has_autoplay_next(cx: &App) -> bool {
    player(cx).read(cx).autoplay_next.is_some()
}

pub fn play_next(window: &mut Window, cx: &mut App) {
    let p = player(cx);
    let (pos, len) = {
        let pl = p.read(cx);
        (pl.queue_pos, pl.queue.len())
    };
    if let Some(i) = pos.filter(|i| i + 1 < len) {
        p.update(cx, |p, cx| p.play_queue_index(i + 1, cx));
        return;
    }
    if let Some(v) = p.read(cx).autoplay_next.clone() {
        navigate(Route::Watch { id: v.id, playlist: None, start: None }, window, cx);
    }
}

/// The previous queue item, else the video watched before this one, else the
/// start of this one.
pub fn play_previous(window: &mut Window, cx: &mut App) {
    let p = player(cx);
    if let Some(i) = p.read(cx).queue_pos.filter(|i| *i > 0) {
        p.update(cx, |p, cx| p.play_queue_index(i - 1, cx));
        return;
    }
    match p.update(cx, |p, _| p.take_played_before()) {
        Some(v) => navigate(Route::Watch { id: v.id, playlist: None, start: None }, window, cx),
        None => p.update(cx, |p, cx| {
            p.seek_to(0.0);
            cx.notify();
        }),
    }
}

// ───────────────────────── menus & dialogs ─────────────────────────

#[derive(Clone)]
pub struct MenuItem {
    pub icon: &'static str,
    pub label: SharedString,
    pub action: Arc<dyn Fn(&mut Window, &mut App)>,
    /// an on/off item: the player menu shows a checkbox at the end of the row
    pub checked: Option<bool>,
    /// the player menu draws a divider line above this item
    pub divider: bool,
}

impl MenuItem {
    pub fn new(icon: &'static str, label: impl Into<SharedString>, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        Self { icon, label: label.into(), action: Arc::new(f), checked: None, divider: false }
    }

    pub fn checked(mut self, on: bool) -> Self {
        self.checked = Some(on);
        self
    }
}

#[derive(Clone)]
pub enum MenuContent {
    Items(Vec<MenuItem>),
    /// the video's right-click menu, drawn like youtube.com's player menu
    Player(Vec<MenuItem>),
    View(AnyView),
}

#[derive(Default)]
pub struct OpenMenu(pub Option<(Point<Pixels>, MenuContent)>);
impl Global for OpenMenu {}

pub fn open_menu(pos: Point<Pixels>, items: Vec<MenuItem>, _window: &mut Window, cx: &mut App) {
    cx.set_global(OpenMenu(Some((pos, MenuContent::Items(items)))));
    cx.refresh_windows();
}

/// Opens the video's right-click menu, styled like youtube.com's player menu.
pub fn open_player_menu(pos: Point<Pixels>, items: Vec<MenuItem>, _window: &mut Window, cx: &mut App) {
    cx.set_global(OpenMenu(Some((pos, MenuContent::Player(items)))));
    cx.refresh_windows();
}

pub enum Dialog {
    SignIn,
    /// signing in to youtube.com in a browser, so watches reach the account
    WebSignIn,
    SaveToPlaylist(VideoItem),
    TextPrompt { title: String, placeholder: String, on_submit: Arc<dyn Fn(String, &mut Window, &mut App)> },
    Confirm { title: String, body: String, confirm: String, on_confirm: Arc<dyn Fn(&mut Window, &mut App)> },
    /// a newer version is on GitHub
    Update,
}

/// State of the TV device-code sign-in shown in the sign-in dialog.
#[derive(Default)]
pub struct LoginFlow {
    code: Option<crate::api::auth::DeviceCode>,
    error: Option<String>,
    attempt: u64,
}

/// State of the browser sign-in dialog.
#[derive(Default)]
pub struct WebLoginFlow {
    error: Option<String>,
    browser: Option<String>,
    cancel: Option<Arc<std::sync::atomic::AtomicBool>>,
    channel_ready: Arc<std::sync::atomic::AtomicBool>,
    channel_confirmed: Arc<std::sync::atomic::AtomicBool>,
    attempt: u64,
}

pub fn open_web_sign_in(cx: &mut App) {
    if let Some(app) = cx.try_global::<AppHandle>().and_then(|h| h.0.upgrade()) {
        app.update(cx, |a, cx| a.start_web_sign_in(cx));
    }
}

/// Connects the browser session from a cookies.txt file the user picks.
pub fn import_web_cookies(cx: &mut App) {
    let rx = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt: Some("Use cookies".into()) });
    cx.spawn(async move |cx| {
        let Ok(Ok(Some(paths))) = rx.await else { return };
        let Some(path) = paths.into_iter().next() else { return };
        let res = blocking(move || crate::api::web::import_cookies_txt(&path)).await;
        let _ = cx.update(|cx| {
            if let Some(app) = cx.try_global::<AppHandle>().and_then(|h| h.0.upgrade()) {
                app.update(cx, |a, cx| {
                    if matches!(a.dialog, Some(Dialog::WebSignIn)) {
                        if let Some(c) = a.web_login.cancel.take() {
                            c.store(true, std::sync::atomic::Ordering::Relaxed);
                        }
                        a.dialog = None;
                    }
                    cx.notify();
                });
            }
            match res {
                Ok(name) => {
                    toast(cx, tf!("Connected as {0}. What you watch now shows in your YouTube history.", name));
                    super::history::refresh_current(cx, false);
                }
                Err(e) => toast(cx, crate::ui::friendly_error(&format!("{e:#}"))),
            }
            cx.refresh_windows();
        });
    })
    .detach();
}

pub fn disconnect_web(cx: &mut App) {
    crate::api::web::disconnect();
    super::history::refresh_current(cx, false);
    toast(cx, t("Browser sign-in disconnected"));
    cx.refresh_windows();
}

pub fn open_sign_in(_window: &mut Window, cx: &mut App) {
    if let Some(app) = cx.try_global::<AppHandle>().and_then(|h| h.0.upgrade()) {
        app.update(cx, |a, cx| a.start_sign_in(cx));
    }
}

pub fn sign_out(cx: &mut App) {
    crate::api::auth::sign_out();
    super::history::refresh_current(cx, false);
    toast(cx, t("Signed out"));
    if let Some(app) = cx.try_global::<AppHandle>().and_then(|h| h.0.upgrade()) {
        app.update(cx, |a, cx| {
            a.reload_page = true;
            cx.notify();
        });
    }
}

pub fn open_save_dialog(v: VideoItem, window: &mut Window, cx: &mut App) {
    open_dialog(Dialog::SaveToPlaylist(v), window, cx);
}

/// The signed-in account's Favorites playlist id, once its playlists have loaded.
pub fn account_favorites_id(cx: &App) -> Option<String> {
    let app = cx.try_global::<AppHandle>()?.0.upgrade()?;
    app.read(cx).yt_playlists.as_deref().and_then(account_favorites).map(|p| p.id.clone())
}

fn account_favorites(playlists: &[PlaylistItem]) -> Option<&PlaylistItem> {
    playlists.iter().find(|p| p.id.starts_with("FL")).or_else(|| {
        playlists.iter().find(|p| !p.id.is_empty() && !matches!(p.id.as_str(), "LL" | "WL") && p.title.trim().eq_ignore_ascii_case("Favorites"))
    })
}

struct FavoriteMembership {
    playlist: String,
    video: String,
    contains: Option<bool>,
    pending: bool,
    request: std::sync::Arc<()>,
}

#[cfg(test)]
mod favorite_playlist_tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn account_favorites_prefers_legacy_ids_and_excludes_built_in_lists() {
        let playlist = |id: &str, title: &str| PlaylistItem { id: id.into(), title: title.into(), ..Default::default() };
        let candidates = [playlist("LL", "Favorites"), playlist("PLcustom", "Favorites"), playlist("FLlegacy", "Избранное")];
        assert_eq!(account_favorites(&candidates).unwrap().id, "FLlegacy");
        assert_eq!(account_favorites(&candidates[..2]).unwrap().id, "PLcustom");
        assert!(account_favorites(&candidates[..1]).is_none());
    }
}

pub fn open_dialog(d: Dialog, window: &mut Window, cx: &mut App) {
    if let Some(app) = cx.try_global::<AppHandle>().and_then(|h| h.0.upgrade()) {
        app.update(cx, |a, cx| {
            a.dialog_input.update(cx, |i, cx| i.set_value("", window, cx));
            if let Dialog::TextPrompt { placeholder, .. } = &d {
                a.dialog_input.update(cx, |input, cx| input.set_placeholder(t(placeholder).to_string(), window, cx));
                let fh = a.dialog_input.read(cx).focus_handle(cx);
                window.focus(&fh, cx);
            }
            a.dialog = Some(d);
            cx.notify();
        });
    }
}

pub fn prompt_text(title: &str, placeholder: &str, window: &mut Window, cx: &mut App, f: impl Fn(String, &mut Window, &mut App) + 'static) {
    open_dialog(
        Dialog::TextPrompt { title: title.into(), placeholder: placeholder.into(), on_submit: Arc::new(f) },
        window,
        cx,
    );
}

pub fn confirm(title: &str, body: &str, confirm: &str, window: &mut Window, cx: &mut App, f: impl Fn(&mut Window, &mut App) + 'static) {
    open_dialog(
        Dialog::Confirm { title: title.into(), body: body.into(), confirm: confirm.into(), on_confirm: Arc::new(f) },
        window,
        cx,
    );
}

// ───────────────────────── AppView ─────────────────────────

/// A tab that isn't the one shown. The shown tab lives in AppView's own
/// route/page/history fields; switching swaps them with one of these.
#[derive(Clone)]
struct Tab {
    id: u64,
    route: Route,
    cached_title: Option<String>,
    /// built the first time the tab is shown, so a video opened in the
    /// background doesn't start playing on its own
    page: Option<AnyView>,
    history: Vec<(Route, AnyView)>,
    forward: Vec<(Route, AnyView)>,
    /// the queue and position of the video this tab was playing when it was
    /// left, so coming back resumes it with its queue (one player is shared)
    playback: Option<(String, Vec<crate::api::types::VideoItem>, Option<usize>, f64)>,
    pending_queue: Option<PendingPlaylistQueue>,
    start_paused: bool,
    pinned: bool,
    player: Option<Entity<Player>>,
    last_active: std::time::Instant,
}

impl Tab {
    fn new(id: u64, route: Route, pinned: bool) -> Self {
        Self {
            id, route, pinned,
            cached_title: None,
            page: None,
            history: Vec::new(),
            forward: Vec::new(),
            playback: None,
            pending_queue: None,
            start_paused: false,
            player: None,
            last_active: std::time::Instant::now(),
        }
    }
}

/// At most this many tabs; more would only hold pages nobody looks at.
const MAX_TABS: usize = 12;
const MAX_BACKGROUND_PLAYERS: usize = 5;

#[cfg(all(test, windows))]
mod tab_playback_smoke {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::time::Duration;

    async fn wait_for_playback(playback: &Entity<Player>, at: f64, cx: &mut AsyncApp) -> anyhow::Result<()> {
        for _ in 0..100 {
            let position = cx.update(|cx| playback.read(cx).time);
            if position > at { return Ok(()); }
            cx.background_executor().timer(Duration::from_millis(150)).await;
        }
        anyhow::bail!("The test video did not reach {at}s");
    }

    #[::core::prelude::v1::test]
    #[ignore = "starts native windows and plays public YouTube videos"]
    fn tabs_keep_playing_and_pip_stays_with_its_tab() {
        assert!(std::env::var_os("STREAMTUBE_DATA_DIR").is_some(), "use a dedicated test profile");
        crate::store::init();
        crate::store::update_settings(|s| {
            s.independent_tab_playback = true;
            s.start_page = "history".into();
            s.volume = 0.;
            s.sponsorblock = false;
            s.check_updates = false;
            s.default_quality = 360;
        });
        let result = Rc::new(RefCell::new(Err(anyhow::anyhow!("test did not finish"))));
        let finished = result.clone();
        gpui_kit::application().with_assets(crate::assets::Assets).run(move |cx| {
            gpui_kit::init(cx);
            crate::ui::apply_theme(None, cx);
            crate::player::preview::init(cx);
            crate::player::controller::init(cx);
            let (window, app) = gpui_kit::open_window(WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(point(px(-10000.), px(-10000.)), size(px(720.), px(480.))))),
                show: true, focus: false, ..Default::default()
            }, cx, |window, cx| cx.new(|cx| AppView::new(window, cx))).unwrap();
            let watch = |id: &str| Route::Watch { id: id.to_owned(), playlist: None, start: Some(0.) };
            window.update(cx, |_, w, cx| app.update(cx, |app, cx| app.go(watch("dQw4w9WgXcQ"), w, cx))).unwrap();
            let first = player(cx);
            cx.spawn(async move |cx| {
                let result = async {
                    wait_for_playback(&first, 0.5, cx).await?;
                    let (first_time, second) = cx.update(|cx| {
                        let first_time = first.read(cx).time;
                        window.update(cx, |_, w, cx| app.update(cx, |app, cx| app.new_tab(watch("9bZkp7q19f0"), true, w, cx))).unwrap();
                        (first_time, player(cx))
                    });
                    wait_for_playback(&second, 0.5, cx).await?;
                    wait_for_playback(&first, first_time + 0.5, cx).await?;
                    cx.update(|cx| anyhow::Result::<()>::Ok({
                        anyhow::ensure!(first != second, "tabs reused one player");
                        anyhow::ensure!(first.read(cx).mpv().and_then(|p| p.get_string("vid")).as_deref() == Some("no"), "background player still decodes video");
                        window.update(cx, |_, w, cx| app.update(cx, |app, cx| app.switch_tab(0, w, cx)))?;
                        crate::ui::pip::open(cx);
                        window.update(cx, |_, w, cx| app.update(cx, |app, cx| app.switch_tab(1, w, cx)))?;
                        anyhow::ensure!(crate::ui::pip::owner(cx).as_ref() == Some(&first), "PiP switched to the active tab");
                        window.update(cx, |_, w, cx| app.update(cx, |app, cx| {
                            for i in 0..MAX_BACKGROUND_PLAYERS {
                                let id = if i % 2 == 0 { "dQw4w9WgXcQ" } else { "9bZkp7q19f0" };
                                app.new_tab(watch(id), true, w, cx);
                            }
                        }))?;
                        let engines = tab_players(cx).iter().filter(|p| p.read(cx).has_engine()).count();
                        let expected = MAX_BACKGROUND_PLAYERS + 1;
                        anyhow::ensure!(engines == expected, "expected {expected} live players, got {engines}");
                        anyhow::ensure!(!second.read(cx).has_engine(), "old background player was not released");
                    }))?;
                    Ok(())
                }.await;
                let _ = cx.update(|cx| { *finished.borrow_mut() = result; cx.quit(); });
            }).detach();
        });
        result.borrow_mut().as_mut().unwrap();
    }
}

#[derive(Clone)]
struct SidebarData {
    key: u64,
    /// the protected lists only (Watch later, Favorites)
    playlists: Vec<store::LocalPlaylist>,
    subs: Vec<store::Subscription>,
}

// GPUI copies a cached view's hitboxes into frames that reuse it, but not its
// window-control regions. While a video plays only the player redraws and the
// cached `AppView` is reused, so the top bar's drag gaps and caption buttons
// dropped out of the frame: the window couldn't be moved until something
// redrew the page (#286). The top bar records where its regions are, and
// `Shell`, which renders every frame, adds them again over it.
thread_local! {
    static CONTROL_RECTS: std::cell::RefCell<(Vec<(WindowControlArea, Bounds<Pixels>)>, Vec<(WindowControlArea, Bounds<Pixels>)>)> =
        const { std::cell::RefCell::new((Vec::new(), Vec::new())) };
}

/// Fills its parent and records it as a window-control region for `Shell`.
fn control_rect(area: WindowControlArea) -> impl IntoElement {
    canvas(
        move |bounds, window, _| {
            let moved = CONTROL_RECTS.with(|r| {
                let mut r = r.borrow_mut();
                r.0.push((area, bounds));
                // `Shell` drew last frame's regions: draw again when they moved
                let i = r.0.len() - 1;
                r.1.get(i) != Some(&(area, bounds))
            });
            if moved {
                window.refresh();
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_full()
}

fn control_overlays() -> Vec<AnyElement> {
    if !cfg!(windows) {
        return Vec::new();
    }
    CONTROL_RECTS.with(|r| {
        let mut r = r.borrow_mut();
        r.1 = r.0.clone();
        r.1.iter()
            .enumerate()
            .map(|(i, (area, b))| {
                div()
                    .id(("win-area", i))
                    .absolute()
                    .left(b.origin.x)
                    .top(b.origin.y)
                    .w(b.size.width)
                    .h(b.size.height)
                    .window_control_area(*area)
                    .into_any_element()
            })
            .collect()
    })
}

/// The window's root. GPUI renders the root view on every frame it draws, and a
/// view that notifies dirties all views above it, so the players live here, beside
/// the (cached) `AppView` instead of inside it: a video frame re-renders this thin
/// view and the player, while the page, sidebar and top bar are reused as drawn.
pub struct Shell {
    app: Entity<AppView>,
}

impl Shell {
    pub fn new(app: Entity<AppView>) -> Self {
        Self { app }
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::display::mark_drawn();
        let rem = ui_rem_size();
        if (f32::from(window.rem_size()) - f32::from(rem)).abs() > 0.01 {
            window.set_rem_size(rem);
        }
        let a = self.app.read(cx);
        let music = super::music::state(cx);
        // music mode's "Now playing" shows the cover art unless the video is asked
        // for (fullscreen always shows the video)
        let has_slot = match a.route {
            Route::Watch { .. } => !music.on || music.video || cx.global::<UiState>().fullscreen,
            Route::Shorts(_) => true,
            _ => false,
        };
        let clip = cx.global::<crate::ui::slot::PageClip>().0.clone();
        let main = has_slot.then(|| crate::ui::pip::main_surface(&a.main_view, cx).clip(clip.clone()));
        // only over a thumbnail drawn on this page (the slot is cleared when a
        // preview stops or moves to another video)
        let preview = (crate::player::preview::showing(cx).is_some() && cx.global::<crate::player::preview::PreviewSlot>().0.get().is_some()).then(|| {
            let slot = cx.global::<crate::player::preview::PreviewSlot>().0.clone();
            crate::ui::slot::SlotFollower::with_slot(slot, AnyView::from(a.preview_view.clone())).clip(clip.clone())
        });
        // the same conditions as `AppView::render_mini_player` (fullscreen is a watch page)
        // in music mode the bar along the bottom takes the mini player's place
        let mini = (!has_slot && !music.on && AppView::mini_video(player(cx).read(cx)).is_some()).then(|| {
            let slot = cx.global::<crate::ui::slot::MiniSlot>().0.clone();
            crate::ui::slot::SlotFollower::with_slot(slot, a.mini_view.clone())
        });
        div()
            .image_cache(a.images.clone())
            .size_full()
            .relative()
            .child(AnyView::from(self.app.clone()).cached(StyleRefinement::default().size_full()))
            .children(control_overlays())
            .children(main)
            .children(preview)
            .children(mini)
    }
}

pub struct AppView {
    /// every tab in order; the entry at `active_tab` is a placeholder for the
    /// tab shown through the fields below
    tabs: Vec<Tab>,
    active_tab: usize,
    next_tab_id: u64,
    independent_tab_playback: bool,
    pub route: Route,
    /// space is down: released quickly it toggles pause, held it plays at 2x
    space_down: bool,
    page: AnyView,
    pub history: Vec<(Route, AnyView)>,
    forward: Vec<(Route, AnyView)>,
    search: Entity<InputState>,
    suggestions: Vec<String>,
    history_suggestions: Vec<String>,
    show_suggestions: bool,
    suggestion_serial: u64,
    sel_suggestion: Option<usize>,
    mini_view: Entity<PlayerView>,
    /// The player bar in music mode
    music_bar: Entity<super::music::MusicBar>,
    /// Mini player placement: distance from the window's right and bottom edges, and width
    mini_geom: (f32, f32, f32),
    mini_drag: Option<MiniDrag>,
    /// the last press on the mini player's title moved it (so its click doesn't open the video)
    mini_dragged: bool,
    main_view: Entity<PlayerView>,
    player_observer: Subscription,
    preview_view: Entity<crate::player::preview::PreviewView>,
    /// bounded cache for every thumbnail and avatar in this window
    images: Entity<crate::ui::image_cache::LruImageCache>,
    /// the playing video as the shell shows it (mini player title), so the shell
    /// re-renders only when that changes, never for a video frame
    shown_video: Option<(String, String, String)>,
    /// sidebar lists read from the database, refreshed when `store::generation` moves
    sidebar_cache: Option<SidebarData>,
    video_titles: std::collections::HashMap<String, String>,
    channel_titles: std::collections::HashMap<String, String>,
    shown_window_title: String,
    last_bounds_save: std::time::Instant,
    dialog: Option<Dialog>,
    /// the signed-in account's playlists for the Save dialog (None while loading)
    yt_playlists: Option<Vec<PlaylistItem>>,
    yt_playlist_session: Option<std::sync::Arc<()>>,
    favorite_membership: Option<FavoriteMembership>,
    /// account playlists a video was saved to or removed from in the Save dialog,
    /// by (playlist, video): (saved, request pending)
    yt_saved: std::collections::HashMap<(String, String), (bool, bool)>,
    dialog_input: Entity<InputState>,
    focus: FocusHandle,
    pending_watch_sync: Option<String>,
    login: LoginFlow,
    web_login: WebLoginFlow,
    reload_page: bool,
    /// slide-over sidebar on the watch page
    drawer_open: bool,
    /// sidebar subscriptions list: all channels instead of the first few
    subs_expanded: bool,
    /// downloads dropdown under the topbar button
    dl_panel: bool,
    _subs: Vec<Subscription>,
    had_mini_video: bool,
}

impl AppView {
    fn mini_video(player: &Player) -> Option<&VideoItem> {
        player.video.as_ref().filter(|_| !player.eof)
    }

    fn observe_current_player(player: &Entity<Player>, cx: &mut Context<Self>) -> Subscription {
        cx.observe(player, |this: &mut Self, player, cx| {
            let (has_mini_video, playing_title) = {
                let p = player.read(cx);
                let title = p
                    .video
                    .as_ref()
                    .filter(|v| !v.id.is_empty() && !v.title.is_empty())
                    .map(|v| (v.id.clone(), v.title.clone()));
                (Self::mini_video(p).is_some(), title)
            };
            let mut notify = false;
            if has_mini_video != this.had_mini_video {
                this.had_mini_video = has_mini_video;
                if !has_mini_video && this.mini_drag.is_some() {
                    this.end_mini_drag(cx);
                    this.mini_dragged = false;
                } else {
                    notify = true;
                }
            }
            if let Some((id, title)) = playing_title {
                if this.cache_video_title(&id, &title) {
                    notify = true;
                }
            }
            if notify {
                cx.notify();
            }
        })
    }

    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        crate::idle_inhibit::set_main_window(cx, window);
        cx.set_global(AppHandle(cx.entity().downgrade()));
        cx.set_global(UiState { sidebar_open: true, ..Default::default() });
        cx.set_global(OpenMenu::default());
        crate::downloads::load_history(cx);
        cx.set_global(crate::ui::cards::Watched(store::progress_map()));
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(t("Search or paste a YouTube link")));
        let dialog_input = cx.new(|cx| InputState::new(window, cx));
        let mut subs = Vec::new();
        subs.push(cx.subscribe_in(&search, window, |this: &mut Self, state, ev: &InputEvent, window, cx| match ev {
            InputEvent::PressEnter { .. } => {
                let q = if let Some(i) = this.sel_suggestion {
                    this.all_suggestions().get(i).cloned().unwrap_or_default()
                } else {
                    state.read(cx).value().to_string()
                };
                this.submit_search(q, window, cx);
            }
            InputEvent::Change => {
                this.sel_suggestion = None;
                let q = state.read(cx).value().to_string();
                this.update_suggestions(q, cx);
            }
            InputEvent::Focus => {
                this.show_suggestions = true;
                let q = state.read(cx).value().to_string();
                this.update_suggestions(q, cx);
            }
            InputEvent::Blur => {
                // delay so clicks on suggestions register
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(std::time::Duration::from_millis(200)).await;
                    let _ = this.update(cx, |a, cx| {
                        a.show_suggestions = false;
                        cx.notify();
                    });
                })
                .detach();
            }
        }));
        subs.push(cx.subscribe_in(&dialog_input, window, |this: &mut Self, state, ev: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = ev {
                let v = state.read(cx).value().to_string();
                if let Some(Dialog::TextPrompt { on_submit, .. }) = this.dialog.take() {
                    if !v.trim().is_empty() {
                        on_submit(v.trim().to_string(), window, cx);
                    }
                }
                cx.notify();
            }
        }));
        let p = player(cx);
        // Only re-render the shell when the mini player's video changes; the player
        // views are drawn outside it (see `Shell`) and re-render themselves per frame.
        let player_observer = Self::observe_current_player(&p, cx);
        // The shell is a cached view: it re-renders when it or a view inside it notifies,
        // and when one of the globals it draws from changes.
        subs.push(cx.observe_global::<Pal>(|_, cx| cx.notify()));
        subs.push(cx.observe_global::<UiState>(|_, cx| cx.notify()));
        subs.push(cx.observe_global::<OpenMenu>(|_, cx| cx.notify()));
        subs.push(cx.observe_global::<Toasts>(|_, cx| cx.notify()));
        subs.push(cx.observe_global::<crate::downloads::Downloads>(|_, cx| cx.notify()));
        subs.push(cx.observe_global::<crate::updater::Updates>(|_, cx| cx.notify()));
        subs.push(cx.observe_global::<crate::ui::pip::PipWindow>(|_, cx| cx.notify()));
        subs.push(cx.observe_window_bounds(window, |this: &mut Self, window, cx| {
            // persist placement at most twice a second while the user drags/resizes
            if this.last_bounds_save.elapsed() > std::time::Duration::from_millis(500) {
                this.last_bounds_save = std::time::Instant::now();
                crate::save_window_bounds(window, cx);
            }
        }));
        // "Background play" off: pause when the window is minimized, resume when restored
        // a hold-for-2x can't outlive the window losing focus (the key/button release goes elsewhere)
        subs.push(cx.observe_window_activation(window, |this: &mut Self, window, cx| {
            if window.is_window_active() {
                super::history::refresh_current(cx, false);
            } else {
                this.space_down = false;
                player(cx).update(cx, |p, cx| {
                    p.end_boost();
                    cx.notify();
                });
            }
        }));
        subs.push(window.observe_window_visibility({
            let paused_by_us = std::rc::Rc::new(std::cell::RefCell::new(Vec::<WeakEntity<Player>>::new()));
            move |vis, window, cx| {
                // minimized or in the tray, nobody sees the video: stop decoding it (audio
                // and a picture-in-picture window go on). Only when Windows says minimized:
                // elsewhere "not visible" can also mean covered by another window.
                let hidden = cfg!(windows) && !vis.is_visible() && window_minimized(window);
                for player in tab_players(cx) {
                    player.update(cx, |p, cx| p.set_window_hidden(hidden, cx));
                }
                if !vis.is_visible() {
                    if store::settings_snapshot().background_play || !window_minimized(window) {
                        return;
                    }
                    let pip = crate::ui::pip::owner(cx);
                    for player in tab_players(cx) {
                        let playback = player.read(cx);
                        if pip.as_ref() == Some(&player) || playback.paused || playback.video.is_none() { continue; }
                        player.update(cx, |p, cx| p.set_paused(true, cx));
                        paused_by_us.borrow_mut().push(player.downgrade());
                    }
                } else {
                    let paused = std::mem::take(&mut *paused_by_us.borrow_mut());
                    for player in paused.into_iter().filter_map(|player| player.upgrade()) {
                        player.update(cx, |p, cx| {
                            if p.video.is_some() { p.set_paused(false, cx); }
                        });
                    }
                }
            }
        }));
        subs.push(cx.observe_window_appearance(window, |_, window, cx| {
            if store::settings_snapshot().theme == "system" {
                apply_theme(Some(window), cx);
            }
        }));
        window.on_window_should_close(cx, |window, cx| {
            crate::save_window_bounds(window, cx);
            save_session(cx);
            if hide_to_tray(window) {
                return false;
            }
            true
        });
        let mini_view = cx.new(|cx| PlayerView::new(p.clone(), true, cx));
        super::music::init(cx);
        let music_bar = cx.new(super::music::MusicBar::new);
        subs.push(cx.observe_global::<super::music::MusicMode>(|_, cx| cx.notify()));
        let main_view = cx.new(|cx| PlayerView::new(p.clone(), false, cx));
        let preview_view = cx.new(crate::player::preview::PreviewView::new);
        let images = crate::ui::image_cache::init(cx);
        // re-render (to add or drop the preview layer) only when a preview starts or ends
        subs.push(cx.subscribe(&crate::player::preview::preview(cx), |this, _, event, cx| {
            if matches!(event, crate::player::preview::PreviewEvent::TargetChanged) {
                // Repaint the cached page once so the hovered thumbnail records its bounds.
                App::notify(cx, this.page.entity_id());
            }
            cx.notify();
        }));
        cx.set_global(crate::ui::slot::PlayerSlot::default());
        cx.set_global(crate::ui::slot::MiniSlot::default());
        cx.set_global(crate::ui::slot::PageClip::default());
        // a YouTube link passed on the command line opens directly
        let arg_route = route_from_link(&std::env::args().nth(1).unwrap_or_default());
        let independent_tab_playback = store::settings_snapshot().independent_tab_playback;
        let mut video_titles = std::collections::HashMap::new();
        let mut channel_titles = std::collections::HashMap::new();
        let mut tabs: Vec<Tab> = Vec::new();
        let mut next_tab_id = 1u64;
        let mut had_mini_video = false;
        let saved_session = store::kv_get(SESSION_TABS_KEY)
            .and_then(|s| serde_json::from_str::<SavedSession>(&s).ok())
            .and_then(|s| normalize_saved_session(s, arg_route.clone()));
        let (active_tab, start, page) = if let Some(session) = saved_session {
            if let Some(pb) = &session.active_playback {
                if !pb.id.is_empty() && !pb.title.is_empty() {
                    video_titles.insert(pb.id.clone(), pb.title.clone());
                }
            }
            for saved in &session.tabs {
                let mut tab = Tab::new(next_tab_id, saved.route.clone(), saved.pinned);
                next_tab_id += 1;
                if let Some(title) = saved.title.clone().filter(|t| !t.is_empty()) {
                    match &saved.route {
                        Route::Watch { id, .. } | Route::Shorts(Some(id)) => {
                            video_titles.insert(id.clone(), title.clone());
                        }
                        Route::Channel(id) => {
                            channel_titles.insert(id.clone(), title.clone());
                        }
                        _ => {}
                    }
                    tab.cached_title = Some(title);
                }
                if let (Some(vid), Some(t)) = (media_route_video_id(&saved.route), saved.time) {
                    tab.playback = Some((vid.to_string(), Vec::new(), None, t));
                }
                tab.start_paused = saved.paused;
                tabs.push(tab);
            }
            let active_tab = session.active_tab;
            let start = tabs[active_tab].route.clone();
            crate::perf::mark("app shell");
            let page = if Self::is_media_route(&start) {
                tabs[active_tab].player = Some(p.clone());
                tabs[active_tab].start_paused = false;
                let matching_pb = session.active_playback.as_ref().filter(|pb| {
                    pb.owner_tab == Some(active_tab) || media_route_video_id(&start) == Some(pb.id.as_str())
                });
                let start_paused = matching_pb
                    .map(|pb| pb.paused)
                    .unwrap_or(session.tabs[active_tab].paused);
                let resume_time = matching_pb
                    .and_then(|pb| (pb.time > 1.0).then_some(pb.time))
                    .or(session.tabs[active_tab].time);
                build_page_with_pause(&start, resume_time, start_paused, window, cx)
            } else {
                let page = build_page(&start, window, cx);
                if let Some(pb) = session.active_playback {
                    let owner = pb
                        .owner_tab
                        .filter(|&i| i < tabs.len() && (!independent_tab_playback || i == active_tab))
                        .unwrap_or(active_tab);
                    tabs[owner].player = Some(p.clone());
                    tabs[owner].start_paused = false;
                    let video = crate::api::types::VideoItem {
                        id: pb.id.clone(),
                        title: pb.title.clone(),
                        channel_name: pb.channel_name.clone(),
                        channel_id: pb.channel_id.clone(),
                        thumbnail: crate::api::innertube::default_thumb(&pb.id),
                        is_short: pb.is_short,
                        ..Default::default()
                    };
                    let start_t = (pb.time > 1.0).then_some(pb.time);
                    p.update(cx, |pl, cx| {
                        if pb.paused {
                            pl.play_paused(video, start_t, cx);
                        } else {
                            pl.play(video, start_t, cx);
                        }
                    });
                    had_mini_video = Self::mini_video(p.read(cx)).is_some();
                } else if independent_tab_playback {
                    tabs[active_tab].player = Some(p.clone());
                }
                page
            };
            (active_tab, start, page)
        } else {
            let start = arg_route.unwrap_or_else(|| match store::settings_snapshot().start_page.as_str() {
                "subscriptions" => Route::Subscriptions,
                "history" => Route::History,
                _ => Route::Home,
            });
            crate::perf::mark("app shell");
            let page = build_page(&start, window, cx);
            let pinned_routes: Vec<Route> = store::kv_get("pinned_tabs")
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default();
            for r in pinned_routes.into_iter().take(MAX_TABS.saturating_sub(1)) {
                tabs.push(Tab::new(next_tab_id, r, true));
                next_tab_id += 1;
            }
            let active_tab = tabs.len();
            let mut first = Tab::new(next_tab_id, start.clone(), false);
            if independent_tab_playback || Self::is_media_route(&start) {
                first.player = Some(p.clone());
            }
            tabs.push(first);
            next_tab_id += 1;
            (active_tab, start, page)
        };
        super::history::refresh_current(cx, false);
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(super::history::REFRESH_INTERVAL).await;
            if this.update(cx, |_, cx| super::history::refresh_current(cx, false)).is_err() {
                break;
            }
        }).detach();
        crate::perf::mark("start page");
        crate::updater::check_on_startup(cx);
        if let Route::Search(q) = &start {
            let q = q.clone();
            search.update(cx, |st, cx| st.set_value(q, window, cx));
        }
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        // keep the local subscription list (sidebar, local feed) in step with the
        // account: immediately when it's empty, otherwise once a day
        if crate::api::auth::signed_in() {
            cx.spawn(async move |_, _| {
                let _ = blocking(crate::api::auth::sync_search_history).await;
            }).detach();
            let last = store::kv_get("subs_synced_at").and_then(|s| s.parse::<i64>().ok()).unwrap_or(0);
            if store::subscriptions().is_empty() || crate::api::json::now() - last > 24 * 3600 {
                cx.spawn(async move |this, cx| {
                    let res = blocking(crate::api::auth::sync_subscriptions).await;
                    if res.is_ok() {
                        store::kv_set("subs_synced_at", &crate::api::json::now().to_string());
                    }
                    let _ = this.update(cx, |_, cx| cx.notify());
                })
                .detach();
            }
        }
        Self {
            tabs,
            active_tab,
            next_tab_id,
            independent_tab_playback,
            had_mini_video,
            route: start,
            page,
            history: Vec::new(),
            forward: Vec::new(),
            search,
            suggestions: Vec::new(),
            history_suggestions: Vec::new(),
            show_suggestions: false,
            suggestion_serial: 0,
            sel_suggestion: None,
            mini_view,
            music_bar,
            mini_geom: load_mini_geom(),
            mini_drag: None,
            mini_dragged: false,
            main_view,
            player_observer,
            preview_view,
            images,
            shown_video: None,
            sidebar_cache: None,
            video_titles,
            channel_titles,
            shown_window_title: String::new(),
            last_bounds_save: std::time::Instant::now(),
            dialog: None,
            yt_playlists: None,
            yt_playlist_session: None,
            favorite_membership: None,
            yt_saved: Default::default(),
            dialog_input,
            focus,
            pending_watch_sync: None,
            login: LoginFlow::default(),
            web_login: WebLoginFlow::default(),
            reload_page: false,
            drawer_open: false,
            subs_expanded: false,
            dl_panel: false,
            space_down: false,
            _subs: subs,
        }
    }

    fn sign_in_pending(&self, attempt: u64) -> bool {
        self.login.attempt == attempt && matches!(self.dialog, Some(Dialog::SignIn))
    }

    fn open_sign_in_browser(&self, cx: &mut Context<Self>) {
        let Some(code) = &self.login.code else { return };
        let url = code.sign_in_url();
        let attempt = self.login.attempt;
        cx.spawn(async move |this, cx| {
            if let Err(error) = blocking(move || open::that_detached(url.as_str())).await {
                let _ = this.update(cx, |this, cx| {
                    if this.sign_in_pending(attempt) {
                        toast(cx, tf!("Could not open link: {0}", crate::ui::friendly_error(&error.to_string())));
                    }
                });
            }
        })
        .detach();
    }

    fn start_sign_in(&mut self, cx: &mut Context<Self>) {
        use crate::api::auth::{self, PollResult};
        use std::time::{Duration, Instant};
        self.login.attempt += 1;
        let attempt = self.login.attempt;
        self.login.code = None;
        self.login.error = None;
        self.dialog = Some(Dialog::SignIn);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let fail = |this: &WeakEntity<Self>, cx: &mut AsyncApp, msg: String| {
                let _ = this.update(cx, |t, cx| {
                    if t.sign_in_pending(attempt) {
                        t.login.error = Some(msg);
                        cx.notify();
                    }
                });
            };
            let dc = match blocking(auth::start_login).await {
                Ok(dc) => dc,
                Err(e) => return fail(&this, cx, crate::ui::friendly_error(&e.to_string())),
            };
            let deadline = Instant::now() + Duration::from_secs(dc.expires_in);
            let mut interval = dc.interval.max(3);
            let started = this
                .update(cx, |t, cx| {
                    if !t.sign_in_pending(attempt) {
                        return false;
                    }
                    t.login.code = Some(dc.clone());
                    t.open_sign_in_browser(cx);
                    cx.notify();
                    true
                })
                .unwrap_or(false);
            if !started {
                return;
            }
            let mut errors = 0;
            loop {
                cx.background_executor().timer(Duration::from_secs(interval)).await;
                let waiting = this
                    .update(cx, |t, _| t.sign_in_pending(attempt))
                    .unwrap_or(false);
                if !waiting {
                    return;
                }
                if Instant::now() > deadline {
                    return fail(&this, cx, t("The code expired. Try again.").into());
                }
                let d = dc.clone();
                match blocking(move || auth::poll_login(&d)).await {
                    Ok(PollResult::Pending) => errors = 0,
                    Ok(PollResult::SlowDown) => interval += 2,
                    Ok(PollResult::Approved(grant)) => {
                        let activated = this
                            .update(cx, |t, cx| {
                                if !t.sign_in_pending(attempt) {
                                    return false;
                                }
                                let acc = grant.activate();
                                t.dialog = None;
                                t.login.code = None;
                                t.reload_page = true;
                                toast(cx, tf!("Signed in as {0}", acc.name));
                                cx.notify();
                                true
                            })
                            .unwrap_or(false);
                        if !activated {
                            return;
                        }
                        // bring the account's history and subscriptions to this device
                        let _ = cx.update(|cx| super::history::refresh_current(cx, false));
                        let _ = blocking(auth::sync_search_history).await;
                        let res = blocking(auth::sync_subscriptions).await;
                        let _ = this.update(cx, |t, cx| {
                            if let Ok((added, removed)) = res {
                                if added > 0 {
                                    toast(cx, tf!("Added {0} subscriptions from your account", added));
                                }
                                if added > 0 || removed > 0 {
                                    t.reload_page = true;
                                    cx.notify();
                                }
                            }
                        });
                        return;
                    }
                    Err(e) => {
                        let msg = e.to_string();
                        // network hiccups don't end the sign-in; a refusal from Google does
                        errors += 1;
                        let refused = msg.contains("expired") || msg.contains("cancelled") || msg.contains("failed");
                        if !refused && errors < 4 {
                            continue;
                        }
                        return fail(&this, cx, crate::ui::friendly_error(&msg));
                    }
                }
            }
        })
        .detach();
    }

    fn start_web_sign_in(&mut self, cx: &mut Context<Self>) {
        use std::sync::atomic::{AtomicBool, Ordering};
        if let Some(c) = self.web_login.cancel.take() {
            c.store(true, Ordering::Relaxed);
        }
        self.web_login.attempt += 1;
        let attempt = self.web_login.attempt;
        let cancel = Arc::new(AtomicBool::new(false));
        self.web_login.cancel = Some(cancel.clone());
        let ready = Arc::new(AtomicBool::new(false));
        self.web_login.channel_ready = ready.clone();
        let confirmed = Arc::new(AtomicBool::new(false));
        self.web_login.channel_confirmed = confirmed.clone();
        self.web_login.error = None;
        self.web_login.browser = crate::api::web::browser_name();
        self.dialog = Some(Dialog::WebSignIn);
        cx.notify();
        // closing the dialog any way at all stops the sign-in and closes the browser
        let watch = cancel.clone();
        let channel_ready = ready.clone();
        cx.spawn(async move |this, cx| {
            let mut showed_channel = false;
            loop {
                cx.background_executor().timer(std::time::Duration::from_millis(700)).await;
                if watch.load(Ordering::Relaxed) { return; }
                let changed = !showed_channel && channel_ready.load(Ordering::Relaxed);
                let open = this.update(cx, |t, cx| {
                    let open = t.web_login.attempt == attempt && matches!(t.dialog, Some(Dialog::WebSignIn));
                    if open && changed { cx.notify(); }
                    open
                }).unwrap_or(false);
                if !open {
                    watch.store(true, Ordering::Relaxed);
                    return;
                }
                showed_channel |= changed;
            }
        })
        .detach();
        cx.spawn(async move |this, cx| {
            let c2 = cancel.clone();
            let res = blocking(move || crate::api::web::browser_sign_in(c2, ready, confirmed)).await;
            let _ = this.update(cx, |t, cx| {
                if t.web_login.attempt != attempt {
                    return;
                }
                t.web_login.cancel = None;
                match res {
                    Ok(name) => {
                        if matches!(t.dialog, Some(Dialog::WebSignIn)) {
                            t.dialog = None;
                        }
                        toast(cx, tf!("Connected as {0}. What you watch now shows in your YouTube history.", name));
                        super::history::refresh_current(cx, false);
                        cx.refresh_windows();
                    }
                    Err(e) => {
                        if !cancel.load(Ordering::Relaxed) {
                            t.web_login.error = Some(crate::ui::friendly_error(&format!("{e:#}")));
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn render_web_sign_in(&self, cx: &mut Context<Self>) -> AnyElement {
        use std::sync::atomic::Ordering;
        let p = pal(cx);
        let browser = self.web_login.browser.clone().unwrap_or_else(|| "browser".into());
        let mut col = div().flex().flex_col().gap_4().child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(icon("history").size_6().text_color(p.text))
                .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).text_color(p.text).child(t("Connect your YouTube history"))),
        );
        let cookies_link = div()
            .id("wsi-cookies")
            .text_xs()
            .text_color(p.link)
            .cursor_pointer()
            .hover(|s| s.underline())
            .child(t("Use a cookies.txt file instead"))
            .on_click(|_, _, cx| import_web_cookies(cx));
        let cancel = pill("wsi-cancel", None, "Cancel", cx).on_click(cx.listener(|this, _, _, cx| {
            if let Some(c) = this.web_login.cancel.take() {
                c.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            this.dialog = None;
            cx.notify();
        }));
        if let Some(err) = &self.web_login.error {
            col = col.child(div().text_sm().text_color(p.text2).child(err.clone())).child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(cookies_link)
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(cancel)
                            .child(pill("wsi-retry", Some("refresh-cw"), "Try again", cx).on_click(cx.listener(|this, _, _, cx| this.start_web_sign_in(cx)))),
                    ),
            );
        } else if self.web_login.channel_ready.load(Ordering::Relaxed) {
            let confirmed = self.web_login.channel_confirmed.load(Ordering::Relaxed);
            col = col
                .child(div().text_sm().text_color(p.text2).child(t(
                    "In the browser, open your YouTube profile menu and choose the channel for your watch history.",
                )))
                .child(div().flex().flex_wrap().justify_end().gap_2().child(cancel).child(
                    pill("wsi-use-channel", None, if confirmed { "Waiting for sign-in…" } else { "Use current YouTube channel" }, cx)
                        .when(!confirmed, |button| button.on_click(cx.listener(|this, _, _, cx| {
                            this.web_login.channel_confirmed.store(true, Ordering::Relaxed);
                            cx.notify();
                        }))),
                ));
        } else {
            col = col
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .text_sm()
                        .text_color(p.text2)
                        .child(tf!("Sign in to YouTube in the {0} window that opened.", browser))
                        .child(
                            div()
                                .text_xs()
                                .text_color(p.text3)
                                .child(t("Videos you watch in Stream Tube then show in your YouTube history, and your phone and TV resume them where you stopped. The window uses its own empty profile, which is deleted afterwards.")),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(p.text3)
                                .child(t("If Google says the browser or app may not be secure, use a cookies.txt file exported from a browser where you're signed in.")),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(div().flex().items_center().gap_2().child(spinner(cx)).child(div().text_xs().text_color(p.text3).child(t("Waiting for sign-in…"))))
                        .child(cancel),
                )
                .child(cookies_link);
        }
        col.into_any_element()
    }

    fn render_sign_in(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = pal(cx);
        let cancel = pill("si-cancel", None, "Cancel", cx).on_click(cx.listener(|this, _, _, cx| {
            this.dialog = None;
            cx.notify();
        }));
        let mut col = div().flex().flex_col().gap_4().child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(icon("circle-user").size_6().text_color(p.text))
                .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).text_color(p.text).child(t("Sign in to YouTube"))),
        );
        if let Some(err) = &self.login.error {
            col = col.child(div().text_sm().text_color(p.text2).child(err.clone())).child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_end()
                    .gap_2()
                    .child(cancel)
                    .child(pill("si-retry", Some("refresh-cw"), "Try again", cx).on_click(cx.listener(|this, _, _, cx| this.start_sign_in(cx)))),
            );
        } else if let Some(dc) = &self.login.code {
            let code = dc.user_code.clone();
            col = col
                .child(div().text_sm().text_color(p.text2).child(t("Google opened in your browser with this code filled in. Pick your account and allow access.")))
                .child(
                    div()
                        .id("si-code")
                        .flex()
                        .items_center()
                        .justify_center()
                        .py_4()
                        .rounded_lg()
                        .border_1()
                        .border_color(p.border)
                        .bg(p.bg)
                        .cursor_pointer()
                        .hover(move |s| s.bg(p.hover))
                        .text_2xl()
                        .font_weight(FontWeight::BOLD)
                        .text_color(p.text)
                        .child(code.clone())
                        .on_click(move |_, _, cx| copy_to_clipboard(code.clone(), cx)),
                )
                .child(div().text_xs().text_color(p.text3).child(tf!(
                    "On another device, go to {0} and enter the code",
                    crate::api::auth::DeviceCode::manual_url()
                )))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .child(div().text_xs().text_color(p.text3).child(t("Waiting for approval…")))
                        .child(
                            div()
                                .flex()
                                .gap_2()
                                .child(cancel)
                                .child(pill("si-open", Some("external-link"), "Open browser", cx).bg(p.link).text_color(white()).on_click(
                                    cx.listener(|this, _, _, cx| this.open_sign_in_browser(cx)),
                                )),
                        ),
                );
        } else {
            col = col.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().flex().items_center().gap_3().child(spinner(cx)).child(div().text_sm().text_color(p.text2).child(t("Getting a code…"))))
                    .child(cancel),
            );
        }
        col.into_any_element()
    }

    fn account_button(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = pal(cx);
        if !crate::api::auth::signed_in() {
            return div()
                .id("sign-in")
                .flex()
                .flex_none()
                .items_center()
                .gap_2()
                .h_9()
                .px_3()
                .ml_2()
                .rounded_full()
                .border_1()
                .border_color(p.border)
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.link)
                .cursor_pointer()
                .hover(move |s| s.bg(p.hover))
                .child(icon("circle-user").size_5().text_color(p.link))
                .child(t("Sign in"))
                .on_click(cx.listener(|this, _, _, cx| this.start_sign_in(cx)))
                .into_any_element();
        }
        let acc = crate::api::auth::account().unwrap_or_default();
        div()
            .id("account")
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size_10()
            .ml_1()
            .rounded_full()
            .cursor_pointer()
            .hover(move |s| s.bg(p.hover))
            .child(crate::ui::avatar(acc.avatar.as_deref(), px(30.), &acc.name, cx))
            .on_click(move |ev, window, cx| {
                let label = match &acc.handle {
                    Some(h) => format!("{}  ·  {}", acc.name, h),
                    None => acc.name.clone(),
                };
                let handle = acc.handle.clone();
                let items = vec![
                    MenuItem::new("circle-user", label, |_, _| {}),
                    MenuItem::new("square-user", t("Your channel"), move |_, cx| {
                        let Some(h) = handle.clone() else {
                            toast(cx, t("Channel handle unknown"));
                            return;
                        };
                        let url = format!("https://www.youtube.com/{}", if h.starts_with('@') { h } else { format!("@{h}") });
                        cx.spawn(async move |cx| {
                            let res = blocking(move || innertube::resolve_url(&url)).await;
                            let _ = cx.update(|cx| match res {
                                Ok(innertube::ResolvedUrl::Channel(id)) => {
                                    if let Some(w) = cx.active_window() {
                                        let _ = w.update(cx, |_, window, cx| navigate(Route::Channel(id), window, cx));
                                    }
                                }
                                _ => toast(cx, t("Could not open your channel")),
                            });
                        })
                        .detach();
                    }),
                    MenuItem::new("history", t("History"), |window, cx| navigate(Route::History, window, cx)),
                    MenuItem::new("list-video", t("Playlists"), |window, cx| navigate(Route::Library, window, cx)),
                    MenuItem::new("download", t("Downloads"), |window, cx| navigate(Route::Downloads, window, cx)),
                    MenuItem::new("settings", t("Settings"), |window, cx| navigate(Route::Settings, window, cx)),
                    MenuItem::new("refresh-cw", t("Sync subscriptions"), |_, cx| {
                        cx.spawn(async move |cx| {
                            let res = blocking(crate::api::auth::sync_subscriptions).await;
                            let _ = cx.update(|cx| {
                                match res {
                                    Ok((0, 0)) => toast(cx, t("Subscriptions are up to date")),
                                    Ok((added, 0)) => toast(cx, tf!("Added {0} subscriptions", added)),
                                    Ok((added, removed)) => toast(cx, tf!("Added {0} subscriptions, removed {1} from the previous account", added, removed)),
                                    Err(e) => toast(cx, crate::ui::friendly_error(&e.to_string())),
                                }
                                cx.refresh_windows();
                            });
                        })
                        .detach();
                    }),
                    MenuItem::new("users", t("Switch account"), |_, cx| {
                        sign_out(cx);
                        if let Some(app) = cx.try_global::<AppHandle>().and_then(|h| h.0.upgrade()) {
                            app.update(cx, |a, cx| a.start_sign_in(cx));
                        }
                    }),
                    MenuItem::new("log-out", t("Sign out"), |_, cx| sign_out(cx)),
                ];
                open_menu(ev.position(), items, window, cx);
            })
            .into_any_element()
    }

    pub fn go(&mut self, route: Route, window: &mut Window, cx: &mut Context<Self>) {
        self.go_with_queue(route, None, window, cx);
    }

    fn go_with_queue(&mut self, route: Route, pending_queue: Option<PendingPlaylistQueue>, window: &mut Window, cx: &mut Context<Self>) {
        // items without a known channel/video/playlist have nothing to open
        match &route {
            Route::Channel(id) | Route::Playlist(id) | Route::Watch { id, .. } if id.is_empty() => return,
            _ => {}
        }
        cx.set_global(OpenMenu(None));
        crate::player::preview::stop(cx);
        crate::ui::image_cache::on_navigate(cx);
        self.drawer_open = false;
        if pending_queue.is_none() && route == self.route {
            // re-navigating to the same place refreshes it (like clicking Home again)
            if !matches!(route, Route::Watch { .. }) {
                crate::ui::slot::clear_slot(cx);
                self.page = build_page(&route, window, cx);
                cx.notify();
            }
            return;
        }
        crate::ui::slot::clear_slot(cx);
        if cx.global::<UiState>().fullscreen && !matches!(route, Route::Watch { .. } | Route::Shorts(_)) {
            exit_fullscreen(window, cx);
        }
        // youtube.com empties the search box when you go back to Home
        if route == Route::Home && !self.search.read(cx).value().is_empty() {
            self.search.update(cx, |s, cx| s.set_value("", window, cx));
        }
        if Self::is_media_route(&route) {
            if pending_queue.is_none() && self.reopen_playing_media_tab(&route, window, cx) {
                return;
            }
            self.ensure_media_tab_player(cx);
            if let Some(q) = pending_queue {
                player(cx).update(cx, |p, cx| {
                    p.set_playlist_queue(q.videos, q.start_idx, q.continuation, q.authed, q.shuffle, cx);
                });
            }
        }
        let page = build_page(&route, window, cx);
        let old_route = std::mem::replace(&mut self.route, route);
        let old_page = std::mem::replace(&mut self.page, page);
        // Don't keep stale watch pages in history for the same video
        self.history.push((old_route, old_page));
        if self.history.len() > 40 {
            self.history.remove(0);
        }
        self.forward.clear();
        self.sync_window_title(window, cx);
        self.save_session(cx);
        window.focus(&self.focus, cx);
        cx.notify();
    }

    // ───── tabs ─────

    pub fn new_tab(&mut self, route: Route, switch: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.new_tab_with_queue(route, switch, None, window, cx);
    }

    fn new_tab_with_queue(
        &mut self,
        route: Route,
        switch: bool,
        pending_queue: Option<PendingPlaylistQueue>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match &route {
            Route::Channel(id) | Route::Playlist(id) | Route::Watch { id, .. } if id.is_empty() => return,
            _ => {}
        }
        cx.set_global(OpenMenu(None));
        if self.tabs.len() >= MAX_TABS {
            toast(cx, tf!("You can have up to {0} tabs open", MAX_TABS));
            return;
        }
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        // right after the current tab, like a browser
        let at = self.active_tab + 1;
        let mut tab = Tab::new(id, route.clone(), false);
        tab.cached_title = self.cached_route_title(&route, None, cx);
        tab.pending_queue = pending_queue;
        self.tabs.insert(at, tab);
        if switch {
            self.switch_tab(at, window, cx);
        } else {
            self.save_session(cx);
            toast(cx, t("Opened in a new tab"));
            cx.notify();
        }
    }

    fn is_media_route(route: &Route) -> bool {
        matches!(route, Route::Watch { .. } | Route::Shorts(_))
    }

    fn reopen_playing_media_tab(&mut self, route: &Route, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.independent_tab_playback {
            return false;
        }
        let (target_id, start) = match route {
            Route::Watch { id, start, .. } => (id.as_str(), *start),
            Route::Shorts(Some(id)) => (id.as_str(), None),
            _ => return false,
        };
        let active = player(cx);
        if active.read(cx).video.as_ref().map(|v| v.id.as_str()) != Some(target_id) {
            return false;
        }
        if self.tabs[self.active_tab].player.as_ref() == Some(&active) {
            return false;
        }
        let Some(owner) = self
            .tabs
            .iter()
            .enumerate()
            .find(|&(i, t)| i != self.active_tab && t.player.as_ref() == Some(&active))
            .map(|(i, _)| i)
        else {
            return false;
        };
        if owner_tab_matches_target(&self.tabs[owner].route, route) {
            if let Some(t) = start {
                active.update(cx, |p, _| p.seek_to(t));
            }
            self.switch_tab(owner, window, cx);
            return true;
        }
        if Self::is_media_route(&self.tabs[owner].route) {
            return false;
        }
        // The former owner tab moved on to a browsing page: hand the live player
        // to the active tab so `WatchPage::new` reattaches to it seamlessly.
        self.tabs[owner].player = None;
        if let Some(old_player) = self.tabs[self.active_tab].player.replace(active) {
            if !self.tabs.iter().any(|t| t.player.as_ref() == Some(&old_player)) {
                if crate::ui::pip::owner(cx).as_ref() == Some(&old_player) {
                    if let Some(pip) = crate::ui::pip::handle(cx) {
                        let _ = pip.update(cx, |_, window, cx| crate::ui::pip::close(window, cx));
                    }
                }
                old_player.update(cx, |p, cx| p.release_tab_engine(cx));
            }
        }
        self.tabs[self.active_tab].last_active = std::time::Instant::now();
        false
    }

    /// Ensures the active tab owns a dedicated player before starting playback
    /// on a media route, pausing any other tab's player instead of overwriting it.
    fn ensure_media_tab_player(&mut self, cx: &mut Context<Self>) {
        if self.independent_tab_playback {
            return;
        }
        let active = player(cx);
        if self.tabs[self.active_tab].player.as_ref() == Some(&active) {
            self.tabs[self.active_tab].last_active = std::time::Instant::now();
            return;
        }
        let owned_by_other = self
            .tabs
            .iter()
            .enumerate()
            .any(|(i, t)| i != self.active_tab && t.player.as_ref() == Some(&active));
        if !owned_by_other && self.tabs[self.active_tab].player.is_none() {
            self.tabs[self.active_tab].player = Some(active);
            self.tabs[self.active_tab].last_active = std::time::Instant::now();
            return;
        }
        active.update(cx, |p, cx| {
            p.end_boost();
            p.set_paused(true, cx);
            p.set_foreground(false, cx);
            cx.notify();
        });
        self.space_down = false;
        self.pending_watch_sync = None;
        self.activate_tab_player(self.active_tab, cx);
    }

    pub fn switch_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if index >= self.tabs.len() || index == self.active_tab {
            return;
        }
        cx.set_global(OpenMenu(None));
        crate::player::preview::stop(cx);
        crate::ui::image_cache::on_navigate(cx);
        self.drawer_open = false;
        // park the shown tab
        let cur_title = self.cached_route_title(&self.route, self.tabs.get(self.active_tab), cx);
        let cur = &mut self.tabs[self.active_tab];
        cur.route = self.route.clone();
        cur.cached_title = cur_title;
        cur.page = Some(self.page.clone());
        cur.history = std::mem::take(&mut self.history);
        cur.forward = std::mem::take(&mut self.forward);
        cur.playback = match &cur.route {
            Route::Watch { id, .. } => {
                let pl = player(cx).read(cx);
                pl.video.as_ref().filter(|v| &v.id == id).map(|v| (v.id.clone(), pl.queue.clone(), pl.queue_pos, pl.time))
            }
            _ => None,
        };
        // Switch players when entering a media tab (or always in independent playback).
        // Browsing tabs (Home, Search, Subscriptions...) keep the current video in
        // the mini player / MusicBar instead of pausing it.
        let switch_player = self.independent_tab_playback || Self::is_media_route(&self.tabs[index].route);
        if switch_player {
            let cur_player = player(cx);
            let same_player = self.tabs[index].player.as_ref() == Some(&cur_player);
            if !same_player {
                cur_player.update(cx, |p, cx| {
                    p.end_boost();
                    if !self.independent_tab_playback {
                        p.set_paused(true, cx);
                    }
                    p.set_foreground(false, cx);
                    cx.notify();
                });
                self.space_down = false;
                self.pending_watch_sync = None;
            }
        }
        // and show the other one
        self.active_tab = index;
        if switch_player {
            self.activate_tab_player(index, cx);
        }
        let pending_queue = self.tabs[index].pending_queue.take();
        let tab_start_paused = std::mem::take(&mut self.tabs[index].start_paused);
        let next = self.tabs[index].clone();
        self.route = next.route;
        self.history = next.history;
        self.forward = next.forward;
        if let Some(q) = pending_queue {
            player(cx).update(cx, |p, cx| {
                p.set_playlist_queue(q.videos, q.start_idx, q.continuation, q.authed, q.shuffle, cx);
            });
        }
        let playing = player(cx).read(cx).video.as_ref().map(|v| v.id.clone());
        let mut stale = matches!(&self.route, Route::Watch { id, .. } if playing.as_deref() != Some(id.as_str()));
        if switch_player {
            if stale {
                if let Some(id) = playing.as_ref() {
                    self.route = Route::Watch { id: id.clone(), playlist: None, start: None };
                }
            }
            stale |= matches!(&self.route, Route::Shorts(_)) && playing.is_none();
        }
        let playback = next.playback;
        if stale {
            // put back this tab's queue (the watch page keeps a queue its video is in)
            // and carry on where it left off
            if let (Route::Watch { id, start, .. }, Some((vid, queue, pos, time))) = (&mut self.route, playback.as_ref()) {
                if id == vid {
                    if queue.iter().any(|v| v.id == *vid) {
                        player(cx).update(cx, |p, _| p.replace_queue(queue.clone(), *pos));
                    }
                    if *time > 1.0 {
                        *start = Some(*time);
                    }
                }
            }
        }
        self.page = match next.page {
            Some(p) if !stale => p,
            Some(p) if matches!(&self.route, Route::Watch { .. }) => {
                // Keep the already-loaded WatchPage alive instead of rebuilding it and
                // re-fetching metadata/comments/related videos from scratch
                let Route::Watch { id, start, .. } = self.route.clone() else { unreachable!() };
                let start_paused = !self.independent_tab_playback;
                match p.downcast::<watch::WatchPage>() {
                    Ok(watch_page) if watch_page.read(cx).matches_video(&id) => {
                        watch_page.update(cx, |w, cx| w.resume_playback(start, start_paused, cx));
                        watch_page.into()
                    }
                    _ => build_page(&self.route.clone(), window, cx),
                }
            }
            Some(p) if matches!(&self.route, Route::Shorts(_)) => {
                let start_paused = !self.independent_tab_playback;
                let resume = playback.as_ref().map(|(vid, _, _, time)| (vid.as_str(), *time));
                match p.downcast::<shorts::ShortsPage>() {
                    Ok(shorts_page) => {
                        shorts_page.update(cx, |s, cx| s.resume_playback(resume, start_paused, cx));
                        shorts_page.into()
                    }
                    _ => build_page_with_pause(&self.route.clone(), None, start_paused, window, cx),
                }
            }
            _ => {
                let saved_shorts_time = match (&self.route, playback.as_ref()) {
                    (Route::Shorts(Some(id)), Some((vid, _, _, time))) if id == vid && *time > 1.0 => Some(*time),
                    _ => None,
                };
                build_page_with_pause(&self.route.clone(), saved_shorts_time, tab_start_paused, window, cx)
            }
        };
        crate::ui::slot::clear_slot(cx);
        if cx.global::<UiState>().fullscreen && !matches!(self.route, Route::Watch { .. } | Route::Shorts(_)) {
            exit_fullscreen(window, cx);
        }
        self.sync_window_title(window, cx);
        self.save_session(cx);
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn activate_tab_player(&mut self, index: usize, cx: &mut Context<Self>) {
        self.tabs[index].last_active = std::time::Instant::now();
        let cur = player(cx);
        let selected = self.tabs[index].player.get_or_insert_with(|| new_tab_player(cx)).clone();
        if selected != cur {
            set_active_player(selected.clone(), cx);
            self.had_mini_video = Self::mini_video(selected.read(cx)).is_some();
            self.player_observer = Self::observe_current_player(&selected, cx);
            self.main_view = cx.new(|cx| PlayerView::new(selected.clone(), false, cx));
            self.mini_view = cx.new(|cx| PlayerView::new(selected.clone(), true, cx));
        }
        selected.update(cx, |p, cx| p.set_foreground(true, cx));

        let pip = crate::ui::pip::owner(cx);
        let mut running: Vec<_> = self.tabs.iter().enumerate().filter_map(|(i, tab)| {
            let player = tab.player.as_ref()?;
            (i != index && player.read(cx).has_engine()).then(|| (tab.last_active, i, player.clone()))
        }).collect();
        running.sort_by_key(|(last_active, _, player)| (pip.as_ref() == Some(player), *last_active));
        let excess = running.len().saturating_sub(MAX_BACKGROUND_PLAYERS);
        for (_, i, player) in running.into_iter().take(excess) {
            let playback = player.read(cx);
            if let Some(video) = &playback.video {
                let title = (!video.title.is_empty()).then(|| video.title.clone());
                let vid = video.id.clone();
                let tab = &mut self.tabs[i];
                if matches!(&tab.route, Route::Watch { id, .. } if id != &vid) {
                    tab.route = Route::Watch { id: vid.clone(), playlist: None, start: None };
                } else if matches!(&tab.route, Route::Shorts(cur) if cur.as_deref() != Some(vid.as_str())) {
                    tab.route = Route::Shorts(Some(vid.clone()));
                }
                if let Some(title) = title.clone() {
                    tab.cached_title = Some(title);
                }
                tab.playback = Some((vid.clone(), playback.queue.clone(), playback.queue_pos, playback.time));
                if let Some(title) = title {
                    self.cache_video_title(&vid, &title);
                }
            }
            player.update(cx, |p, cx| p.release_tab_engine(cx));
        }
    }

    pub fn close_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.tabs.len() < 2 || index >= self.tabs.len() || self.tabs[index].pinned {
            return;
        }
        if index == self.active_tab {
            // show the neighbour first, then drop this one
            let to = if index + 1 < self.tabs.len() { index + 1 } else { index - 1 };
            self.switch_tab(to, window, cx);
        }
        let tab = self.tabs.remove(index);
        if index < self.active_tab {
            self.active_tab -= 1;
        }
        if let Some(tab_player) = tab.player {
            let shared_elsewhere = self.tabs.iter().any(|t| t.player.as_ref() == Some(&tab_player));
            if !shared_elsewhere {
                if crate::ui::pip::owner(cx).as_ref() == Some(&tab_player) {
                    if let Some(pip) = crate::ui::pip::handle(cx) {
                        let _ = pip.update(cx, |_, window, cx| crate::ui::pip::close(window, cx));
                    }
                }
                if player(cx) == tab_player {
                    let replacement = self.tabs[self.active_tab]
                        .player
                        .clone()
                        .unwrap_or_else(|| new_tab_player(cx));
                    set_active_player(replacement.clone(), cx);
                    replacement.update(cx, |p, cx| p.set_foreground(true, cx));
                    self.had_mini_video = Self::mini_video(replacement.read(cx)).is_some();
                    self.player_observer = Self::observe_current_player(&replacement, cx);
                    self.main_view = cx.new(|cx| PlayerView::new(replacement.clone(), false, cx));
                    self.mini_view = cx.new(|cx| PlayerView::new(replacement, true, cx));
                }
                tab_player.update(cx, |p, cx| p.release_tab_engine(cx));
            }
        }
        self.save_session(cx);
        cx.notify();
    }

    fn cycle_tab(&mut self, step: isize, window: &mut Window, cx: &mut Context<Self>) {
        let n = self.tabs.len() as isize;
        if n > 1 {
            let i = (self.active_tab as isize + step).rem_euclid(n) as usize;
            self.switch_tab(i, window, cx);
        }
    }

    fn update_shorts_route(&mut self, page: EntityId, id: String, cx: &mut Context<Self>) {
        if self.page.entity_id() == page && matches!(self.route, Route::Shorts(_)) {
            let next = Route::Shorts(Some(id));
            if self.route != next {
                self.route = next;
                let title = self.cached_route_title(&self.route, self.tabs.get(self.active_tab), cx);
                if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                    tab.route = self.route.clone();
                    tab.cached_title = title;
                }
                self.save_session(cx);
                cx.notify();
            }
            return;
        }
        for i in 0..self.tabs.len() {
            if i == self.active_tab {
                continue;
            }
            if self.tabs[i].page.as_ref().is_some_and(|p| p.entity_id() == page)
                && matches!(self.tabs[i].route, Route::Shorts(_))
            {
                let next = Route::Shorts(Some(id));
                if self.tabs[i].route != next {
                    let title = self.cached_route_title(&next, self.tabs.get(i), cx);
                    self.tabs[i].route = next;
                    self.tabs[i].cached_title = title;
                    cx.notify();
                }
                break;
            }
        }
    }

    fn cache_video_title(&mut self, id: &str, title: &str) -> bool {
        if id.is_empty() || title.is_empty() {
            return false;
        }
        let changed = self.video_titles.get(id).map(String::as_str) != Some(title);
        if changed {
            if self.video_titles.len() >= 512 && !self.video_titles.contains_key(id) {
                self.video_titles.clear();
            }
            self.video_titles.insert(id.to_string(), title.to_string());
        }
        let mut tab_changed = false;
        for tab in &mut self.tabs {
            let matches_tab = matches!(&tab.route, Route::Watch { id: tid, .. } | Route::Shorts(Some(tid)) if tid == id);
            if matches_tab && tab.cached_title.as_deref() != Some(title) {
                tab.cached_title = Some(title.to_string());
                tab_changed = true;
            }
        }
        changed || tab_changed
    }

    fn cache_channel_title(&mut self, id: &str, name: &str) -> bool {
        if id.is_empty() || name.is_empty() {
            return false;
        }
        let changed = self.channel_titles.get(id).map(String::as_str) != Some(name);
        if changed {
            if self.channel_titles.len() >= 512 && !self.channel_titles.contains_key(id) {
                self.channel_titles.clear();
            }
            self.channel_titles.insert(id.to_string(), name.to_string());
        }
        let mut tab_changed = false;
        for tab in &mut self.tabs {
            if matches!(&tab.route, Route::Channel(cid) if cid == id) && tab.cached_title.as_deref() != Some(name) {
                tab.cached_title = Some(name.to_string());
                tab_changed = true;
            }
        }
        changed || tab_changed
    }

    fn set_video_title(&mut self, id: &str, title: &str, cx: &mut Context<Self>) {
        if self.cache_video_title(id, title) {
            cx.notify();
        }
    }

    fn set_channel_title(&mut self, id: &str, name: &str, cx: &mut Context<Self>) {
        if self.cache_channel_title(id, name) {
            cx.notify();
        }
    }

    fn resolve_video_title(&self, id: &str, tab: Option<&Tab>, cx: &App) -> Option<String> {
        if let Some(tab_player) = tab.and_then(|t| t.player.as_ref()) {
            let p = tab_player.read(cx);
            if let Some(v) = p.video.as_ref().filter(|v| v.id == id && !v.title.is_empty()) {
                return Some(v.title.clone());
            }
        }
        {
            let p = player(cx).read(cx);
            if let Some(v) = p.video.as_ref().filter(|v| v.id == id && !v.title.is_empty()) {
                return Some(v.title.clone());
            }
        }
        if let Some(title) = self.video_titles.get(id) {
            return Some(title.clone());
        }
        tab.filter(|t| matches!(&t.route, Route::Watch { id: tid, .. } | Route::Shorts(Some(tid)) if tid == id))
            .and_then(|t| t.cached_title.clone())
    }

    fn resolve_shorts_fallback_title(&self, tab: Option<&Tab>, cx: &App) -> Option<String> {
        let tab_player = tab.and_then(|t| t.player.as_ref())?;
        let p = tab_player.read(cx);
        p.video.as_ref().filter(|v| v.is_short && !v.title.is_empty()).map(|v| v.title.clone())
    }

    fn resolve_channel_title(&self, id: &str, tab: Option<&Tab>) -> Option<String> {
        if let Some(name) = self.channel_titles.get(id) {
            return Some(name.clone());
        }
        if let Some(cache) = &self.sidebar_cache {
            if let Some(sub) = cache.subs.iter().find(|s| s.channel_id == id && !s.name.is_empty()) {
                return Some(sub.name.clone());
            }
        } else if let Some(sub) = store::subscriptions().into_iter().find(|s| s.channel_id == id && !s.name.is_empty()) {
            return Some(sub.name);
        }
        tab.filter(|t| matches!(&t.route, Route::Channel(cid) if cid == id))
            .and_then(|t| t.cached_title.clone())
    }

    fn cached_route_title(&self, route: &Route, tab: Option<&Tab>, cx: &App) -> Option<String> {
        match route {
            Route::Watch { id, .. } | Route::Shorts(Some(id)) => self.resolve_video_title(id, tab, cx),
            Route::Shorts(None) => self.resolve_shorts_fallback_title(tab, cx),
            Route::Channel(id) => self.resolve_channel_title(id, tab),
            _ => None,
        }
    }

    fn window_title(&self, cx: &App) -> String {
        let tab = self.tabs.get(self.active_tab);
        let page = self.cached_route_title(&self.route, tab, cx).unwrap_or_else(|| self.route.title());
        format!("{page} - Stream Tube")
    }

    fn sync_window_title(&mut self, window: &mut Window, cx: &App) {
        let title = self.window_title(cx);
        if self.shown_window_title != title {
            self.shown_window_title = title.clone();
            window.set_window_title(&title);
        }
    }

    /// A short name for a tab's page.
    fn tab_label(&self, index: usize, route: &Route, cx: &App) -> String {
        let tab = self.tabs.get(index);
        match route {
            Route::Watch { id, .. } => self.resolve_video_title(id, tab, cx).unwrap_or_else(|| t("Video").into()),
            Route::Shorts(Some(id)) => self.resolve_video_title(id, tab, cx).unwrap_or_else(|| route.title()),
            Route::Shorts(None) => self.resolve_shorts_fallback_title(tab, cx).unwrap_or_else(|| route.title()),
            Route::Channel(id) => self.resolve_channel_title(id, tab).unwrap_or_else(|| t("Channel").into()),
            r => r.title(),
        }
    }

    fn tab_icon(route: &Route) -> &'static str {
        match route {
            Route::Home | Route::Explore(_) => "house",
            Route::Shorts(_) => "zap",
            Route::Subscriptions | Route::Channels => "tv",
            Route::History => "history",
            Route::Library | Route::LocalPlaylist(_) | Route::Playlist(_) => "list-video",
            Route::Search(_) => "search",
            Route::Channel(_) => "circle-user",
            Route::Watch { .. } => "play",
            Route::Settings => "settings",
            Route::Downloads => "download",
        }
    }

    fn save_pinned_tabs(&self) {
        let pinned: Vec<Route> = self
            .tabs
            .iter()
            .enumerate()
            .filter(|(_, t)| t.pinned)
            .map(|(i, t)| if i == self.active_tab { self.route.clone() } else { t.route.clone() })
            .collect();
        store::kv_set("pinned_tabs", &serde_json::to_string(&pinned).unwrap_or_default());
    }

    fn build_saved_session(&self, cx: &App) -> SavedSession {
        let mut tabs = Vec::with_capacity(self.tabs.len());
        for (i, tab) in self.tabs.iter().enumerate() {
            let raw_route = if i == self.active_tab { &self.route } else { &tab.route };
            let mut route = raw_route.clone();
            let mut time = None;
            let mut paused = tab.start_paused;
            let mut player_title = None;
            if let Some(tp) = &tab.player {
                let p = tp.read(cx);
                if let Some(v) = p.video.as_ref().filter(|v| !v.id.is_empty()) {
                    if matches!(&route, Route::Watch { id, .. } if id != &v.id) {
                        route = Route::Watch { id: v.id.clone(), playlist: None, start: None };
                    } else if matches!(&route, Route::Shorts(cur) if cur.as_deref() != Some(v.id.as_str())) {
                        route = Route::Shorts(Some(v.id.clone()));
                    }
                    if Self::is_media_route(&route) && media_route_video_id(&route) == Some(v.id.as_str()) {
                        time = if !p.eof && p.time.is_finite() && p.time > 1.0 {
                            Some(p.time)
                        } else if p.loading {
                            tab.playback
                                .as_ref()
                                .filter(|(vid, _, _, t)| vid == &v.id && t.is_finite() && *t > 1.0)
                                .map(|(_, _, _, t)| *t)
                        } else {
                            None
                        };
                        paused = p.paused || p.eof;
                        if !v.title.is_empty() {
                            player_title = Some(v.title.clone());
                        }
                    }
                }
            }
            if time.is_none() {
                if let (Some(vid), Some((pvid, _, _, t))) = (media_route_video_id(&route), tab.playback.as_ref()) {
                    if vid == pvid && t.is_finite() && *t > 1.0 {
                        time = Some(*t);
                        paused = true;
                    }
                }
            }
            let title = self.cached_route_title(&route, Some(tab), cx).or(player_title);
            tabs.push(SavedTab { route, pinned: tab.pinned, title, time, paused });
        }
        let active_pl = player(cx);
        let active_playback = {
            let p = active_pl.read(cx);
            p.video.as_ref().filter(|v| !v.id.is_empty()).map(|v| {
                let owner_tab = self.tabs.iter().position(|t| t.player.as_ref() == Some(&active_pl));
                let saved_time = if !p.eof && p.time.is_finite() && p.time > 1.0 {
                    p.time
                } else if p.loading {
                    owner_tab
                        .and_then(|idx| self.tabs.get(idx))
                        .and_then(|t| t.playback.as_ref())
                        .filter(|(vid, _, _, t)| vid == &v.id && t.is_finite() && *t > 1.0)
                        .map(|(_, _, _, t)| *t)
                        .unwrap_or(0.0)
                } else {
                    0.0
                };
                SavedPlayback {
                    id: v.id.clone(),
                    title: v.title.clone(),
                    channel_name: v.channel_name.clone(),
                    channel_id: v.channel_id.clone(),
                    is_short: v.is_short,
                    time: saved_time,
                    paused: p.paused || p.eof,
                    owner_tab,
                }
            })
        };
        SavedSession { tabs, active_tab: self.active_tab, active_playback }
    }

    pub fn save_session(&self, cx: &App) {
        let session = self.build_saved_session(cx);
        if let Ok(json) = serde_json::to_string(&session) {
            store::kv_set(SESSION_TABS_KEY, &json);
        }
    }

    fn toggle_pin_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(tab) = self.tabs.get_mut(index) {
            tab.pinned = !tab.pinned;
            self.save_pinned_tabs();
            self.save_session(cx);
            cx.notify();
        }
    }

    fn render_tabs(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.tabs.len() < 2 && !store::settings_snapshot().always_show_tab_bar {
            return None;
        }
        let p = pal(cx);
        let mut strip = div()
            .id("tabs")
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            .h(px(38.))
            .px_3()
            .bg(p.bg)
            .border_b_1()
            .border_color(p.border)
            .overflow_x_scroll();
        for i in 0..self.tabs.len() {
            let active = i == self.active_tab;
            let pinned = self.tabs[i].pinned;
            let route = if active { self.route.clone() } else { self.tabs[i].route.clone() };
            let id = self.tabs[i].id;
            let label = self.tab_label(i, &route, cx);
            strip = strip.child(
                div()
                    .id(("tab", id))
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_2()
                    .h(px(30.))
                    .pl_3()
                    .pr_1()
                    .w(if pinned { px(160.) } else { px(200.) })
                    .rounded_lg()
                    .cursor_pointer()
                    .when(active, |d| d.bg(p.surface2))
                    .when(!active, |d| d.hover(|d| d.bg(p.hover)))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if let Some(i) = this.tabs.iter().position(|t| t.id == id) {
                            this.switch_tab(i, window, cx);
                        }
                    }))
                    // middle click closes (unless pinned), like a browser tab
                    .on_mouse_down(
                        MouseButton::Middle,
                        cx.listener(move |this, _, window, cx| {
                            if let Some(i) = this.tabs.iter().position(|t| t.id == id) {
                                this.close_tab(i, window, cx);
                            }
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            let can_close = !pinned && this.tabs.len() > 1;
                            let mut items = vec![MenuItem::new(
                                "pin",
                                t(if pinned { "Unpin tab" } else { "Pin tab" }),
                                move |_, cx| {
                                    if let Some(app) = cx.try_global::<AppHandle>().and_then(|h| h.0.upgrade()) {
                                        app.update(cx, |a, cx| {
                                            if let Some(idx) = a.tabs.iter().position(|t| t.id == id) {
                                                a.toggle_pin_tab(idx, cx);
                                            }
                                        });
                                    }
                                },
                            )];
                            if can_close {
                                items.push(MenuItem::new("x", t("Close tab"), move |window, cx| {
                                    if let Some(app) = cx.try_global::<AppHandle>().and_then(|h| h.0.upgrade()) {
                                        app.update(cx, |a, cx| {
                                            if let Some(idx) = a.tabs.iter().position(|t| t.id == id) {
                                                a.close_tab(idx, window, cx);
                                            }
                                        });
                                    }
                                }));
                            }
                            open_menu(ev.position, items, window, cx);
                        }),
                    )
                    .child(icon(Self::tab_icon(&route)).size_4().text_color(if active { p.accent } else { p.text2 }))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_sm()
                            .text_color(if active { p.text } else { p.text2 })
                            .child(label),
                    )
                    .when(pinned, |d| {
                        d.child(
                            div()
                                .flex()
                                .flex_none()
                                .items_center()
                                .justify_center()
                                .size(px(22.))
                                .child(icon("pin").size_3p5().text_color(p.accent)),
                        )
                    })
                    .when(!pinned, |d| {
                        d.child(
                            div()
                                .id(("tab-close", id))
                                .flex()
                                .flex_none()
                                .items_center()
                                .justify_center()
                                .size(px(22.))
                                .rounded_md()
                                .hover(|d| d.bg(p.hover))
                                .child(icon("x").size_3p5().text_color(p.text2))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    cx.stop_propagation();
                                    if let Some(i) = this.tabs.iter().position(|t| t.id == id) {
                                        this.close_tab(i, window, cx);
                                    }
                                })),
                        )
                    }),
            );
        }
        strip = strip.child(
            div()
                .id("tab-new")
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(30.))
                .rounded_lg()
                .cursor_pointer()
                .hover(|d| d.bg(p.hover))
                .child(icon("plus").size_4().text_color(p.text2))
                .on_click(cx.listener(|this, _, window, cx| this.new_tab(Route::Home, true, window, cx))),
        );
        Some(strip.into_any_element())
    }

    fn resume_watch_after_history(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if Self::is_media_route(&self.route) {
            self.ensure_media_tab_player(cx);
        }
        match &self.route {
            Route::Watch { id, start, .. } => {
                let id = id.clone();
                let start = *start;
                let playing = player(cx).read(cx).video.as_ref().map(|v| v.id.clone());
                if playing.as_deref() != Some(id.as_str()) {
                    let prev = self.page.clone();
                    self.page = match prev.downcast::<watch::WatchPage>() {
                        Ok(watch_page) if watch_page.read(cx).matches_video(&id) => {
                            watch_page.update(cx, |w, cx| w.resume_playback(start, false, cx));
                            watch_page.into()
                        }
                        _ => build_page(&self.route.clone(), window, cx),
                    };
                }
            }
            Route::Shorts(_) => {
                if player(cx).read(cx).video.is_none() {
                    let prev = self.page.clone();
                    self.page = match prev.downcast::<shorts::ShortsPage>() {
                        Ok(shorts_page) => {
                            shorts_page.update(cx, |s, cx| s.resume_playback(None, false, cx));
                            shorts_page.into()
                        }
                        _ => build_page(&self.route.clone(), window, cx),
                    };
                }
            }
            _ => {}
        }
    }

    pub fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((r, p)) = self.history.pop() {
            crate::ui::slot::clear_slot(cx);
            let cur_r = std::mem::replace(&mut self.route, r);
            let cur_p = std::mem::replace(&mut self.page, p);
            self.forward.push((cur_r, cur_p));
            if cx.global::<UiState>().fullscreen && !matches!(self.route, Route::Watch { .. } | Route::Shorts(_)) {
                toggle_fullscreen(window, cx);
            }
            self.resume_watch_after_history(window, cx);
            self.sync_window_title(window, cx);
            self.save_session(cx);
            cx.notify();
        }
    }

    pub fn forward(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((r, p)) = self.forward.pop() {
            crate::ui::slot::clear_slot(cx);
            let cur_r = std::mem::replace(&mut self.route, r);
            let cur_p = std::mem::replace(&mut self.page, p);
            self.history.push((cur_r, cur_p));
            if cx.global::<UiState>().fullscreen && !matches!(self.route, Route::Watch { .. } | Route::Shorts(_)) {
                toggle_fullscreen(window, cx);
            }
            self.resume_watch_after_history(window, cx);
            self.sync_window_title(window, cx);
            self.save_session(cx);
            cx.notify();
        }
    }

    fn all_suggestions(&self) -> Vec<String> {
        let mut v = self.history_suggestions.clone();
        for s in &self.suggestions {
            if !v.contains(s) {
                v.push(s.clone());
            }
        }
        v.truncate(14);
        v
    }

    fn update_suggestions(&mut self, q: String, cx: &mut Context<Self>) {
        self.show_suggestions = true;
        self.history_suggestions = store::search_history(&q, if q.is_empty() { 10 } else { 4 });
        self.suggestion_serial += 1;
        let serial = self.suggestion_serial;
        if q.trim().is_empty() || q.contains("youtu") {
            self.suggestions.clear();
            cx.notify();
            return;
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(150)).await;
            let still = this.update(cx, |a, _| a.suggestion_serial == serial).unwrap_or(false);
            if !still {
                return;
            }
            let res = blocking(move || innertube::suggestions(&q).unwrap_or_default()).await;
            let _ = this.update(cx, |a, cx| {
                if a.suggestion_serial == serial {
                    a.suggestions = res;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn submit_search(&mut self, q: String, window: &mut Window, cx: &mut Context<Self>) {
        let q = q.trim().to_string();
        if q.is_empty() {
            return;
        }
        self.show_suggestions = false;
        self.sel_suggestion = None;
        self.search.update(cx, |s, cx| s.set_value(q.clone(), window, cx));
        window.focus(&self.focus, cx);
        // Direct links
        if let Some(r) = innertube::parse_youtube_url(&q) {
            let route = match r {
                innertube::ResolvedUrl::Video(id) => {
                    let t = q.split(['?', '&']).find_map(|kv| kv.strip_prefix("t=")).and_then(|t| t.trim_end_matches('s').parse::<f64>().ok());
                    let list = q.split(['?', '&']).find_map(|kv| kv.strip_prefix("list=")).map(str::to_string);
                    Route::Watch { id, playlist: list, start: t }
                }
                innertube::ResolvedUrl::Channel(id) => Route::Channel(id),
                innertube::ResolvedUrl::Playlist(id) => Route::Playlist(id),
            };
            self.go(route, window, cx);
            return;
        }
        if q.contains("youtube.com/") || q.starts_with('@') {
            let url = if q.starts_with('@') { format!("https://www.youtube.com/{q}") } else { q.clone() };
            cx.spawn_in(window, async move |this, cx| {
                let r = blocking(move || innertube::resolve_url(&url)).await;
                let _ = this.update_in(cx, |a, window, cx| match r {
                    Ok(innertube::ResolvedUrl::Channel(id)) => a.go(Route::Channel(id), window, cx),
                    Ok(innertube::ResolvedUrl::Playlist(id)) => a.go(Route::Playlist(id), window, cx),
                    Ok(innertube::ResolvedUrl::Video(id)) => a.go(Route::Watch { id, playlist: None, start: None }, window, cx),
                    Err(e) => toast(cx, tf!("Could not open link: {0}", crate::ui::friendly_error(&e.to_string()))),
                });
            })
            .detach();
            return;
        }
        store::search_history_add(&q);
        self.go(Route::Search(q), window, cx);
    }

    /// Reloads the current page (the watch page keeps the player going).
    pub fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.set_global(OpenMenu(None));
        if let Route::Watch { id, playlist, .. } = self.route.clone() {
            let t = player(cx).read(cx).time;
            self.route = Route::Watch { id, playlist, start: Some(t) };
        }
        self.page = build_page(&self.route, window, cx);
        cx.notify();
    }

    fn render_dl_button(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = pal(cx);
        let (active, prog) = crate::downloads::summary(cx);
        let open = self.dl_panel;
        let mut btn = div()
            .id("dl")
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size_10()
            .rounded_full()
            .cursor_pointer()
            .when(open, |d| d.bg(p.hover))
            .hover(move |s| s.bg(p.hover))
            .on_click(cx.listener(|this, _, _, cx| {
                this.dl_panel ^= true;
                cx.notify();
            }));
        if active > 0 {
            btn = btn
                .child(
                    icon("arrow-down-to-line").size_5().text_color(p.accent).with_animation(
                        "dl-bob",
                        Animation::new(std::time::Duration::from_millis(1100)).repeat().with_easing(pulsating_between(0.35, 1.0)),
                        |svg, d| svg.opacity(d),
                    ),
                )
                // progress track under the icon
                .child(
                    div()
                        .absolute()
                        .left(px(9.))
                        .right(px(9.))
                        .bottom(px(5.))
                        .h(px(3.))
                        .rounded_full()
                        .bg(p.border)
                        .child(div().h_full().rounded_full().bg(p.accent).w(relative(prog.clamp(0.04, 1.0)))),
                )
                .child(
                    div()
                        .absolute()
                        .top(px(1.))
                        .right(px(0.))
                        .min_w(px(16.))
                        .h(px(16.))
                        .px(px(4.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(p.accent)
                        .text_size(px(10.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(white())
                        .child(active.to_string())
                        .with_animation(
                            SharedString::from(format!("dl-badge-{active}")),
                            Animation::new(std::time::Duration::from_millis(350)).with_easing(ease_out_quint()),
                            |d, t| d.opacity(t),
                        ),
                );
        } else {
            btn = btn.child(icon("download").text_color(p.text));
        }
        btn.into_any_element()
    }

    fn render_dl_panel(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.dl_panel {
            return None;
        }
        use crate::downloads::{self, JobStatus};
        let p = pal(cx);
        let radius = rems(0.375 * thumbnail_corner_scale());
        let mut jobs = cx.try_global::<downloads::Downloads>().map(|d| d.jobs.lock().clone()).unwrap_or_default();
        jobs.reverse();
        let small_btn = |id: SharedString, ic: &'static str, tip: &'static str| {
            let _ = tip;
            div()
                .id(id)
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size_7()
                .rounded_full()
                .cursor_pointer()
                .hover(move |s| s.bg(p.hover))
                .child(icon(ic).size_4().text_color(p.text2))
        };
        let mut list = div().id("dlp-list").flex().flex_col().max_h(px(420.)).overflow_y_scroll().py_1();
        if jobs.is_empty() {
            list = list.child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_2()
                    .py_8()
                    .child(icon("download").size_8().text_color(p.text3))
                    .child(div().text_sm().text_color(p.text2).child(t("No downloads yet"))),
            );
        }
        for j in jobs.iter().take(50) {
            let id = j.id;
            let title = if j.video.title.is_empty() { j.video.id.clone() } else { j.video.title.clone() };
            let (line, color, running) = match &j.status {
                JobStatus::Queued => (t("Waiting…").to_string(), p.text2, true),
                JobStatus::Running => (format!("{:.0}%{}", j.progress * 100.0, j.detail.split("at").nth(1).map(|s| format!(", {}", s.trim())).unwrap_or_default()), p.text2, true),
                JobStatus::Done(path) => (
                    std::fs::metadata(path).map(|m| tf!("{0} MB, {1}", format_args!("{:.1}", m.len() as f64 / 1e6), j.format)).unwrap_or_else(|_| t("File missing").into()),
                    p.text2,
                    false,
                ),
                JobStatus::Failed(e) => (tf!("Failed: {0}", e), rgb(0xff4e45).into(), false),
                JobStatus::Cancelled => (t("Cancelled").into(), p.text2, false),
            };
            let done_path = if let JobStatus::Done(pth) = &j.status { Some(pth.clone()) } else { None };
            let open_path = done_path.clone();
            let mut row = div()
                .id(SharedString::from(format!("dlp-{id}")))
                .flex()
                .items_center()
                .gap_3()
                .px_3()
                .py_2()
                .mx_1()
                .rounded_lg()
                .hover(move |s| s.bg(p.hover))
                .when(open_path.is_some(), |d| d.cursor_pointer())
                .on_click(move |_, _, cx| {
                    if let Some(pth) = &open_path {
                        downloads::open_file(pth, cx);
                    }
                })
                .child(
                    div()
                        .flex_none()
                        .w(px(72.))
                        .h(px(40.))
                        .rounded(radius)
                        .overflow_hidden()
                        .bg(p.chip)
                        .child(img(j.video.thumbnail.clone()).size_full().aspect_ratio(72. / 40.).rounded(radius).object_fit(ObjectFit::Cover)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap_0p5()
                        .child(div().text_sm().font_weight(FontWeight::MEDIUM).text_color(p.text).truncate().child(title))
                        .child(div().text_xs().text_color(color).truncate().child(line))
                        .when(running, |d| {
                            d.child(
                                div()
                                    .mt_1()
                                    .h(px(3.))
                                    .w_full()
                                    .rounded_full()
                                    .bg(p.border)
                                    .child(div().h_full().rounded_full().bg(p.accent).w(relative(j.progress.clamp(0.02, 1.0)))),
                            )
                        }),
                );
            if running {
                row = row.child(small_btn(SharedString::from(format!("dlp-c-{id}")), "x", "Cancel").on_click(move |_, _, cx| {
                    cx.stop_propagation();
                    downloads::cancel(id, cx)
                }));
            } else {
                if let Some(pth) = done_path.clone() {
                    row = row.child(small_btn(SharedString::from(format!("dlp-f-{id}")), "folder-open", t("Show in folder")).on_click(move |_, _, cx| {
                        cx.stop_propagation();
                        reveal_in_folder(&pth, cx);
                    }));
                    row = row.child(small_btn(SharedString::from(format!("dlp-d-{id}")), "trash-2", t("Delete file")).on_click(move |_, _, cx| {
                        cx.stop_propagation();
                        downloads::delete_file(id, cx)
                    }));
                }
                row = row.child(small_btn(SharedString::from(format!("dlp-r-{id}")), "x", t("Remove from list")).on_click(move |_, _, cx| {
                    cx.stop_propagation();
                    downloads::remove(id, cx)
                }));
            }
            list = list.child(row);
        }
        let footer_btn = |id: &'static str, label: &'static str| {
            div()
                .id(id)
                .px_3()
                .py_1p5()
                .rounded_full()
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.link)
                .cursor_pointer()
                .hover(move |s| s.bg(p.hover))
                .child(t(label))
        };
        let has_finished = jobs.iter().any(|j| !matches!(j.status, JobStatus::Running | JobStatus::Queued));
        Some(
            deferred(
                div()
                    .absolute()
                    .inset_0()
                    .child(
                        div().id("dlp-scrim").absolute().inset_0().occlude().on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.dl_panel = false;
                                cx.notify();
                            }),
                        ),
                    )
                    .child(
                        div()
                            .id("dlp")
                            .occlude()
                            .absolute()
                            .top(px(52.))
                            .right(px(150.))
                            .w(px(400.))
                            .rounded_xl()
                            .bg(p.surface2)
                            .border_1()
                            .border_color(p.border)
                            .shadow_2xl()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .px_4()
                                    .pt_3()
                                    .pb_2()
                                    .child(div().text_base().font_weight(FontWeight::SEMIBOLD).text_color(p.text).child(t("Downloads")))
                                    .when(has_finished, |d| {
                                        d.child(footer_btn("dlp-clear", "Clear list").on_click(|_, _, cx| downloads::clear_history(cx)))
                                    }),
                            )
                            .child(list)
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .px_2()
                                    .py_2()
                                    .border_t_1()
                                    .border_color(p.border)
                                    .child(footer_btn("dlp-folder", "Open folder").on_click(|_, _, _| {
                                        let d = store::settings_snapshot().download_dir.clone();
                                        let _ = std::fs::create_dir_all(&d);
                                        let _ = open::that(d);
                                    }))
                                    .child(footer_btn("dlp-page", "Open downloads page").on_click(cx.listener(|this, _, window, cx| {
                                        this.dl_panel = false;
                                        this.go(Route::Downloads, window, cx)
                                    }))),
                            ),
                    ),
            )
            .with_priority(3)
            .into_any_element(),
        )
    }

    // ───── keyboard ─────

    fn capture_fullscreen_escape(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if ev.keystroke.key == "escape"
            && cx.global::<UiState>().fullscreen
            && !self.dl_panel
            && self.dialog.is_none()
            && cx.global::<OpenMenu>().0.is_none()
        {
            exit_fullscreen(window, cx);
            cx.stop_propagation();
        }
    }

    fn on_key_up(&mut self, ev: &KeyUpEvent, _window: &mut Window, cx: &mut Context<Self>) {
        if ev.keystroke.key != "space" || !std::mem::take(&mut self.space_down) {
            return;
        }
        player(cx).update(cx, |pl, cx| {
            if pl.boost.is_some() {
                pl.end_boost();
            } else {
                pl.toggle_pause(cx);
            }
            cx.notify();
        });
    }

    fn on_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let search_focused = self.search.read(cx).focus_handle(cx).is_focused(window);
        let dialog_focused = self.dialog_input.read(cx).focus_handle(cx).is_focused(window);
        let k = shortcut_key(&ev.keystroke.key);
        let m = &ev.keystroke.modifiers;
        if k == "f5" || (m.control && k == "r" && !search_focused && !dialog_focused) {
            self.refresh(window, cx);
            return;
        }
        // tabs: Ctrl+T new, Ctrl+W close, Ctrl+Tab / Ctrl+Shift+Tab next / previous, Ctrl+1..9 pick
        if m.control && !m.alt {
            match k {
                "t" if !m.shift => {
                    self.new_tab(Route::Home, true, window, cx);
                    return;
                }
                "w" if !m.shift && self.tabs.len() > 1 => {
                    self.close_tab(self.active_tab, window, cx);
                    return;
                }
                "tab" => {
                    self.cycle_tab(if m.shift { -1 } else { 1 }, window, cx);
                    return;
                }
                "pageup" | "pagedown" if self.tabs.len() > 1 => {
                    self.cycle_tab(if k == "pageup" { -1 } else { 1 }, window, cx);
                    return;
                }
                d if self.tabs.len() > 1 && matches!(d, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9") => {
                    let n: usize = d.parse().unwrap_or(1);
                    // Ctrl+9 is the last tab, as in browsers
                    let i = if n == 9 { self.tabs.len() - 1 } else { (n - 1).min(self.tabs.len() - 1) };
                    self.switch_tab(i, window, cx);
                    return;
                }
                _ => {}
            }
        }
        if k == "escape" && self.dl_panel {
            self.dl_panel = false;
            cx.notify();
            return;
        }
        if k == "escape" {
            if self.dialog.is_some() {
                self.dialog = None;
                cx.notify();
                return;
            }
            if cx.global::<OpenMenu>().0.is_some() {
                cx.set_global(OpenMenu(None));
                cx.notify();
                return;
            }
            // the player's gear menu, like youtube.com: Esc closes it and stays on the video
            if self.main_view.update(cx, |v, cx| v.close_menu(cx)) || self.mini_view.update(cx, |v, cx| v.close_menu(cx)) {
                cx.notify();
                return;
            }
            if search_focused {
                self.show_suggestions = false;
                window.focus(&self.focus, cx);
                cx.notify();
                return;
            }
            if !dialog_focused && !self.history.is_empty() {
                self.back(window, cx);
                cx.stop_propagation();
                return;
            }
        }
        if search_focused || dialog_focused {
            if search_focused && (k == "down" || k == "up") {
                let n = self.all_suggestions().len();
                if n > 0 {
                    self.sel_suggestion = Some(match (self.sel_suggestion, k) {
                        (None, "down") => 0,
                        (None, _) => n - 1,
                        (Some(i), "down") => (i + 1) % n,
                        (Some(i), _) => (i + n - 1) % n,
                    });
                    cx.notify();
                }
            }
            return;
        }
        if m.alt && k == "left" {
            self.back(window, cx);
            return;
        }
        if m.alt && k == "right" {
            self.forward(window, cx);
            return;
        }
        if m.control && (k == "l" || k == "k") || k == "/" {
            let fh = self.search.read(cx).focus_handle(cx);
            window.focus(&fh, cx);
            return;
        }
        // Ctrl+Left / Ctrl+Right: previous / next chapter (not while typing)
        if m.control && !m.shift && (k == "left" || k == "right") && window.focused(cx).map(|f| f == self.focus).unwrap_or(true) {
            let p = player(cx);
            if p.read(cx).video.is_some() {
                p.update(cx, |pl: &mut Player, cx| {
                    if pl.seek_chapter(if k == "right" { 1 } else { -1 }) {
                        cx.notify();
                    }
                });
            }
            return;
        }
        if m.control || m.platform || m.alt {
            return;
        }
        if matches!(self.route, Route::Shorts(_)) {
            if let Some(page) = self.page.clone().downcast::<shorts::ShortsPage>().ok() {
                if k == "down" || k == "up" {
                    page.update(cx, |s, cx| s.step(if k == "down" { 1 } else { -1 }, cx));
                    return;
                }
            }
        }
        // typing in a text field (chat, filters, channel search...) isn't a shortcut
        if window.focused(cx).map(|f| f != self.focus).unwrap_or(false) {
            return;
        }
        // scrolling from the keyboard: PageUp/PageDown everywhere; the arrows,
        // Home/End and Space too on pages without a big player (on the watch page
        // they seek, change the volume and pause)
        let watching = matches!(self.route, Route::Watch { .. } | Route::Shorts(_));
        let scroll_key = matches!(k, "pageup" | "pagedown")
            || (!watching && matches!(k, "up" | "down" | "home" | "end"))
            || (!watching && k == "space" && player(cx).read(cx).video.is_none());
        if scroll_key && crate::ui::widgets::scroll_page_key(k, m.shift, window) {
            return;
        }
        let p = player(cx);
        if p.read(cx).video.is_none() {
            return;
        }
        let step = store::settings_snapshot().seek_step;
        let playback_key = match ev.keystroke.key_char.as_deref() {
            Some(key @ ("-" | "+" | "<" | ">")) => key,
            _ => k,
        };
        let held = ev.is_held;
        if k == "space" {
            self.space_down = true;
        }
        let handled = p.update(cx, |pl: &mut Player, cx| {
            let handled = match (playback_key, m.shift) {
                ("space", _) => {
                    // acted on at release (tap) or while held (2x)
                    if held {
                        pl.start_boost(cx);
                        cx.notify();
                    }
                    true
                }
                ("k", false) => {
                    pl.toggle_pause(cx);
                    true
                }
                ("i", true) => {
                    pl.show_stats = !pl.show_stats;
                    cx.notify();
                    true
                }
                ("j", false) => {
                    pl.seek_by(-10.0);
                    true
                }
                ("l", false) => {
                    pl.seek_by(10.0);
                    true
                }
                ("left" | "right", _) => {
                    let before = pl.time;
                    pl.seek_by(if k == "left" { -step } else { step });
                    pl.show_keyboard_feedback(KeyboardFeedback::Seek(pl.time - before), cx);
                    true
                }
                ("up" | "down", _) => {
                    let delta = if k == "up" { 5.0 } else { -5.0 };
                    pl.set_volume(pl.volume + delta);
                    pl.show_keyboard_feedback(KeyboardFeedback::Volume(pl.volume), cx);
                    true
                }
                ("m", false) => {
                    pl.toggle_mute();
                    true
                }
                ("c", false) => {
                    pl.toggle_captions(cx);
                    true
                }
                (",", false) if pl.paused => {
                    pl.frame_step(false);
                    true
                }
                (".", false) if pl.paused => {
                    pl.frame_step(true);
                    true
                }
                ("," | "." | "=", true) | ("<" | ">" | "-" | "+", _) => {
                    pl.step_speed(matches!(playback_key, "." | "=" | ">" | "+"));
                    crate::ui::toast(cx, tf!("Speed {0}x", format_args!("{:.2}", pl.speed)));
                    true
                }
                ("home", _) => {
                    pl.seek_to(0.0);
                    true
                }
                ("end", _) => {
                    let d = pl.duration;
                    pl.seek_to(d - 1.0);
                    true
                }
                (d, false) if d.len() == 1 && d.chars().all(|c| c.is_ascii_digit()) => {
                    let n: f64 = d.parse().unwrap();
                    let dur = pl.duration;
                    pl.seek_interactive(dur * n / 10.0);
                    true
                }
                ("a", false) => {
                    let a = !pl.audio_only;
                    pl.set_audio_only(a, cx);
                    true
                }
                // aspect ratio: Original, Auto, Zoom to fill, Stretch, 21:9...
                ("z", false) => {
                    let next = crate::player::aspect::next_mode(&store::settings_snapshot().aspect_mode);
                    crate::player::view::set_aspect_mode(next, cx);
                    crate::ui::toast(cx, tf!("Aspect ratio: {0}", t(crate::player::aspect::label(next))));
                    true
                }
                _ => false,
            };
            cx.notify();
            handled
        });
        if handled {
            return;
        }
        match (k, m.shift) {
            ("f", false) => toggle_fullscreen(window, cx),
            ("'", _) => toggle_windowed_fullscreen(window, cx),
            ("t", false) => toggle_theater_mode(cx),
            ("i", false) => {
                if matches!(self.route, Route::Watch { .. } | Route::Shorts(_)) {
                    if self.history.is_empty() {
                        self.go(Route::Home, window, cx);
                    } else {
                        self.back(window, cx);
                    }
                } else if let Some(v) = p.read(cx).video.clone() {
                    let route = if v.is_short && !store::settings_snapshot().shorts_in_player {
                        Route::Shorts(Some(v.id))
                    } else {
                        Route::Watch { id: v.id, playlist: None, start: None }
                    };
                    self.go(route, window, cx);
                }
            }
            ("n", true) => play_next(window, cx),
            ("p", true) => play_previous(window, cx),
            _ => {}
        }
    }

    // ───── chrome ─────

    fn render_topbar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        localize_placeholder(&self.search, "Search or paste a YouTube link", window, cx);
        let p = pal(cx);
        let can_back = !self.history.is_empty();
        let suggestions = if self.show_suggestions { self.all_suggestions() } else { Vec::new() };
        let hist: std::collections::HashSet<String> = self.history_suggestions.iter().cloned().collect();
        let sel = self.sel_suggestion;
        let maximized = window.is_maximized();
        let bar = div()
            .id("topbar")
            .flex()
            .flex_none()
            .items_center()
            .h(px(56.))
            .pl_4()
            .bg(p.bg)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(icon_button("menu", "menu", cx).on_click(cx.listener(|this, _, _, cx| {
                        if matches!(this.route, Route::Watch { .. }) {
                            this.drawer_open ^= true;
                        } else {
                            cx.global_mut::<UiState>().sidebar_open ^= true;
                        }
                        cx.refresh_windows();
                    })))
                    .child(
                        icon_button("back", "arrow-left", cx)
                            .when(!can_back, |d| d.opacity(0.35))
                            .on_click(cx.listener(|this, _, window, cx| this.back(window, cx))),
                    )
                    .child(icon_button("refresh", "rotate-cw", cx).on_click(cx.listener(|this, _, window, cx| this.refresh(window, cx))))
                    .child(
                        div()
                            .id("logo")
                            .flex()
                            .items_center()
                            .gap_1()
                            .ml_2()
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, window, cx| this.go(Route::Home, window, cx)))
                            .child(crate::ui::logo(px(28.)))
                            .child(crate::ui::wordmark(cx)),
                    ),
            )
            // Native caption hit testing must leave the controls clickable.
            .child(drag_gap("drag-l").flex_1().min_w(px(24.)))
            .child(
                div()
                    .relative()
                    .flex()
                    .items_center()
                    // YouTube-width search box that gives way on narrow windows
                    .flex_shrink(1.)
                    .min_w(px(220.))
                    .w(px(640.))
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .h_10()
                            .items_center()
                            .pl_4()
                            .rounded_l_full()
                            .border_1()
                            .border_color(p.border)
                            .bg(if p.dark { rgb(0x121212).into() } else { p.bg })
                            .child(Input::new(&self.search).appearance(false).cleanable(true)),
                    )
                    .child(
                        div()
                            .id("search-btn")
                            .flex()
                            .items_center()
                            .justify_center()
                            .w(px(64.))
                            .h_10()
                            .rounded_r_full()
                            .border_1()
                            .border_l_0()
                            .border_color(p.border)
                            .bg(p.chip)
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.hover))
                            .child(icon("search").text_color(p.text))
                            .on_click(cx.listener(|this, _, window, cx| {
                                let q = this.search.read(cx).value().to_string();
                                this.submit_search(q, window, cx);
                            })),
                    )
                    .when(!suggestions.is_empty(), |d| {
                        d.child(
                            deferred(
                                div()
                                    .id("suggestions")
                                    .when(cfg!(target_os = "linux"), |d| d.occlude())
                                    .absolute()
                                    .top(px(44.))
                                    .left_0()
                                    .right(px(64.))
                                    .py_2()
                                    .rounded_xl()
                                    .bg(p.surface2)
                                    .border_1()
                                    .border_color(p.border)
                                    .shadow_lg()
                                    .children(suggestions.into_iter().enumerate().map(|(i, s)| {
                                        let is_hist = hist.contains(&s);
                                        let s2 = s.clone();
                                        let s3 = s.clone();
                                        div()
                                            .id(SharedString::from(format!("sug-{i}")))
                                            .flex()
                                            .items_center()
                                            .gap_3()
                                            .px_4()
                                            .py_1p5()
                                            .cursor_pointer()
                                            .when(sel == Some(i), |d| d.bg(p.hover))
                                            .hover(move |st| st.bg(p.hover))
                                            .child(icon(if is_hist { "history" } else { "search" }).size_4().text_color(p.text2))
                                            .child(div().flex_1().text_color(p.text).font_weight(FontWeight::MEDIUM).child(s))
                                            .when(is_hist, |d| {
                                                d.child(
                                                    div()
                                                        .id(SharedString::from(format!("sugx-{i}")))
                                                        .text_xs()
                                                        .text_color(p.link)
                                                        .child(t("Remove"))
                                                        .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                                                            cx.stop_propagation();
                                                            store::search_history_remove(&s3);
                                                            let q = this.search.read(cx).value().to_string();
                                                            this.update_suggestions(q, cx);
                                                        })),
                                                )
                                            })
                                            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, window, cx| {
                                                this.submit_search(s2.clone(), window, cx);
                                            }))
                                    })),
                            )
                            .with_priority(2),
                        )
                    }),
            )
            .child(drag_gap("drag-r").flex_1().min_w(px(24.)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(self.render_dl_button(cx))
                    .child(icon_button("settings", "settings", cx).on_click(cx.listener(|this, _, window, cx| this.go(Route::Settings, window, cx))))
                    .child(self.account_button(cx))
                    .child(drag_gap("drag-c").w_3())
                    .child(window_controls(maximized, cx)),
            );
        #[cfg(target_os = "linux")]
        let bar = super::topbar_drag::wrap(bar, self.search.clone(), window, cx);
        bar
    }

    fn sync_account_playlists(&mut self, cx: &mut Context<Self>) {
        let session = auth::session_identity();
        let unchanged = match (&self.yt_playlist_session, &session) {
            (Some(old), Some(new)) => std::sync::Arc::ptr_eq(old, new),
            (None, None) => true,
            _ => false,
        };
        if unchanged {
            return;
        }
        self.yt_playlists = None;
        self.favorite_membership = None;
        self.yt_playlist_session = session.clone();
        let Some(session) = session else { return };
        cx.spawn(async move |this, cx| {
            let list = blocking(auth::my_playlists).await.unwrap_or_default();
            let _ = this.update(cx, |a, cx| {
                if auth::is_current_session(&session) {
                    a.yt_playlists = Some(list);
                    cx.notify();
                }
            });
        }).detach();
    }

    fn sync_favorite_membership(&mut self, cx: &mut Context<Self>) {
        let Some(Dialog::SaveToPlaylist(video)) = &self.dialog else {
            self.favorite_membership = None;
            return;
        };
        let Some(playlist) = self.yt_playlists.as_deref().and_then(account_favorites) else { return };
        if self.favorite_membership.as_ref().is_none_or(|favorite| favorite.video != video.id || favorite.playlist != playlist.id) {
            self.update_favorite_membership(None, cx);
        }
    }

    fn update_favorite_membership(&mut self, save: Option<bool>, cx: &mut Context<Self>) {
        let Some(Dialog::SaveToPlaylist(video)) = &self.dialog else { return };
        let Some(playlist) = self.yt_playlists.as_deref().and_then(account_favorites) else { return };
        let Some(session) = self.yt_playlist_session.clone() else { return };
        let (playlist, video) = (playlist.id.clone(), video.id.clone());
        let request = std::sync::Arc::new(());
        self.favorite_membership = Some(FavoriteMembership {
            playlist: playlist.clone(),
            video: video.clone(),
            contains: save.map(|value| !value),
            pending: true,
            request: request.clone(),
        });
        cx.notify();
        cx.spawn(async move |this, cx| {
            let (pid, vid, account) = (playlist.clone(), video.clone(), session.clone());
            let result = blocking(move || match save {
                Some(saved) => auth::set_account_playlist_saved(&account, &pid, &vid, saved).map(|()| saved),
                None => auth::account_playlist_contains(&account, &pid, &vid),
            }).await;
            let _ = this.update(cx, |a, cx| {
                if !auth::is_current_session(&session) { return; }
                let Some(favorite) = a.favorite_membership.as_mut().filter(|f| std::sync::Arc::ptr_eq(&f.request, &request)) else { return; };
                favorite.pending = false;
                match result {
                    Ok(saved) => {
                        favorite.contains = Some(saved);
                        if save.is_some() {
                            toast(cx, t(if saved { "Added to YouTube Favorites" } else { "Removed from YouTube Favorites" }));
                        }
                    }
                    Err(_) if save.is_some() => toast(cx, t("Couldn't update YouTube Favorites")),
                    Err(_) => {}
                }
                cx.notify();
            });
        }).detach();
    }

    /// The sidebar's lists, read from the database only after something was written
    /// (the sidebar is drawn on every shell render).
    fn sidebar_data(&mut self) -> SidebarData {
        let key = store::generation();
        match &self.sidebar_cache {
            Some(c) if c.key == key => c.clone(),
            _ => {
                let d = SidebarData {
                    key,
                    playlists: store::playlists().into_iter().filter(|p| p.protected).collect(),
                    subs: store::subscriptions(),
                };
                self.sidebar_cache = Some(d.clone());
                d
            }
        }
    }

    fn render_sidebar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = pal(cx);
        let ui = *cx.global::<UiState>();
        let route = self.route.clone();
        let is_watch = matches!(route, Route::Watch { .. });
        let s = store::settings_snapshot();
        if !ui.sidebar_open && !is_watch {
            // compact rail
            let rail = |id: &'static str, ic: &'static str, label: &'static str, r: Route, active: bool, cx: &mut Context<Self>| {
                div()
                    .id(id)
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_1p5()
                    .py_3p5()
                    .w_full()
                    .px_1()
                    .rounded_xl()
                    .cursor_pointer()
                    .when(active, |d| d.bg(p.chip))
                    .hover(move |s| s.bg(p.hover))
                    .child(icon(ic).size_5().text_color(if active { p.accent } else { p.text }))
                    .child(div().w_full().truncate().text_center().text_size(px(10.)).text_color(p.text).child(label))
                    .on_click(cx.listener(move |this, _, window, cx| this.go(r.clone(), window, cx)))
            };
            return div()
                .flex()
                .flex_col()
                .flex_none()
                .gap_1()
                .w(px(COLLAPSED_SIDEBAR_WIDTH))
                .px_1()
                .pt_1()
                .child(rail("r-home", "house", "Home", Route::Home, route == Route::Home, cx))
                .when(!s.hide_shorts, |d| d.child(rail("r-shorts", "zap", "Shorts", Route::Shorts(None), matches!(route, Route::Shorts(_)), cx)))
                .child(rail("r-subs", "tv", "Subscriptions", Route::Subscriptions, route == Route::Subscriptions, cx))
                .child(rail("r-you", "circle-user", "You", Route::Library, route == Route::Library, cx))
                .child(rail("r-dl", "download", "Downloads", Route::Downloads, route == Route::Downloads, cx))
                .into_any_element();
        }
        // one row: icon (or avatar) + label, YouTube-like density
        let row = |id: SharedString, lead: AnyElement, label: String, active: bool| {
            div()
                .id(id)
                .flex()
                .flex_none()
                .items_center()
                .gap_5()
                .px_3()
                .h(px(38.))
                .rounded_lg()
                .cursor_pointer()
                .text_sm()
                .text_color(p.text)
                .when(active, |d| d.bg(p.chip).font_weight(FontWeight::MEDIUM))
                .hover(move |s| s.bg(p.hover))
                .child(div().flex().flex_none().items_center().justify_center().size(px(24.)).child(lead))
                .child(div().flex_1().min_w_0().truncate().child(label))
        };
        let ic = |name: &str, active: bool| -> AnyElement {
            icon(name).size_5().text_color(if active { p.accent } else { p.text }).into_any_element()
        };
        let entry = |id: &'static str, name: &'static str, label: &str, r: Route, active: bool, cx: &mut Context<Self>| {
            row(id.into(), ic(name, active), t(label).to_string(), active)
                .on_click(cx.listener(move |this, _, window, cx| this.go(r.clone(), window, cx)))
        };
        let heading = |title: &str| {
            div()
                .flex()
                .items_center()
                .gap_1()
                .px_3()
                .pt_1()
                .pb_1()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.text)
                .child(t(title).to_string())
        };
        let sep = || div().flex_none().mx_3().my_3().h(px(1.)).bg(p.border);

        let mut col = div()
            .id("sidebar")
            .flex()
            .flex_col()
            .flex_none()
            .w(px(232.))
            .h_full()
            .px_2()
            .pt_1()
            .pb_4()
            .overflow_y_scroll()
            .child(entry("s-home", "house", "Home", Route::Home, route == Route::Home, cx))
            .when(!s.hide_shorts, |d| d.child(entry("s-shorts", "zap", "Shorts", Route::Shorts(None), matches!(route, Route::Shorts(_)), cx)))
            .child(entry("s-subs", "tv", "Subscriptions", Route::Subscriptions, route == Route::Subscriptions, cx))
            .child(sep())
            .child(
                heading("You").id("s-you").cursor_pointer().rounded_lg().h(px(38.)).hover(move |s| s.bg(p.hover)).child(icon("chevron-right").size_4().text_color(p.text)).on_click(
                    cx.listener(|this, _, window, cx| this.go(Route::Library, window, cx)),
                ),
            )
            .child(entry("s-hist", "history", "History", Route::History, route == Route::History, cx))
            .child(entry("s-pl", "list-video", "Playlists", Route::Library, route == Route::Library, cx));
        let SidebarData { playlists, subs, .. } = self.sidebar_data();
        let account = self.yt_playlist_session.is_some();
        let favorites = self.yt_playlists.as_deref().and_then(account_favorites);
        for pl in playlists {
            let watch_later = pl.name == "Watch later";
            let name = if watch_later { "clock" } else { "bookmark" };
            let target = match (watch_later, account, favorites) {
                (true, true, _) => Route::Playlist("WL".into()),
                (false, true, Some(playlist)) if pl.name == "Favorites" => Route::Playlist(playlist.id.clone()),
                _ => Route::LocalPlaylist(pl.id),
            };
            let active = route == target;
            col = col.child(
                row(SharedString::from(format!("s-lp-{}", pl.id)), ic(name, active), t(&pl.name).to_string(), active)
                    .on_click(cx.listener(move |this, _, window, cx| this.go(target.clone(), window, cx))),
            );
        }
        if account {
            let liked = Route::Playlist("LL".into());
            let active = route == liked;
            col = col.child(entry("s-account-liked", "thumbs-up", "Liked videos", liked, active, cx));
        }
        col = col.child(entry("s-dl", "download", "Downloads", Route::Downloads, route == Route::Downloads, cx));

        if !subs.is_empty() {
            const SHOWN: usize = 7;
            col = col.child(sep()).child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .pr_1()
                    .child(heading("Subscriptions"))
                    .child(
                        div()
                            .id("s-manage")
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .text_xs()
                            .text_color(p.text2)
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.hover).text_color(p.text))
                            .child(t("Manage"))
                            .on_click(cx.listener(|this, _, window, cx| this.go(Route::Channels, window, cx))),
                    ),
            );
            let n = if self.subs_expanded { subs.len() } else { subs.len().min(SHOWN) };
            for sub in subs.iter().take(n) {
                let cid = sub.channel_id.clone();
                let active = route == Route::Channel(cid.clone());
                col = col.child(
                    row(SharedString::from(format!("s-sub-{}", sub.channel_id)), avatar(sub.avatar.as_deref(), px(24.), &sub.name, cx), sub.name.clone(), active)
                        .on_click(cx.listener(move |this, _, window, cx| this.go(Route::Channel(cid.clone()), window, cx))),
                );
            }
            if subs.len() > SHOWN {
                let expanded = self.subs_expanded;
                col = col.child(
                    row(
                        "s-subs-more".into(),
                        icon(if expanded { "chevron-up" } else { "chevron-down" }).size_5().text_color(p.text).into_any_element(),
                        if expanded { t("Show fewer").into() } else { tf!("Show {0} more", subs.len() - SHOWN) },
                        false,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.subs_expanded ^= true;
                        cx.notify();
                    })),
                );
            }
        }
        if !s.hide_explore {
            col = col.child(sep()).child(heading("Explore"));
            let icons = ["music", "gamepad-2", "newspaper", "trophy", "radio", "shirt", "lightbulb"];
            for (i, (name, _)) in innertube::EXPLORE.iter().enumerate() {
                let active = route == Route::Explore(i);
                col = col.child(
                    row(SharedString::from(format!("s-ex-{i}")), ic(icons.get(i).copied().unwrap_or("compass"), active), t(name).to_string(), active)
                        .on_click(cx.listener(move |this, _, window, cx| this.go(Route::Explore(i), window, cx))),
                );
            }
        }
        col = col
            .child(sep())
            .child(entry("s-set", "settings", "Settings", Route::Settings, route == Route::Settings, cx));
        col.into_any_element()
    }

    /// The sidebar as a slide-over on the watch page.
    fn render_drawer(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.drawer_open || !matches!(self.route, Route::Watch { .. }) {
            return None;
        }
        let p = pal(cx);
        let side = self.render_sidebar(cx);
        Some(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom_0()
                .top(px(56.))
                .flex()
                .child(
                    div()
                        .id("drawer")
                        .h_full()
                        .bg(p.bg)
                        .border_r_1()
                        .border_color(p.border)
                        .shadow_2xl()
                        .occlude()
                        .child(side),
                )
                .child(
                    div()
                        .id("drawer-scrim")
                        .flex_1()
                        .h_full()
                        .bg(hsla(0., 0., 0., 0.45))
                        .occlude()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.drawer_open = false;
                            cx.notify();
                        })),
                )
                .into_any_element(),
        )
    }

    fn render_mini_player(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if crate::ui::pip::owner(cx).as_ref() == Some(&player(cx)) || super::music::on(cx) {
            return None;
        }
        let p = pal(cx);
        let pl = player(cx);
        let video = Self::mini_video(pl.read(cx))?.clone();
        if matches!(self.route, Route::Watch { .. } | Route::Shorts(_)) {
            return None;
        }
        let id = video.id.clone();
        let is_short = video.is_short;
        let (right, bottom, w) = self.mini_geom;
        let h = w * 9.0 / 16.0;
        let start = |resize: bool| {
            cx.listener(move |this: &mut Self, ev: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                let (right, bottom, w) = this.mini_geom;
                this.mini_drag = Some(MiniDrag { resize, start: ev.position, right, bottom, w, moved: false });
                cx.notify();
            })
        };
        Some(
            div()
                .absolute()
                .right(px(right))
                .bottom(px(bottom))
                .w(px(w))
                .rounded(crate::player::view::mini_player_radius())
                .overflow_hidden()
                .bg(p.surface2)
                .shadow_2xl()
                .border_1()
                .border_color(p.border)
                // the cards under the mini player must not get its clicks and hovers
                // (a click on the video opened the video beneath it instead)
                .occlude()
                // the video itself is drawn over this slot by `Shell`
                .child(div().w_full().h(px(h)).child(crate::ui::slot::slot_canvas(cx.global::<crate::ui::slot::MiniSlot>().0.clone())))
                .child(
                    div()
                        .id("mini-info")
                        .flex()
                        .flex_col()
                        .px_3()
                        .py_2()
                        // drag to move; a click without dragging opens the video
                        .cursor_grab()
                        .on_mouse_down(MouseButton::Left, start(false))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if std::mem::take(&mut this.mini_dragged) {
                                return;
                            }
                            let route = if is_short && !store::settings_snapshot().shorts_in_player {
                                Route::Shorts(Some(id.clone()))
                            } else {
                                Route::Watch { id: id.clone(), playlist: None, start: None }
                            };
                            this.go(route, window, cx)
                        }))
                        .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(p.text).truncate().child(video.title.clone()))
                        .child(div().text_xs().text_color(p.text2).truncate().child(video.channel_name.clone())),
                )
                // resize from the top and left edges (the player is anchored bottom-right);
                // thin strips, so the player's own buttons stay clickable
                .child(deferred(div().id("mini-resize-top").absolute().top_0().left_0().right_0().h(px(6.)).cursor(CursorStyle::ResizeUpDown).on_mouse_down(MouseButton::Left, start(true))))
                .child(deferred(div().id("mini-resize-left").absolute().top_0().left_0().bottom_0().w(px(6.)).cursor(CursorStyle::ResizeLeftRight).on_mouse_down(MouseButton::Left, start(true))))
                .child(deferred(div().id("mini-resize-corner").absolute().top_0().left_0().size(px(12.)).cursor(CursorStyle::ResizeUpLeftDownRight).on_mouse_down(MouseButton::Left, start(true))))
                .into_any_element(),
        )
    }

    /// While the mini player is dragged: a layer over the whole window that follows
    /// the pointer (so nothing underneath reacts) and ends the drag on release.
    fn render_mini_drag(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.mini_drag.as_ref()?;
        Some(
            // deferred: above the mini player's video, which `Shell` draws over this view
            deferred(div()
                .id("mini-drag")
                .absolute()
                .inset_0()
                .occlude()
                .cursor(if self.mini_drag.as_ref().is_some_and(|d| d.resize) { CursorStyle::ResizeUpLeftDownRight } else { CursorStyle::ClosedHand })
                .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, window, cx| {
                    let Some(d) = this.mini_drag.as_mut() else { return };
                    if ev.pressed_button != Some(MouseButton::Left) {
                        this.end_mini_drag(cx);
                        return;
                    }
                    let dx: f32 = (ev.position.x - d.start.x).into();
                    let dy: f32 = (ev.position.y - d.start.y).into();
                    if dx.abs() + dy.abs() > 4.0 {
                        d.moved = true;
                    }
                    let vp = window.viewport_size();
                    let (vw, vh): (f32, f32) = (vp.width.into(), vp.height.into());
                    let (right, bottom, w) = if d.resize {
                        // the edge moved furthest decides (the top edge in width units)
                        let delta = if dx.abs() >= (dy * 16.0 / 9.0).abs() { dx } else { dy * 16.0 / 9.0 };
                        let w = (d.w - delta).clamp(MINI_MIN_W, (vw - d.right - 8.0).max(MINI_MIN_W).min(MINI_MAX_W));
                        (d.right, d.bottom, w)
                    } else {
                        (d.right - dx, d.bottom - dy, d.w)
                    };
                    this.mini_geom = clamp_mini((right, bottom, w), vw, vh);
                    cx.notify();
                }))
                .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, cx| this.end_mini_drag(cx)))
                .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _, _, cx| this.end_mini_drag(cx)))
                )
                .into_any_element(),
        )
    }

    fn end_mini_drag(&mut self, cx: &mut Context<Self>) {
        if let Some(d) = self.mini_drag.take() {
            self.mini_dragged = d.moved;
            let (r, b, w) = self.mini_geom;
            store::kv_set("mini_geom", &format!("{r:.0},{b:.0},{w:.0}"));
        }
        cx.notify();
    }

    fn render_menu(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = pal(cx);
        let (pos, content) = cx.global::<OpenMenu>().0.clone()?;
        if let MenuContent::Player(items) = content {
            return Some(player_menu(pos, items));
        }
        let body = match content {
            MenuContent::View(view) => view.into_any_element(),
            MenuContent::Player(_) => unreachable!(),
            MenuContent::Items(items) => div()
                .children(items.into_iter().enumerate().map(|(i, it)| {
                    let act = it.action.clone();
                    div()
                        .id(SharedString::from(format!("mi-{i}")))
                        .flex()
                        .items_center()
                        .gap_4()
                        .px_4()
                        .h_9()
                        .cursor_pointer()
                        .text_sm()
                        .text_color(p.text)
                        .hover(move |s| s.bg(p.hover))
                        .child(icon(it.icon).size_5().text_color(p.text))
                        .child(it.label.clone())
                        .on_click(move |_, window, cx| {
                            cx.set_global(OpenMenu(None));
                            act(window, cx);
                            cx.refresh_windows();
                        })
                }))
                .into_any_element(),
        };
        Some(
            deferred(
                anchored().position(pos).snap_to_window_with_margin(px(8.)).child(
                    div()
                        .id("ctx-menu")
                        .occlude()
                        .min_w(px(240.))
                        .py_2()
                        .rounded_xl()
                        .bg(p.surface2)
                        .border_1()
                        .border_color(p.border)
                        .shadow_xl()
                        .on_mouse_down_out(|_, _, cx| {
                            cx.set_global(OpenMenu(None));
                            cx.refresh_windows();
                        })
                        .child(body),
                ),
            )
            .with_priority(3)
            .into_any_element(),
        )
    }

    fn render_update(&mut self, cx: &mut Context<Self>) -> AnyElement {
        use crate::updater::Status;
        let p = pal(cx);
        let Some(status) = cx.try_global::<crate::updater::Updates>().map(|u| u.status.clone()) else {
            return div().into_any_element();
        };
        let (rel, progress) = match status {
            Status::Available(r) => (r, None),
            Status::Downloading(r, f) => (r, Some(f)),
            _ => {
                return div().p_5().text_sm().text_color(p.text2).child(t("No update available")).into_any_element();
            }
        };
        // release notes are Markdown; long ones are cut at a line break
        let mut notes = strip_download_section(&rel.notes.replace("\r\n", "\n"));
        if notes.chars().count() > 1400 {
            let cut: String = notes.chars().take(1400).collect();
            notes = cut.rsplit_once('\n').map(|(a, _)| a.to_string()).unwrap_or(cut) + "\n\n…";
        }
        let has_installer = cfg!(windows) && rel.asset.is_some();
        let size = rel.asset.as_ref().map(|a| a.size).filter(|s| *s > 0).map(|s| format!("{:.0} MB", s as f64 / 1_048_576.0));
        let version = rel.name.trim_start_matches("Stream Tube").trim().trim_start_matches('v').to_string();
        let accent = crate::ui::app_icon::icon_accent(store::settings_snapshot().accent);
        let [c0, _, c2] = crate::ui::app_icon::accent_stops(accent);
        let mut meta = vec![tf!("You have {0}", crate::updater::current_version())];
        if rel.prerelease {
            meta.push(t("Pre-release").into());
        }
        if let Some(sz) = size {
            meta.push(sz);
        }

        // hero: accent gradient, glowing logo, the new version in big type
        let hero = div()
            .relative()
            .flex()
            .flex_col()
            .items_center()
            .gap_2()
            .pt_8()
            .pb_6()
            .px_6()
            .overflow_hidden()
            .bg(linear_gradient(135., linear_color_stop(rgb(c0), 0.), linear_color_stop(rgb(c2), 1.)))
            // soft light spots
            .child(div().absolute().top(px(-60.)).left(px(-40.)).size(px(180.)).rounded_full().bg(hsla(0., 0., 1., 0.12)))
            .child(div().absolute().bottom(px(-80.)).right(px(-30.)).size(px(220.)).rounded_full().bg(hsla(0., 0., 0., 0.12)))
            .child(
                div()
                    .relative()
                    .size(px(84.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div().absolute().inset_0().rounded_full().bg(hsla(0., 0., 1., 0.25)).with_animation(
                            "upd-glow",
                            Animation::new(std::time::Duration::from_millis(1800)).repeat().with_easing(pulsating_between(0.0, 1.0)),
                            |d, t| d.opacity(0.25 + 0.55 * t),
                        ),
                    )
                    .child(crate::ui::logo(px(64.))),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .mt_2()
                    .px_3()
                    .py_0p5()
                    .rounded_full()
                    .bg(hsla(0., 0., 1., 0.18))
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(white())
                    .child(icon("sparkles").size_3p5().text_color(white()))
                    .child(t("New version")),
            )
            .child(div().text_3xl().font_weight(FontWeight::BOLD).text_color(white()).child(format!("Stream Tube {version}")))
            .child(div().text_sm().text_color(hsla(0., 0., 1., 0.85)).child(meta.join(", ")));

        let mut body = div().flex().flex_col().gap_4().p_6();
        if !notes.trim().is_empty() {
            body = body.child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(p.text2).child(t("WHAT'S NEW"))).child(
                div()
                    .id("upd-notes")
                    .when(notes.len() > 280, |d| d.h(px(230.)))
                    .flex_none()
                    .overflow_y_scroll()
                    .pr_2()
                    .text_sm()
                    .text_color(p.text)
                    .child(gpui_kit::base::TextView::markdown("upd-notes-md", notes).on_link_click(|url, _, _, _| {
                        open_web(url.as_ref());
                    })),
            );
        }
        if let Some(f) = progress {
            let f = f.clamp(0.0, 1.0);
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .text_sm()
                            .child(div().text_color(p.text).font_weight(FontWeight::MEDIUM).child(if f >= 0.999 { t("Installing…") } else { t("Downloading…") }))
                            .child(div().text_color(p.text2).child(format!("{:.0}%", f * 100.0))),
                    )
                    .child(
                        div().relative().w_full().h(px(8.)).rounded_full().overflow_hidden().bg(p.hover).child(
                            div()
                                .relative()
                                .h_full()
                                .rounded_full()
                                .w(relative(f.max(0.02)))
                                .bg(linear_gradient(90., linear_color_stop(rgb(c0), 0.), linear_color_stop(rgb(c2), 1.)))
                                .overflow_hidden()
                                // moving shine
                                .child(
                                    div().absolute().top_0().bottom_0().w(px(60.)).bg(linear_gradient(
                                        90.,
                                        linear_color_stop(hsla(0., 0., 1., 0.), 0.),
                                        linear_color_stop(hsla(0., 0., 1., 0.45), 1.),
                                    ))
                                    .with_animation(
                                        "upd-shine",
                                        Animation::new(std::time::Duration::from_millis(1200)).repeat(),
                                        |d, t| d.left(relative(-0.3 + 1.3 * t)),
                                    ),
                                ),
                        ),
                    )
                    .child(div().text_xs().text_color(p.text2).child(t("Stream Tube restarts by itself when it's done."))),
            );
            return div().flex().flex_col().child(hero).child(body).into_any_element();
        }
        body = body.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .pt_1()
                .child(
                    div()
                        .flex()
                        .gap_4()
                        .text_sm()
                        .text_color(p.text2)
                        .child(div().id("upd-skip").cursor_pointer().hover(|s| s.text_color(p.text)).child(t("Skip this version")).on_click(cx.listener(|this, _, _, cx| {
                            crate::updater::skip(cx);
                            this.dialog = None;
                            cx.notify();
                        })))
                        .child(div().id("upd-later").cursor_pointer().hover(|s| s.text_color(p.text)).child(t("Later")).on_click(cx.listener(|this, _, _, cx| {
                            this.dialog = None;
                            cx.notify();
                        }))),
                )
                .child(
                    div()
                        .id("upd-go")
                        .flex()
                        .items_center()
                        .gap_2()
                        .h(px(44.))
                        .px_6()
                        .rounded_full()
                        .cursor_pointer()
                        .bg(linear_gradient(90., linear_color_stop(rgb(c0), 0.), linear_color_stop(rgb(c2), 1.)))
                        .shadow_lg()
                        .hover(|s| s.opacity(0.92))
                        .active(|s| s.opacity(0.8))
                        .text_color(white())
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(icon(if has_installer { "download" } else { "external-link" }).size_4().text_color(white()))
                        .child(if has_installer { t("Update now") } else { t("Download") })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !has_installer {
                                this.dialog = None;
                            }
                            crate::updater::install(cx);
                            cx.notify();
                        })),
                ),
        );
        div().flex().flex_col().child(hero).child(body).into_any_element()
    }

    fn render_dialog(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = pal(cx);
        let d = self.dialog.as_ref()?;
        let wide = matches!(d, Dialog::SignIn | Dialog::WebSignIn);
        let hero = matches!(d, Dialog::Update);
        let body: AnyElement = match d {
            Dialog::SignIn => self.render_sign_in(cx),
            Dialog::WebSignIn => self.render_web_sign_in(cx),
            Dialog::SaveToPlaylist(v) => {
                let v = v.clone();
                let pls = store::playlists();
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .pb_2()
                            .child(div().flex_1().text_base().font_weight(FontWeight::SEMIBOLD).text_color(p.text).child(t("Save video to…")))
                            .child(icon_button("dlg-save-close", "x", cx).on_click(cx.listener(|this, _, _, cx| {
                                this.dialog = None;
                                cx.notify();
                            }))),
                    )
                    .children(pls.into_iter().map(|pl| {
                        let contains = store::playlist_contains(pl.id, &v.id);
                        let v2 = v.clone();
                        div()
                            .id(SharedString::from(format!("dlg-pl-{}", pl.id)))
                            .flex()
                            .items_center()
                            .gap_3()
                            .py_2()
                            .px_2()
                            .rounded_md()
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.hover))
                            .child(icon(if contains { "square-check" } else { "square" }).text_color(p.text))
                            .child(div().flex_1().text_sm().text_color(p.text).child(if pl.protected { t(&pl.name).to_string() } else { pl.name.clone() }))
                            .child(icon(if pl.protected { "lock" } else { "globe-lock" }).size_4().text_color(p.text3))
                            .on_click(cx.listener(move |_, _, _, cx| {
                                if store::playlist_contains(pl.id, &v2.id) {
                                    store::playlist_remove(pl.id, &v2.id);
                                    toast(cx, tf!("Removed from {0}", pl.name));
                                } else {
                                    store::playlist_add(pl.id, &v2);
                                    toast(cx, tf!("Saved to playlist “{0}”", pl.name));
                                }
                                cx.notify();
                            }))
                    }))
                    .when(crate::api::auth::signed_in(), |d| {
                        let favorite = self.yt_playlists.as_deref().and_then(account_favorites);
                        let rows: Vec<AnyElement> = match &self.yt_playlists {
                            None => vec![div().py_2().px_2().text_sm().text_color(p.text2).child(t("Loading your YouTube playlists…")).into_any_element()],
                            Some(list) => list
                                .iter()
                                .filter(|pl| pl.id != "LL" && favorite.is_none_or(|favorite| pl.id != favorite.id))
                                .map(|pl| {
                                    let (pid, name, vid) = (pl.id.clone(), pl.title.clone(), v.id.clone());
                                    let state = self.yt_saved.get(&(pid.clone(), vid.clone())).copied();
                                    let (saved, pending) = state.unwrap_or((false, false));
                                    div()
                                        .id(SharedString::from(format!("dlg-yt-{}", pl.id)))
                                        .flex()
                                        .items_center()
                                        .gap_3()
                                        .py_2()
                                        .px_2()
                                        .rounded_md()
                                        .cursor_pointer()
                                        .hover(move |s| s.bg(p.hover))
                                        .child(icon(if pending { "loader" } else if saved { "square-check" } else { "square" }).text_color(p.text))
                                        .child(div().flex_1().text_sm().text_color(p.text).truncate().child(pl.title.clone()))
                                        .child(icon("list-video").size_4().text_color(p.text3))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if pending {
                                                return;
                                            }
                                            // a second click removes it again, like youtube.com's checkboxes (#268)
                                            let save = !saved;
                                            let key = (pid.clone(), vid.clone());
                                            this.yt_saved.insert(key.clone(), (saved, true));
                                            cx.notify();
                                            let (pid, name, vid) = (pid.clone(), name.clone(), vid.clone());
                                            cx.spawn(async move |this, cx| {
                                                let res = blocking(move || {
                                                    if save {
                                                        crate::api::auth::add_to_playlist(&pid, &vid)
                                                    } else {
                                                        crate::api::auth::remove_many_from_playlist(&pid, &[vid])
                                                    }
                                                })
                                                .await;
                                                let _ = this.update(cx, |this, cx| {
                                                    match res {
                                                        Ok(()) => {
                                                            this.yt_saved.insert(key, (save, false));
                                                            toast(cx, if save { tf!("Saved to playlist “{0}”", name) } else { tf!("Removed from {0}", name) });
                                                        }
                                                        Err(_) => {
                                                            this.yt_saved.insert(key, (saved, false));
                                                            toast(cx, t("Couldn't save to that YouTube playlist"));
                                                        }
                                                    }
                                                    cx.notify();
                                                });
                                            })
                                            .detach();
                                        }))
                                        .into_any_element()
                                })
                                .collect(),
                        };
                        d.child(div().pt_3().pb_1().px_2().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(p.text2).child(t("Your YouTube playlists")))
                            .when_some(self.favorite_membership.as_ref().filter(|f| f.video == v.id), |d, favorite| {
                                let pending = favorite.pending;
                                let contains = favorite.contains;
                                d.child(div()
                                    .id("dlg-account-favorites")
                                    .flex().items_center().gap_3().py_2().px_2().rounded_md()
                                    .child(icon(match (pending, contains) {
                                        (true, _) => "loader",
                                        (false, Some(true)) => "square-check",
                                        (false, Some(false)) => "square",
                                        (false, None) => "refresh-cw",
                                    }).text_color(p.text))
                                    .child(div().flex_1().text_sm().text_color(p.text).child(t("Favorites")))
                                    .when(!pending, |row| row.cursor_pointer().hover(move |s| s.bg(p.hover)).on_click(
                                        cx.listener(move |a, _, _, cx| a.update_favorite_membership(contains.map(|saved| !saved), cx)),
                                    )))
                            })
                            .children(rows)
                    })
                    .child(
                        div()
                            .id("dlg-new")
                            .flex()
                            .items_center()
                            .gap_3()
                            .mt_2()
                            .py_2()
                            .px_2()
                            .rounded_md()
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.hover))
                            .child(icon("plus").text_color(p.text))
                            .child(div().text_sm().text_color(p.text).child(t("Create new playlist")))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                let v3 = v.clone();
                                this.dialog = None;
                                cx.notify();
                                let v4 = v3.clone();
                                // window.defer, not defer_in: prompt_text updates this same
                                // AppView, which defer_in would still be holding (a crash)
                                window.defer(cx, move |window, cx| {
                                    prompt_text("New playlist", "Playlist name", window, cx, move |name, _, cx| {
                                        let id = store::playlist_create(&name);
                                        store::playlist_add(id, &v4);
                                        toast(cx, tf!("Saved to playlist “{0}”", name));
                                    });
                                });
                            })),
                    )
                    .into_any_element()
            }
            Dialog::TextPrompt { title, .. } => div()
                .flex()
                .flex_col()
                .gap_4()
                .child(div().text_base().font_weight(FontWeight::SEMIBOLD).text_color(p.text).child(t(title).to_string()))
                .child(div().border_b_1().border_color(p.text2).pb_1().child(Input::new(&self.dialog_input).appearance(false)))
                .child(
                    div().flex().justify_end().gap_2().child(pill("dlg-cancel", None, "Cancel", cx).on_click(cx.listener(|this, _, _, cx| {
                        this.dialog = None;
                        cx.notify();
                    }))).child(
                        pill("dlg-ok", None, "Create", cx).bg(p.link).text_color(white()).on_click(cx.listener(|this, _, window, cx| {
                            let v = this.dialog_input.read(cx).value().to_string();
                            if let Some(Dialog::TextPrompt { on_submit, .. }) = this.dialog.take() {
                                if !v.trim().is_empty() {
                                    on_submit(v.trim().to_string(), window, cx);
                                }
                            }
                            cx.notify();
                        })),
                    ),
                )
                .into_any_element(),
            Dialog::Update => self.render_update(cx),
            Dialog::Confirm { title, body, confirm, .. } => div()
                .flex()
                .flex_col()
                .gap_4()
                .child(div().text_base().font_weight(FontWeight::SEMIBOLD).text_color(p.text).child(t(title).to_string()))
                .child(div().text_sm().text_color(p.text2).child(t(body).to_string()))
                .child(
                    div().flex().justify_end().gap_2().child(pill("dlg-cancel", None, "Cancel", cx).on_click(cx.listener(|this, _, _, cx| {
                        this.dialog = None;
                        cx.notify();
                    }))).child(
                        pill("dlg-ok", None, confirm.clone(), cx).bg(rgb(0xcc0000)).text_color(white()).on_click(cx.listener(|this, _, window, cx| {
                            if let Some(Dialog::Confirm { on_confirm, .. }) = this.dialog.take() {
                                on_confirm(window, cx);
                            }
                            cx.notify();
                        })),
                    ),
                )
                .into_any_element(),
        };
        Some(
            deferred(
                div()
                    .id("dialog-backdrop")
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(hsla(0., 0., 0., 0.5))
                    .occlude()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.dialog = None;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .id("dialog")
                            .w(px(if hero { 520. } else if wide { 420. } else { 380. }))
                            .max_h(px(if hero { 640. } else { 520. }))
                            .when(!hero, |d| d.overflow_y_scroll().p_5())
                            .when(hero, |d| d.overflow_hidden())
                            .rounded(px(if hero { 20. } else { 12. }))
                            .bg(p.surface2)
                            .shadow_2xl()
                            .on_click(|_, _, cx| cx.stop_propagation())
                            .child(body)
                            // open: fade in while rising a little
                            .with_animation(
                                "dialog-in",
                                Animation::new(std::time::Duration::from_millis(220)).with_easing(ease_out_quint()),
                                |d, t| d.opacity(t).mt(px((1. - t) * 18.)),
                            ),
                    ),
            )
            .with_priority(4)
            .into_any_element(),
        )
    }

    fn render_toasts(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let toasts = cx.try_global::<Toasts>().map(|t| t.items.clone()).unwrap_or_default();
        div()
            .absolute()
            .left_4()
            .bottom_4()
            .flex()
            .flex_col()
            .gap_2()
            .children(toasts.into_iter().map(|t| {
                let anim_id = SharedString::from(format!("toast-in-{}", t.id));
                div()
                    .flex()
                    .items_center()
                    .gap_4()
                    .px_4()
                    .py_3()
                    .rounded_lg()
                    .bg(rgb(0x323232))
                    .text_sm()
                    .text_color(white())
                    .shadow_lg()
                    .child(t.text.clone())
                    .when_some(t.action.clone(), |d, (label, f)| {
                        let id = t.id;
                        d.child(
                            div()
                                .id(SharedString::from(format!("toast-{id}")))
                                .text_color(rgb(0x3ea6ff))
                                .font_weight(FontWeight::SEMIBOLD)
                                .cursor_pointer()
                                .child(label)
                                .on_click(move |_, window, cx| {
                                    f(window, cx);
                                    cx.default_global::<Toasts>().items.retain(|x| x.id != id);
                                    cx.refresh_windows();
                                }),
                        )
                    })
                    .children(t.extra.clone().into_iter().enumerate().map(|(i, (label, f))| {
                        let id = t.id;
                        div()
                            .id(SharedString::from(format!("toast-{id}-{i}")))
                            .text_color(rgb(0x3ea6ff))
                            .font_weight(FontWeight::SEMIBOLD)
                            .cursor_pointer()
                            .child(label)
                            .on_click(move |_, window, cx| {
                                f(window, cx);
                                cx.default_global::<Toasts>().items.retain(|x| x.id != id);
                                cx.refresh_windows();
                            })
                    }))
                .with_animation(
                    anim_id,
                    Animation::new(std::time::Duration::from_millis(240)).with_easing(ease_out_quint()),
                    |d, t| d.opacity(t).ml(px((1. - t) * -24.)),
                )
            }))
    }
}

impl Render for AppView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::perf::add(&crate::perf::APP_RENDERS, 1);
        CONTROL_RECTS.with(|r| r.borrow_mut().0.clear());
        {
            static FIRST: std::sync::Once = std::sync::Once::new();
            FIRST.call_once(|| crate::perf::mark("first frame"));
        }
        if std::mem::take(&mut self.reload_page) {
            // account changed: feeds that depend on it are rebuilt (the watch page keeps playing)
            if matches!(self.route, Route::Home | Route::Subscriptions | Route::Channels) {
                self.page = build_page(&self.route, window, cx);
            }
        }
        self.sync_account_playlists(cx);
        self.sync_favorite_membership(cx);
        if let Some(id) = self.pending_watch_sync.take() {
            if let Route::Watch { id: cur, playlist, .. } = &self.route {
                if *cur != id {
                    let r = Route::Watch { id, playlist: playlist.clone(), start: None };
                    let page = build_page(&r, window, cx);
                    let old = std::mem::replace(&mut self.route, r);
                    let old_page = std::mem::replace(&mut self.page, page);
                    self.history.push((old, old_page));
                }
            }
        }
        self.sync_window_title(window, cx);
        let p = pal(cx);
        let is_watch = matches!(self.route, Route::Watch { .. });
        let is_shorts = matches!(self.route, Route::Shorts(_));
        // only on a change: writing a global notifies its observers, this view among them
        let vp = window.viewport_size();
        let ui = *cx.global::<UiState>();
        if ui.viewport != vp || ui.shorts != is_shorts {
            let ui = cx.global_mut::<UiState>();
            ui.viewport = vp;
            ui.shorts = is_shorts;
        }
        let fullscreen = ui.fullscreen && (is_watch || is_shorts);
        let mut root = div()
            .image_cache(self.images.clone())
            .id("app-root")
            .track_focus(&self.focus)
            .key_context("StreamTube")
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(p.bg)
            .text_color(p.text)
            .font_family(".SystemUIFont")
            .capture_key_down(cx.listener(Self::capture_fullscreen_escape))
            .on_key_down(cx.listener(Self::on_key))
            .on_key_up(cx.listener(Self::on_key_up))
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                cx.listener(|this, _, window, cx| this.back(window, cx)),
            )
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Forward),
                cx.listener(|this, _, window, cx| this.forward(window, cx)),
            );
        if !is_shorts {
            crate::player::shorts_preload::clear();
        }
        let page_id = self.page.entity_id();
        let clip = cx.global::<crate::ui::slot::PageClip>().0.clone();
        let page_area = div()
            .relative()
            .overflow_hidden()
            // the players drawn over this area (by `Shell`) are clipped to it
            .child(canvas(move |b, _, _| clip.set(Some(b)), |_, _, _, _| {}).absolute().size_full())
            // Measure inside the page's px_6 gutters before the cached page lays out its cards.
            .child(
                canvas(
                    move |bounds, _, cx| {
                        let width = bounds.size.width;
                        if cx.global::<UiState>().content_width != width {
                            cx.global_mut::<UiState>().content_width = width;
                            cx.notify(page_id);
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .left_6()
                .right_6()
                .top_0()
                .h_0(),
            )
            .child(
                // each newly shown page fades in; the animation stops after 160 ms
                div()
                    .size_full()
                    .child(self.page.clone().cached(StyleRefinement::default().size_full()))
                    .with_animation(
                        SharedString::from(format!("page-in-{}", self.page.entity_id())),
                        Animation::new(std::time::Duration::from_millis(160)).with_easing(ease_out_quint()),
                        |d, t| d.opacity(0.35 + 0.65 * t),
                    ),
            );
        if fullscreen {
            root = root.child(page_area.size_full());
        } else {
            let sidebar = if is_watch {
                // on watch pages the sidebar is an overlay drawer (like YouTube)
                None
            } else {
                Some(self.render_sidebar(cx))
            };
            root = root.child(self.render_topbar(window, cx)).children(self.render_tabs(cx)).child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .children(sidebar)
                    .child(page_area.flex_1().min_w_0().h_full()),
            );
            // Shorts keep their own player
            if super::music::on(cx) && !is_shorts {
                root = root.child(self.music_bar.clone());
            }
            {
                // a smaller window keeps the mini player on screen
                let vp = window.viewport_size();
                self.mini_geom = clamp_mini(self.mini_geom, vp.width.into(), vp.height.into());
            }
            root = root.children(self.render_mini_player(cx)).children(self.render_mini_drag(cx));
            // deferred: drawn above the player, which `Shell` draws over this view
            root = root.children(self.render_drawer(cx).map(deferred));
        }
        root = root.children(self.render_dl_panel(cx));
        root = root.children(self.render_menu(cx)).children(self.render_dialog(cx)).child(deferred(self.render_toasts(cx)).with_priority(5));
        root
    }
}

/// Maximizes, or restores a maximized window.
pub fn toggle_maximize(window: &mut Window) {
    if cfg!(target_os = "linux") || !window.is_maximized() {
        window.zoom_window();
        return;
    }
    #[cfg(windows)]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        #[link(name = "user32")]
        unsafe extern "system" {
            fn ShowWindowAsync(hwnd: isize, cmd: i32) -> i32;
        }
        if let Ok(h) = HasWindowHandle::window_handle(&*window) {
            if let RawWindowHandle::Win32(w) = h.as_raw() {
                const SW_RESTORE: i32 = 9;
                unsafe { ShowWindowAsync(w.hwnd.get(), SW_RESTORE) };
            }
        }
    }
}

/// Release notes without their "Download" section (the app installs the update itself).
fn strip_download_section(notes: &str) -> String {
    let mut out = Vec::new();
    let mut skipping = false;
    for line in notes.lines() {
        if line.starts_with("## ") {
            skipping = line.trim_start_matches('#').trim().eq_ignore_ascii_case("download");
        }
        if !skipping {
            out.push(line);
        }
    }
    out.join("\n").trim().to_string()
}

fn hide_to_tray(window: &Window) -> bool {
    #[cfg(windows)]
    { crate::tray::hide(window) }
    #[cfg(not(windows))]
    { let _ = window; false }
}

/// Brings a minimized window back (leaves maximized/normal windows as they are).
pub fn restore_window(window: &mut Window) {
    #[cfg(windows)]
    if crate::tray::restore(window) {
        return;
    }
    if !window_minimized(window) {
        return;
    }
    #[cfg(windows)]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        #[link(name = "user32")]
        unsafe extern "system" {
            fn ShowWindowAsync(hwnd: isize, cmd: i32) -> i32;
        }
        if let Ok(h) = HasWindowHandle::window_handle(&*window) {
            if let RawWindowHandle::Win32(w) = h.as_raw() {
                const SW_RESTORE: i32 = 9;
                unsafe { ShowWindowAsync(w.hwnd.get(), SW_RESTORE) };
            }
        }
    }
}

/// Empty top-bar space that moves the window (with snap and double-click maximize).
fn drag_gap(id: &'static str) -> Stateful<Div> {
    let gap = div()
        .id(id)
        .relative()
        .h(px(56.))
        .window_control_area(WindowControlArea::Drag)
        .child(control_rect(WindowControlArea::Drag));
    #[cfg(target_os = "linux")]
    let gap = gap.on_mouse_down(MouseButton::Left, |event, window, cx| {
        if event.click_count == 2 {
            toggle_maximize(window);
            cx.stop_propagation();
        }
    });
    gap
}

/// Minimize / maximize / close, drawn in the top bar. The OS handles the clicks
/// (WindowControlArea), so Snap Layouts on the maximize button work as usual.
fn window_controls(maximized: bool, cx: &App) -> impl IntoElement {
    let p = pal(cx);
    let btn = |id: &'static str, icon_name: &'static str, area: WindowControlArea, close: bool| {
        div()
            .id(id)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .w(px(46.))
            .h(px(56.))
            .relative()
            .text_color(p.text)
            .window_control_area(area)
            .child(control_rect(area))
            .when(close, |d| d.hover(|s| s.bg(rgb(0xc42b1c)).text_color(white())))
            .when(!close, move |d| d.hover(move |s| s.bg(p.hover)))
            .child(icon(icon_name).size_4().text_color(p.text))
            // Handle the click ourselves too: Windows only routes it to the caption button
            // when its hit test caught up with the cursor, which isn't always the case.
            // Stopping propagation keeps Windows from acting on it a second time.
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                match area {
                    WindowControlArea::Min => {
                        if !hide_to_tray(window) {
                            window.minimize_window();
                        }
                    }
                    WindowControlArea::Max => toggle_maximize(window),
                    WindowControlArea::Close => {
                        crate::save_window_bounds(window, cx);
                        if !hide_to_tray(window) {
                            window.remove_window();
                        }
                    }
                    WindowControlArea::Drag => {}
                }
            })
    };
    div()
        .flex()
        .h_full()
        .self_start()
        .child(btn("win-min", "minus", WindowControlArea::Min, false))
        .child(btn("win-max", if maximized { "copy" } else { "square" }, WindowControlArea::Max, false))
        .child(btn("win-close", "x", WindowControlArea::Close, true))
}

fn build_page(route: &Route, window: &mut Window, cx: &mut App) -> AnyView {
    build_page_with_pause(route, None, false, window, cx)
}

fn build_page_with_pause(
    route: &Route,
    resume_time: Option<f64>,
    start_paused: bool,
    window: &mut Window,
    cx: &mut App,
) -> AnyView {
    match route {
        Route::Home => cx.new(|cx| home::HomePage::new(0, window, cx)).into(),
        Route::Explore(i) => cx.new(|cx| home::HomePage::new(i + 1, window, cx)).into(),
        Route::Shorts(id) => cx.new(|cx| shorts::ShortsPage::new(id.clone(), resume_time, start_paused, window, cx)).into(),
        Route::Subscriptions => cx.new(|cx| subscriptions::FeedPage::new(window, cx)).into(),
        Route::Channels => cx.new(|cx| subscriptions::ChannelsPage::new(window, cx)).into(),
        Route::History => cx.new(|cx| library::HistoryPage::new(window, cx)).into(),
        Route::Library => cx.new(|cx| library::LibraryPage::new(window, cx)).into(),
        Route::LocalPlaylist(id) => cx.new(|cx| playlist::PlaylistPage::local(*id, window, cx)).into(),
        Route::Playlist(id) => cx.new(|cx| playlist::PlaylistPage::remote(id.clone(), window, cx)).into(),
        Route::Search(q) => cx.new(|cx| search::SearchPage::new(q.clone(), window, cx)).into(),
        Route::Channel(id) => cx.new(|cx| channel::ChannelPage::new(id.clone(), window, cx)).into(),
        Route::Watch { id, playlist, start } => {
            cx.new(|cx| watch::WatchPage::new(id.clone(), playlist.clone(), resume_time.or(*start), start_paused, window, cx)).into()
        }
        Route::Settings => cx.new(|cx| settings::SettingsPage::new(window, cx)).into(),
        Route::Downloads => cx.new(|cx| downloads::DownloadsPage::new(window, cx)).into(),
    }
}

/// Shows a download in the system file manager.
pub fn reveal_in_folder(path: &str, cx: &mut App) {
    let path = std::path::Path::new(path);
    if !path.exists() {
        toast(cx, t("File not found (moved or deleted)"));
        return;
    }
    if path.is_dir() {
        let _ = open::that(path);
        return;
    }
    #[cfg(windows)]
    {
        // SHOpenFolderAndSelectItems can block and run its own message loop (it shows
        // an error dialog when Explorer can't open the folder). That must not happen on
        // GPUI's thread, so it runs on its own thread with its own COM apartment.
        let path = path.to_path_buf();
        let _ = std::thread::Builder::new().name("reveal-in-folder".into()).spawn(move || {
            if !select_in_explorer(&path) {
                if let Some(folder) = path.parent() {
                    let _ = open::that(folder);
                }
            }
        });
    }
    #[cfg(not(windows))]
    if let Some(folder) = path.parent() {
        let _ = open::that(folder);
    }
}

#[cfg(windows)]
fn select_in_explorer(path: &std::path::Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
    use windows::Win32::UI::Shell::{ILCreateFromPathW, ILFree, SHOpenFolderAndSelectItems};
    use windows::core::PCWSTR;

    let Ok(path) = std::path::absolute(path) else { return false };
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let item = ILCreateFromPathW(PCWSTR(wide.as_ptr()));
        let ok = !item.is_null() && {
            let result = SHOpenFolderAndSelectItems(item, None, 0);
            ILFree(Some(item));
            result.is_ok()
        };
        if com {
            CoUninitialize();
        }
        ok
    }
}

/// Redraws every built page (current, back and forward history). Pages are cached
/// views, so a settings change (density, corners, columns, accent...) only shows
/// after their entities are notified.
pub fn refresh_all_pages(cx: &mut App) {
    let Some(app) = cx.try_global::<AppHandle>().and_then(|h| h.0.upgrade()) else { return };
    let ids: Vec<EntityId> = {
        let a = app.read(cx);
        [a.page.entity_id(), a.mini_view.entity_id()].into_iter()
            .chain(a.history.iter().map(|(_, v)| v.entity_id()))
            .chain(a.forward.iter().map(|(_, v)| v.entity_id()))
            .collect()
    };
    for id in ids {
        cx.notify(id);
    }
    app.update(cx, |_, cx| cx.notify());
    cx.refresh_windows();
}

/// True when the window is minimized (iconic). Elsewhere a hidden window counts as minimized.
fn window_minimized(window: &Window) -> bool {
    #[cfg(windows)]
    {
        if crate::tray::is_hidden(window) {
            return true;
        }
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        #[link(name = "user32")]
        unsafe extern "system" {
            fn IsIconic(hwnd: isize) -> i32;
        }
        if let Ok(h) = HasWindowHandle::window_handle(window) {
            if let RawWindowHandle::Win32(w) = h.as_raw() {
                return unsafe { IsIconic(w.hwnd.get()) } != 0;
            }
        }
        false
    }
    #[cfg(not(windows))]
    {
        let _ = window;
        true
    }
}

struct MiniDrag {
    resize: bool,
    start: Point<Pixels>,
    right: f32,
    bottom: f32,
    w: f32,
    moved: bool,
}

const MINI_MIN_W: f32 = 260.0;
const MINI_MAX_W: f32 = 960.0;

/// Keeps the mini player (right, bottom, width) inside a vw x vh window.
fn clamp_mini((right, bottom, w): (f32, f32, f32), vw: f32, vh: f32) -> (f32, f32, f32) {
    let w = w.clamp(MINI_MIN_W, MINI_MAX_W).min((vw - 16.0).max(MINI_MIN_W));
    // video plus the title strip
    let h = w * 9.0 / 16.0 + 52.0;
    let right = right.clamp(8.0, (vw - w - 8.0).max(8.0));
    let bottom = bottom.clamp(8.0, (vh - h - 8.0).max(8.0));
    (right, bottom, w)
}

fn load_mini_geom() -> (f32, f32, f32) {
    store::kv_get("mini_geom")
        .and_then(|s| {
            let v: Vec<f32> = s.split(',').filter_map(|x| x.parse().ok()).collect();
            (v.len() == 3).then(|| (v[0], v[1], v[2]))
        })
        .map(|(r, b, w)| (r.max(8.0), b.max(8.0), w.clamp(MINI_MIN_W, MINI_MAX_W)))
        .unwrap_or((16.0, 16.0, 400.0))
}

/// youtube.com's player menu: dark and translucent, rounded, 40 px rows with a
/// 24 px icon, and a switch-like checkbox at the end of on/off rows.
fn player_menu(pos: Point<Pixels>, items: Vec<MenuItem>) -> AnyElement {
    let text = hsla(0., 0., 0.933, 1.);
    let rows = items.into_iter().enumerate().map(move |(i, it)| {
        let act = it.action.clone();
        div()
            .when(it.divider, |d| d.child(div().mx_0().my_1().h(px(1.)).bg(hsla(0., 0., 1., 0.2))))
            .child(
                div()
                    .id(SharedString::from(format!("pm-{i}")))
                    .flex()
                    .items_center()
                    .h(px(40.))
                    .pr(px(15.))
                    .cursor_pointer()
                    .text_size(px(13.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(text)
                    .hover(|s| s.bg(hsla(0., 0., 1., 0.1)))
                    .child(div().w(px(44.)).flex_none().flex().justify_center().child(icon(it.icon).size(px(20.)).text_color(text)))
                    .child(div().flex_1().pr_4().child(it.label.clone()))
                    .when_some(it.checked, |d, on| d.child(menu_checkbox(on)))
                    .on_click(move |_, window, cx| {
                        cx.set_global(OpenMenu(None));
                        act(window, cx);
                        cx.refresh_windows();
                    }),
            )
    });
    deferred(
        anchored().position(pos).snap_to_window_with_margin(px(8.)).child(
            div()
                .id("ctx-menu")
                .occlude()
                .w(px(270.))
                .py_2()
                .rounded(px(12.))
                // youtube.com blurs what's behind its 60% black; without a blur, a darker fill keeps it readable
                .bg(hsla(0., 0., 0.08, 0.9))
                .on_mouse_down_out(|_, _, cx| {
                    cx.set_global(OpenMenu(None));
                    cx.refresh_windows();
                })
                .children(rows),
        ),
    )
    .with_priority(3)
    .into_any_element()
}

/// youtube.com's on/off checkbox in its menus: a small pill with a knob.
fn menu_checkbox(on: bool) -> impl IntoElement {
    div()
        .flex_none()
        .w(px(34.))
        .h(px(14.))
        .rounded_full()
        .bg(if on { hsla(0., 0., 1., 0.45) } else { hsla(0., 0., 1., 0.3) })
        .relative()
        .child(
            div()
                .absolute()
                .top(px(-3.))
                .when(on, |d| d.right(px(-2.)))
                .when(!on, |d| d.left(px(-2.)))
                .size(px(18.))
                .rounded_full()
                .bg(if on { hsla(0., 0., 1., 1.) } else { hsla(0., 0., 0.75, 1.) })
                .shadow_sm(),
        )
}
