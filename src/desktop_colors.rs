//! Linux: follow the desktop's colors. The accent comes from the xdg desktop portal
//! (`org.freedesktop.appearance` `accent-color`), else GNOME's named accent, KDE's
//! `kdeglobals` or pywal; `~/.config/streamtube/theme.json` (written by matugen, Noctalia,
//! Caelestia...) recolors the palette. One thread checks every 2 s and hands changes to
//! the UI, which reapplies the theme. Settings → Appearance → Desktop colors turns it off.

use crate::ui::Pal;
use futures::StreamExt;
use futures::channel::mpsc;
use gpui_kit::*;
use std::collections::HashMap;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime};

const POLL: Duration = Duration::from_secs(2);
const PORTAL_TIMEOUT: Duration = Duration::from_secs(2);
const MAX_FILE: u64 = 64 * 1024;

/// What the desktop provides right now; `apply_theme` lays it over the palette.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DesktopColors {
    pub accent: Option<u32>,
    /// palette field name (`bg`, `surface`, `accent`, ...) → color, from theme.json
    pub file: HashMap<String, u32>,
}

impl Global for DesktopColors {}

/// Recolors `p`: the desktop accent first, so a theme file's own `accent` wins over it.
pub fn recolor(p: &mut Pal, colors: &DesktopColors) {
    if let Some(accent) = colors.accent {
        p.accent = rgb(accent).into();
        p.accent_rgb = accent;
    }
    for (key, &color) in &colors.file {
        let slot = match key.as_str() {
            "bg" => &mut p.bg,
            "surface" => &mut p.surface,
            "surface2" => &mut p.surface2,
            "hover" => &mut p.hover,
            "border" => &mut p.border,
            "text" => &mut p.text,
            "text2" => &mut p.text2,
            "text3" => &mut p.text3,
            "accent" => &mut p.accent,
            "link" => &mut p.link,
            "chip" => &mut p.chip,
            "chip_active_bg" => &mut p.chip_active_bg,
            "chip_active_fg" => &mut p.chip_active_fg,
            _ => continue,
        };
        *slot = rgb(color).into();
        if key == "accent" {
            p.accent_rgb = color;
        }
    }
}

/// True when the desktop currently decides the accent, so the app's own picker has no effect.
pub fn owns_accent(cx: &App) -> bool {
    crate::store::settings_snapshot().desktop_colors
        && cx
            .try_global::<DesktopColors>()
            .is_some_and(|c| c.accent.is_some() || c.file.contains_key("accent"))
}

pub fn init(cx: &mut App) {
    cx.set_global(DesktopColors::default());
    let (send, mut received) = mpsc::unbounded();
    let watch = move || futures::executor::block_on(watch(send));
    if let Err(e) = std::thread::Builder::new()
        .name("desktop-colors".into())
        .spawn(watch)
    {
        eprintln!("[desktop-colors] {e}");
        return;
    }
    cx.spawn(async move |cx| {
        while let Some(colors) = received.next().await {
            cx.update(|cx| {
                cx.set_global(colors);
                // a window gives "System" theme its light/dark answer
                match cx.windows().first().copied() {
                    Some(window) => {
                        let _ = window
                            .update(cx, |_, window, cx| crate::ui::apply_theme(Some(window), cx));
                    }
                    None => crate::ui::apply_theme(None, cx),
                }
                crate::ui::app_icon::apply(cx);
                crate::ui::app::refresh_all_pages(cx);
            });
        }
    })
    .detach();
}

async fn watch(send: mpsc::UnboundedSender<DesktopColors>) {
    let path = dirs::config_dir().map(|dir| dir.join("streamtube/theme.json"));
    let mut portal = None;
    let mut file = FileState::default();
    let mut last = DesktopColors::default();
    loop {
        let colors = if crate::store::settings_snapshot().desktop_colors {
            let accent = match portal_accent(&mut portal).await {
                Some(accent) => Some(accent),
                None => fallback_accent(),
            };
            if let Some(path) = &path {
                poll_file(path, &mut file);
            }
            DesktopColors {
                accent,
                file: file.colors.clone(),
            }
        } else {
            // read the file afresh when turned back on
            file = FileState::default();
            DesktopColors::default()
        };
        if colors != last {
            if send.unbounded_send(colors.clone()).is_err() {
                return;
            }
            last = colors;
        }
        std::thread::sleep(POLL);
    }
}

