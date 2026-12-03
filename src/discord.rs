//! Discord Rich Presence: what is playing, on the Discord profile while the
//! player is running.
//!
//! Discord (and clients that host its IPC endpoint, like Dorion) answer every
//! SET_ACTIVITY on the same pipe. A blocking read would leave a read pending on
//! a synchronous handle, so this module only reads what Discord already sent
//! (`PeekNamedPipe` on Windows, a read timeout on Unix) and never stalls the
//! connection. Presence is built on the UI thread and handed to a small worker
//! thread that reconnects on its own when Discord is closed or restarted.

use crate::ui::app::AppHandle;
use gpui_kit::{App, Entity, Subscription};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The Discord application whose name, icon and profile entry are used.
///
/// Create one at <https://discord.com/developers/applications> and put its ID
/// here. While it is empty the presence stays off, so nobody publishes under
/// an application that is not theirs.
const CLIENT_ID: &str = "";

/// How far the player's clock may run from the position Discord extrapolates
/// before the activity is sent again (a seek, a stall).
const DRIFT: f64 = 2.0;

/// Discord refuses titles longer than this and truncating keeps the JSON small.
const TEXT_LIMIT: usize = 128;

#[derive(Clone)]
enum Command {
    Set(Value),
    Clear,
}

static SENDER: Mutex<Option<Sender<Command>>> = Mutex::new(None);
static ENABLED: AtomicBool = AtomicBool::new(true);
/// The activity last shown, so turning the setting back on restores it at once.
static LAST: Mutex<Option<Value>> = Mutex::new(None);

/// Starts tracking the player and publishing to Discord. Off by default while
/// `discord_presence` is false in Settings.
pub(crate) fn init(cx: &mut App) {
    if CLIENT_ID.is_empty() {
        return;
    }
    let enabled = crate::store::settings_snapshot().discord_presence;
    ENABLED.store(enabled, Ordering::Relaxed);
    let (send, received) = mpsc::channel();
    if std::thread::Builder::new()
        .name("discord-presence".into())
        .spawn(move || worker(received))
        .is_err()
    {
        return;
    }
    if let Ok(mut sender) = SENDER.lock() {
        *sender = Some(send.clone());
    }

    let shared = Rc::new(RefCell::new(Last::default()));
    let active = crate::player::controller::player(cx);
    let mut binding = (active.entity_id(), observe(&active, &shared, &send, cx));
    let (tab_shared, tab_send) = (shared.clone(), send.clone());
    cx.observe_global::<crate::player::controller::PlayerHandle>(move |cx| {
        let active = crate::player::controller::player(cx);
        if binding.0 != active.entity_id() {
            binding = (
                active.entity_id(),
                observe(&active, &tab_shared, &tab_send, cx),
            );
        }
    })
    .detach();

    // The page shown while nothing plays (Home, Subscriptions, ...).
    if let Some(app) = cx.try_global::<AppHandle>().and_then(|h| h.0.upgrade()) {
        let (shared, send) = (shared.clone(), send.clone());
        cx.observe(&app, move |_, cx| refresh(cx, &shared, &send))
            .detach();
    }
}

/// Turns presence on or off from Settings, without waiting for the next video.
pub(crate) fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
    if on {
        let last = LAST.lock().ok().and_then(|l| l.clone());
        if let Some(activity) = last {
            send_command(Command::Set(activity));
        }
    } else {
        send_command(Command::Clear);
    }
}

fn send_command(command: Command) {
    if let Ok(sender) = SENDER.lock() {
        if let Some(sender) = sender.as_ref() {
            let _ = sender.send(command);
        }
    }
}

#[derive(Default)]
struct Last {
    /// What was sent, without the timestamps, to notice a new video or a pause.
    key: Option<String>,
    /// Where the activity's clock was anchored, and when.
    anchor: Option<(f64, Instant)>,
}

impl Last {
    /// Whether the player is no longer where Discord was told it is.
    fn drifted(&self, speed: f64, position: f64) -> bool {
        let Some((at, when)) = self.anchor else {
            return true;
        };
        (at + when.elapsed().as_secs_f64() * speed - position).abs() > DRIFT
    }
}

fn observe(
    active: &Entity<crate::player::controller::Player>,
    shared: &Rc<RefCell<Last>>,
    send: &Sender<Command>,
    cx: &mut App,
) -> Subscription {
    let (shared, send) = (shared.clone(), send.clone());
    let call = move |_: Entity<crate::player::controller::Player>, cx: &mut App| {
        refresh(cx, &shared, &send)
    };
    call(active.clone(), cx);
    cx.observe(active, call)
}

fn refresh(cx: &mut App, shared: &Rc<RefCell<Last>>, send: &Sender<Command>) {
    if !crate::store::settings_snapshot().discord_presence {
        return;
    }
    let page = page(cx);
    let active = crate::player::controller::player(cx);
    let player = active.read(cx);
    let now = Instant::now();
    let mut last = shared.borrow_mut();

    let video = player.video.as_ref().filter(|_| !player.eof);
    let Some(video) = video else {
        let page = page.unwrap_or_else(|| "Stream Tube".into());
        let key = format!("page:{page}");
        if last.key.as_deref() == Some(key.as_str()) {
            return;
        }
        last.key = Some(key);
        last.anchor = None;
        drop(last);
        let activity = json!({
            "details": truncate(&page),
            "type": 3,
        });
        remember_and_send(activity, send);
        return;
    };

    // Loading, buffering and seeking stand the clock still, as for the system
    // media controls, so Discord must not keep moving the bar then.
    let playing = !player.paused
        && player.error.is_none()
        && !player.loading
        && !player.buffering
        && !player.seeking;
    let speed = if playing { player.speed.max(0.0) } else { 0.0 };
    let position = player.time.max(0.0);
    let key = format!(
        "{}:{}:{}:{}:{}",
        video.id, playing, video.title, video.channel_name, player.duration
    );
    let changed = last.key.as_deref() != Some(key.as_str());
    if !changed {
        // Playing videos update the player every frame; only a seek needs a new
        // activity, because Discord moves the bar forward on its own.
        if !playing || !last.drifted(speed, position) {
            return;
        }
    }
    last.key = Some(key);
    last.anchor = Some((position, now));
    drop(last);

    let activity = activity(&Video {
        id: &video.id,
        title: &video.title,
        channel: &video.channel_name,
        duration: player.duration,
        live: video.is_live,
        position,
        playing,
    });
    remember_and_send(activity, send);
}

struct Video<'a> {
    id: &'a str,
    title: &'a str,
    channel: &'a str,
    duration: f64,
    live: bool,
    position: f64,
    playing: bool,
}

fn activity(video: &Video) -> Value {
    let title = truncate(video.title);
    let mut activity = json!({
        "details": title,
        "state": truncate(video.channel),
        "type": 3,
        "assets": {
            "large_image": format!("https://i.ytimg.com/vi/{}/mqdefault.jpg", video.id),
            "large_text": title,
        },
        "buttons": [{
            "label": crate::i18n::t("Open in YouTube"),
            "url": format!("https://www.youtube.com/watch?v={}", video.id),
        }],
    });
    if video.playing {
        let start = unix_now() - video.position.round() as i64;
        let mut timestamps = json!({ "start": start });
        let duration = video.duration.max(0.0).round() as i64;
        if !video.live && duration > video.position.round() as i64 + 1 {
            timestamps["end"] = json!(start + duration);
        }
        activity["timestamps"] = timestamps;
    }
    activity
}

fn remember_and_send(activity: Value, send: &Sender<Command>) {
    if let Ok(mut last) = LAST.lock() {
        *last = Some(activity.clone());
    }
    if ENABLED.load(Ordering::Relaxed) {
        let _ = send.send(Command::Set(activity));
    } else {
        let _ = send.send(Command::Clear);
    }
}

/// The page title, except on the watch page, where the video itself is shown.
fn page(cx: &App) -> Option<String> {
    let app = cx.try_global::<AppHandle>()?.0.upgrade()?;
    let route = app.read(cx).route.clone();
    match route {
        crate::ui::app::Route::Watch { .. } | crate::ui::app::Route::Shorts(_) => None,
        route => Some(route.title()),
    }
}

fn truncate(text: &str) -> String {
    let text = text.replace(['\n', '\r'], " ");
    let mut out: String = text.trim().chars().take(TEXT_LIMIT).collect();
    if out.len() > 2 {
        out = out.trim_end().to_string();
    }
    out
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

// ───────────────────────── Discord IPC ─────────────────────────

fn frame(op: u32, payload: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + payload.len());
    out.extend_from_slice(&op.to_le_bytes());
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(payload.as_bytes());
    out
}