/// The portal's accent, or None when it has none, isn't running or doesn't answer in time.
async fn portal_accent(conn: &mut Option<zbus::Connection>) -> Option<u32> {
    if conn.is_none() {
        *conn = zbus::connection::Builder::session()
            .ok()?
            .method_timeout(PORTAL_TIMEOUT)
            .build()
            .await
            .ok();
    }
    let reply = conn
        .as_ref()?
        .call_method(
            Some("org.freedesktop.portal.Desktop"),
            "/org/freedesktop/portal/desktop",
            Some("org.freedesktop.portal.Settings"),
            "ReadOne",
            &("org.freedesktop.appearance", "accent-color"),
        )
        .await;
    let reply = match reply {
        Ok(reply) => reply,
        // the portal answered: no such setting
        Err(zbus::Error::MethodError(..)) => return None,
        // the bus went away or timed out: reconnect on the next check
        Err(_) => {
            *conn = None;
            return None;
        }
    };
    let body = reply.body();
    let mut value: zbus::zvariant::Value = body.deserialize().ok()?;
    while let zbus::zvariant::Value::Value(inner) = value {
        value = *inner;
    }
    let (r, g, b) = <(f64, f64, f64)>::try_from(value).ok()?;
    accent_from_floats(r, g, b)
}

/// Portal channels are 0..1; anything outside means "no accent".
fn accent_from_floats(r: f64, g: f64, b: f64) -> Option<u32> {
    let channel = |v: f64| (0.0..=1.0).contains(&v).then(|| (v * 255.0).round() as u32);
    Some(channel(r)? << 16 | channel(g)? << 8 | channel(b)?)
}

/// `#rrggbb`, `rrggbb`, and KDE's `r,g,b` byte triple.
fn parse_color(text: &str) -> Option<u32> {
    let text = text.trim();
    if text.contains(',') {
        let mut parts = text.split(',').map(|p| p.trim().parse::<u8>().ok());
        let (r, g, b) = (parts.next()??, parts.next()??, parts.next()??);
        return parts
            .next()
            .is_none()
            .then_some(u32::from_be_bytes([0, r, g, b]));
    }
    let hex = text.strip_prefix('#').unwrap_or(text);
    if hex.len() != 6 {
        return None;
    }
    u32::from_str_radix(hex, 16).ok()
}

/// GNOME's named accent (GNOME sessions only), then KDE's `kdeglobals`, then pywal.
fn fallback_accent() -> Option<u32> {
    let gnome = std::env::var("XDG_CURRENT_DESKTOP")
        .is_ok_and(|d| d.to_ascii_uppercase().contains("GNOME"));
    // gsettings exists on most desktops and answers "default" outside GNOME too
    gnome
        .then(gnome_accent)
        .flatten()
        .or_else(kde_accent)
        .or_else(wal_accent)
}

fn gnome_accent() -> Option<u32> {
    let mut child = Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "accent-color"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    // a stuck gsettings must not stall the checks
    let deadline = Instant::now() + PORTAL_TIMEOUT;
    while child.try_wait().ok()?.is_none() {
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let output = child.wait_with_output().ok()?;
    gnome_named_accent(
        String::from_utf8_lossy(&output.stdout)
            .trim()
            .trim_matches('\''),
    )
}

/// GNOME's named accents; the empty string is its default blue.
fn gnome_named_accent(name: &str) -> Option<u32> {
    Some(match name {
        "" | "blue" => 0x3584e4,
        "teal" => 0x2190a4,
        "green" => 0x3a944a,
        "yellow" => 0xc88800,
        "orange" => 0xed5b00,
        "red" => 0xe62d42,
        "pink" => 0xd56199,
        "purple" => 0x9141ac,
        "slate" => 0x6f8396,
        _ => return None,
    })
}

/// `AccentColor`, else the color scheme's selection background.
fn kde_accent() -> Option<u32> {
    let text = read_small(&dirs::config_dir()?.join("kdeglobals"))?;
    parse_color(
        &ini_value(&text, "General", "AccentColor")
            .or_else(|| ini_value(&text, "Colors:Selection", "BackgroundNormal"))?,
    )
}

/// pywal's `color4`, the accent its templates use.
fn wal_accent() -> Option<u32> {
    let text = read_small(&dirs::home_dir()?.join(".cache/wal/colors.json"))?;
    let json: serde_json::Value = serde_json::from_str(&text).ok()?;
    parse_color(
        json.pointer("/colors/color4")
            .or_else(|| json.get("color4"))?
            .as_str()?,
    )
}

/// The value of `key` in `[section]` of an INI-style file.
fn ini_value(text: &str, section: &str, key: &str) -> Option<String> {
    let mut inside = false;
    for line in text.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            inside = name == section;
        } else if inside
            && let Some((name, value)) = line.split_once('=')
            && name.trim() == key
        {
            return Some(value.trim().to_owned());
        }
    }
    None
}

fn read_small(path: &Path) -> Option<String> {
    (std::fs::metadata(path).ok()?.len() <= MAX_FILE)
        .then(|| std::fs::read_to_string(path).ok())
        .flatten()
}

#[derive(Default)]
struct FileState {
    /// mtime of the last successful read; None makes the next check read again
    stamp: Option<SystemTime>,
    colors: HashMap<String, u32>,
}

/// Rereads theme.json when its mtime changes. A malformed file keeps the last good colors,
/// a failed read is retried on the next check, and a removed file clears them.
fn poll_file(path: &Path, state: &mut FileState) {
    let meta = match std::fs::metadata(path) {
        Ok(meta) => meta,
        // only a missing file drops the palette
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            *state = FileState::default();
            return;
        }
        // anything else (a permission blip) keeps the colors and retries
        Err(_) => {
            state.stamp = None;
            return;
        }
    };
    let stamp = meta.modified().ok();
    if stamp.is_some() && stamp == state.stamp {
        return;
    }
    if meta.len() > MAX_FILE {
        // too big to be a palette; ignored until it changes
        state.stamp = stamp;
        return;
    }
    let Ok(bytes) = std::fs::read(path) else {
        state.stamp = None;
        return;
    };
    state.stamp = stamp;
    if let Ok(map) = serde_json::from_slice::<HashMap<String, serde_json::Value>>(&bytes) {
        state.colors = map
            .into_iter()
            .filter_map(|(key, value)| Some((key, parse_color(value.as_str()?)?)))
            .collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn color_text_forms() {
        assert_eq!(parse_color("#3584e4"), Some(0x3584e4));
        assert_eq!(parse_color(" 3584E4 "), Some(0x3584e4));
        assert_eq!(
            parse_color("61,174,233"),
            Some(0x3daee9),
            "KDE's byte triple"
        );
        assert_eq!(parse_color("61,174,233,255"), None);
        assert_eq!(parse_color("300,0,0"), None);
        assert_eq!(parse_color("#fff"), None);
        assert_eq!(
            accent_from_floats(0.0, 0.0, 0.0),
            Some(0),
            "black is an accent"
        );
        assert_eq!(
            accent_from_floats(-1.0, 0.5, 0.5),
            None,
            "out of range means unset"
        );
    }

    #[::core::prelude::v1::test]
    fn theme_file_retries_failures_and_keeps_good_colors() {
        let dir =
            std::env::temp_dir().join(format!("streamtube-desktop-colors-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("theme.json");
        let mut state = FileState::default();
        let write = |text: &str, secs: u64| {
            std::fs::write(&path, text).unwrap();
            let file = std::fs::File::options().write(true).open(&path).unwrap();
            file.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(secs))
                .unwrap();
        };

        write(
            r##"{"accent":"#ff0000","bg":"101010","text":"red","n":1}"##,
            1,
        );
        poll_file(&path, &mut state);
        assert_eq!(
            state.colors,
            HashMap::from([("accent".into(), 0xff0000), ("bg".into(), 0x101010)])
        );

        // an unreadable directory is a passing failure, not a removed file
        use std::os::unix::fs::PermissionsExt;
        let mode = |bits| std::fs::Permissions::from_mode(bits);
        std::fs::set_permissions(&dir, mode(0o000)).unwrap();
        poll_file(&path, &mut state);
        std::fs::set_permissions(&dir, mode(0o755)).unwrap();
        assert_eq!(state.colors.len(), 2, "a permission error keeps the colors");

        write("{not json", 2);
        poll_file(&path, &mut state);
        assert_eq!(
            state.colors.len(),
            2,
            "a malformed file keeps the last good colors"
        );

        // a directory at the path fails the read; the stamp is cleared so it is retried
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        poll_file(&path, &mut state);
        assert_eq!(state.stamp, None);
        std::fs::remove_dir(&path).unwrap();

        poll_file(&path, &mut state);
        assert!(
            state.colors.is_empty(),
            "a removed file falls back to the stock palette"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[::core::prelude::v1::test]
    fn the_file_accent_outranks_the_desktop_accent() {
        let mut p = Pal::new(true, 0x123456);
        let colors = DesktopColors {
            accent: Some(0x3584e4),
            file: HashMap::from([("bg".into(), 0x101010)]),
        };
        recolor(&mut p, &colors);
        assert_eq!(
            (p.accent, p.bg),
            (rgb(0x3584e4).into(), rgb(0x101010).into())
        );
        let colors = DesktopColors {
            file: HashMap::from([("accent".into(), 0xff0000)]),
            ..colors
        };
        recolor(&mut p, &colors);
        assert_eq!((p.accent, p.accent_rgb), (rgb(0xff0000).into(), 0xff0000));
    }
}