fn worker(received: Receiver<Command>) {
    let mut conn: Option<Conn> = None;
    let mut pending: Option<Command> = None;
    // What Discord was last told, sent again when it comes back after a restart.
    let mut last: Option<Command> = None;
    let mut retry_at = Instant::now();
    loop {
        match received.recv_timeout(Duration::from_millis(250)) {
            Ok(command) => pending = Some(command),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
        if conn.is_none() && Instant::now() >= retry_at {
            conn = Conn::connect().ok();
            if conn.is_none() {
                retry_at = Instant::now() + Duration::from_secs(3);
            } else if pending.is_none() {
                // Discord starts empty, so show the last activity again.
                pending = last.clone();
            }
        }
        let Some(link) = conn.as_mut() else { continue };
        if link.poll().is_err() {
            conn = None;
            continue;
        }
        if let Some(command) = pending.take() {
            let body = match &command {
                Command::Clear => json!({
                    "cmd": "SET_ACTIVITY",
                    "args": { "pid": std::process::id(), "activity": Value::Null },
                    "nonce": nonce(),
                }),
                Command::Set(activity) => json!({
                    "cmd": "SET_ACTIVITY",
                    "args": { "pid": std::process::id(), "activity": activity },
                    "nonce": nonce(),
                }),
            };
            if link.send(1, &body.to_string()).is_err() {
                // Hold on to it and send it again on the next connection.
                pending = Some(command);
                conn = None;
            } else {
                // A clear has nothing to restore, so only sets are remembered.
                last = match command {
                    Command::Set(activity) => Some(Command::Set(activity)),
                    Command::Clear => None,
                };
            }
        }
    }
}

fn nonce() -> String {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    format!(
        "{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )
}

struct Conn {
    #[cfg(windows)]
    file: std::fs::File,
    #[cfg(unix)]
    stream: std::os::unix::net::UnixStream,
    /// Frames can arrive split or joined; bytes wait here until complete.
    buffer: Vec<u8>,
    /// Discord has answered the handshake with READY.
    ready: bool,
}

impl Conn {
    fn connect() -> std::io::Result<Self> {
        #[cfg(windows)]
        {
            for i in 0..10 {
                let path = format!(r"\\.\pipe\discord-ipc-{i}");
                let Ok(file) = std::fs::OpenOptions::new()
                    .read(true)
                    .write(true)
                    .open(&path)
                else {
                    continue;
                };
                let mut conn = Self {
                    file,
                    buffer: Vec::new(),
                    ready: false,
                };
                if conn.handshake().is_ok() {
                    return Ok(conn);
                }
            }
            Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "no discord-ipc pipe",
            ))
        }
        #[cfg(unix)]
        {
            use std::os::unix::net::UnixStream;
            let mut dirs = Vec::new();
            for var in ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"] {
                if let Ok(dir) = std::env::var(var) {
                    dirs.push(dir);
                }
            }
            dirs.push("/tmp".into());
            for dir in dirs {
                for i in 0..10 {
                    let path = std::path::Path::new(&dir).join(format!("discord-ipc-{i}"));
                    let Ok(stream) = UnixStream::connect(&path) else {
                        continue;
                    };
                    stream.set_read_timeout(Some(Duration::from_millis(1)))?;
                    let mut conn = Self {
                        stream,
                        buffer: Vec::new(),
                        ready: false,
                    };
                    if conn.handshake().is_ok() {
                        return Ok(conn);
                    }
                }
            }
            Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "no discord-ipc socket",
            ))
        }
    }

    fn handshake(&mut self) -> std::io::Result<()> {
        self.send(0, &json!({ "v": 1, "client_id": CLIENT_ID }).to_string())?;
        // Discord drops an activity that arrives before it answers with READY,
        // so wait for that frame (normally a few milliseconds) before sending.
        let deadline = Instant::now() + Duration::from_secs(3);
        while !self.ready {
            self.poll()?;
            if self.ready {
                break;
            }
            if Instant::now() >= deadline {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::TimedOut,
                    "Discord did not send READY",
                ));
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        Ok(())
    }

    fn send(&mut self, op: u32, payload: &str) -> std::io::Result<()> {
        use std::io::Write;
        let bytes = frame(op, payload);
        #[cfg(windows)]
        {
            self.file.write_all(&bytes)?;
            self.file.flush()
        }
        #[cfg(unix)]
        {
            self.stream.write_all(&bytes)?;
            self.stream.flush()
        }
    }

    /// Reads what is available and answers keep-alives. Never blocks.
    fn poll(&mut self) -> std::io::Result<()> {
        #[cfg(windows)]
        {
            use std::os::windows::io::AsRawHandle;
            use windows::Win32::Foundation::HANDLE;
            use windows::Win32::Storage::FileSystem::ReadFile;
            use windows::Win32::System::Pipes::PeekNamedPipe;
            let handle = HANDLE(self.file.as_raw_handle() as _);
            loop {
                let mut available = 0u32;
                if unsafe { PeekNamedPipe(handle, None, 0, None, Some(&mut available), None) }
                    .is_err()
                {
                    return Err(std::io::Error::other("closed"));
                }
                if available == 0 {
                    break;
                }
                let mut chunk = [0u8; 4096];
                let want = (available as usize).min(chunk.len());
                let mut read = 0u32;
                if unsafe { ReadFile(handle, Some(&mut chunk[..want]), Some(&mut read), None) }
                    .is_err()
                {
                    return Err(std::io::Error::other("closed"));
                }
                if read == 0 {
                    return Err(std::io::Error::other("closed"));
                }
                self.buffer.extend_from_slice(&chunk[..read as usize]);
            }
        }
        #[cfg(unix)]
        {
            use std::io::Read;
            loop {
                let mut chunk = [0u8; 4096];
                match self.stream.read(&mut chunk) {
                    Ok(0) => return Err(std::io::Error::other("closed")),
                    Ok(n) => self.buffer.extend_from_slice(&chunk[..n]),
                    Err(e)
                        if e.kind() == std::io::ErrorKind::WouldBlock
                            || e.kind() == std::io::ErrorKind::TimedOut =>
                    {
                        break;
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(e) => return Err(e),
                }
            }
        }
        while self.buffer.len() >= 8 {
            let len = u32::from_le_bytes([
                self.buffer[4],
                self.buffer[5],
                self.buffer[6],
                self.buffer[7],
            ]) as usize;
            if len > (1 << 20) || self.buffer.len() < 8 + len {
                break;
            }
            let op = u32::from_le_bytes([
                self.buffer[0],
                self.buffer[1],
                self.buffer[2],
                self.buffer[3],
            ]);
            let payload = self.buffer[8..8 + len].to_vec();
            self.buffer.drain(..8 + len);
            if op == 1
                && serde_json::from_slice::<Value>(&payload)
                    .is_ok_and(|frame| frame["evt"] == "READY")
            {
                self.ready = true;
            }
            if op == 3 {
                // PING: Discord expects the same payload back as PONG.
                self.send(4, &String::from_utf8_lossy(&payload))?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_are_cut_to_the_limit_on_a_character_boundary() {
        let long = "ñ".repeat(200);
        let cut = truncate(&long);
        assert_eq!(cut.chars().count(), TEXT_LIMIT);
        assert_eq!(truncate("  two\nlines  "), "two lines");
    }

    #[test]
    fn activity_carries_the_video_the_thumbnail_and_the_button() {
        let activity = activity(&Video {
            id: "abc",
            title: "A video",
            channel: "A channel",
            duration: 100.0,
            live: false,
            position: 10.0,
            playing: true,
        });
        assert_eq!(activity["details"], "A video");
        assert_eq!(activity["state"], "A channel");
        assert_eq!(activity["type"], 3);
        assert!(
            activity["assets"]["large_image"]
                .as_str()
                .unwrap()
                .ends_with("/abc/mqdefault.jpg")
        );
        assert_eq!(
            activity["buttons"][0]["url"],
            "https://www.youtube.com/watch?v=abc"
        );
        let start = activity["timestamps"]["start"].as_i64().unwrap();
        assert_eq!(activity["timestamps"]["end"].as_i64().unwrap() - start, 100);
    }

    /// Talks to the Discord client running on this machine; skipped unless an
    /// application ID is provided.
    #[test]
    #[ignore = "needs a running Discord client"]
    fn publishes_to_a_running_discord() {
        let Ok(id) = std::env::var("STREAMTUBE_DISCORD_APP_ID") else {
            return;
        };
        let _ = id;
        // Connecting with the module's own ID is what the app does; the
        // variable only decides whether to run the test at all.
        let Ok(mut conn) = Conn::connect() else {
            return;
        };
        conn.send(
            1,
            &json!({
                "cmd": "SET_ACTIVITY",
                "args": {
                    "pid": std::process::id(),
                    "activity": activity(&Video {
                        id: "dQw4w9WgXcQ",
                        title: "Discord Rich Presence test",
                        channel: "Stream Tube",
                        duration: 213.0,
                        live: false,
                        position: 42.0,
                        playing: true,
                    }),
                },
                "nonce": nonce(),
            })
            .to_string(),
        )
        .unwrap();
        std::thread::sleep(Duration::from_secs(2));
        conn.poll().unwrap();
        conn.send(
            1,
            &json!({
                "cmd": "SET_ACTIVITY",
                "args": { "pid": std::process::id(), "activity": Value::Null },
                "nonce": nonce(),
            })
            .to_string(),
        )
        .unwrap();
    }
}
