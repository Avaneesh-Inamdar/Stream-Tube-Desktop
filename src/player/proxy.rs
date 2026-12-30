//! Local streaming proxy for googlevideo URLs.
//!
//! YouTube refuses open-ended range requests on stream URLs (HTTP 403) and
//! throttles large single requests. mpv asks for whole files, so it talks to
//! this proxy instead, which serves mpv's (possibly open-ended) ranges by
//! fetching bounded chunks from YouTube, like yt-dlp's chunked downloader.
use parking_lot::Mutex;
use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

const FIRST_CHUNK: u64 = 1 << 20; // small first chunk: fast start and seeks
const CHUNK: u64 = 8 << 20;
/// How long a freshly handed-out stream URL may answer 403 before it counts as refused.
const FRESH_URL_WAIT: std::time::Duration = std::time::Duration::from_secs(6);

// Key by the complete signed URL. Keep only immutable VOD playlists here.
type PlaylistCache = VecDeque<(String, Arc<str>)>;
static PLAYLISTS: Mutex<PlaylistCache> = Mutex::new(VecDeque::new());

fn cached_playlist(url: &str) -> Option<Arc<str>> {
    PLAYLISTS
        .lock()
        .iter()
        .find(|(key, _)| key == url)
        .map(|(_, text)| text.clone())
}

pub(crate) fn remember_media_playlist(url: &str, text: Arc<str>) {
    if text.lines().any(|l| l.trim() == "#EXT-X-ENDLIST") {
        remember_vod_playlist(url, text);
    }
}

pub(crate) fn remember_vod_playlist(url: &str, text: Arc<str>) {
    const MAX_BYTES: usize = 8 << 20;
    if text.len() > MAX_BYTES / 2 || !text.starts_with("#EXTM3U") {
        return;
    }
    let mut cache = PLAYLISTS.lock();
    if cache.iter().any(|(key, _)| key == url) {
        return;
    }
    let mut bytes = text.len() + cache.iter().map(|(_, p)| p.len()).sum::<usize>();
    while cache.len() >= 16 || bytes > MAX_BYTES {
        let Some((_, old)) = cache.pop_front() else { break };
        bytes -= old.len();
    }
    cache.push_back((url.to_owned(), text));
}

const MAX_ENTRIES: usize = 60_000;
// Every segment of the video and audio playlists of the playing video must fit:
// 2 × 20 000 segments of 5.33 s is about 29 h. Fewer evicted a 14 h video's first
// playlist while its second was being rewritten, so mpv skipped those segments.
const KEEP_MEDIA_ENTRIES: usize = 40_000;
const MAX_HLS_ENTRIES: usize = 1_024;

struct Entry {
    url: String,
    len: Option<u64>,
    mime: String,
    added: std::time::Instant,
    last_used: u64,
}

#[derive(Default)]
struct StreamTable {
    streams: HashMap<u64, Entry>,
    /// Deduplication index: mime -> (url -> id), kept in sync with `streams`.
    by_key: HashMap<String, HashMap<String, u64>>,
    next: u64,
    use_seq: u64,
}

impl StreamTable {
    fn touch(&mut self) -> u64 {
        self.use_seq = self.use_seq.wrapping_add(1);
        self.use_seq
    }

    fn register(&mut self, url: &str, len: Option<u64>, mime: &str) -> u64 {
        let used = self.touch();
        if let Some(id) = self
            .by_key
            .get(mime)
            .and_then(|urls| urls.get(url).copied())
        {
            if let Some(entry) = self.streams.get_mut(&id) {
                entry.last_used = used;
                if entry.len.is_none() {
                    entry.len = len;
                }
                return id;
            }
        }
        self.next += 1;
        let id = self.next;
        if self.streams.len() >= MAX_ENTRIES {
            self.evict();
        }
        self.streams.insert(
            id,
            Entry {
                url: url.to_string(),
                len,
                mime: mime.to_string(),
                added: std::time::Instant::now(),
                last_used: used,
            },
        );
        self.by_key
            .entry(mime.to_string())
            .or_default()
            .insert(url.to_string(), id);
        id
    }

    fn get_url(&mut self, id: u64) -> Option<String> {
        let used = self.touch();
        let entry = self.streams.get_mut(&id)?;
        entry.last_used = used;
        Some(entry.url.clone())
    }

    fn get_stream(&mut self, id: u64) -> Option<(String, Option<u64>, String, std::time::Instant)> {
        let used = self.touch();
        let entry = self.streams.get_mut(&id)?;
        entry.last_used = used;
        Some((
            entry.url.clone(),
            entry.len,
            entry.mime.clone(),
            entry.added,
        ))
    }

    fn set_len(&mut self, id: u64, len: u64) {
        if let Some(entry) = self.streams.get_mut(&id) {
            entry.len = Some(len);
        }
    }

    fn evict(&mut self) {
        // Evict least-recently-used non-HLS entries first so active/recent HLS
        // playlists are never displaced by live segment churn.
        let mut media: Vec<(u64, u64)> = self
            .streams
            .iter()
            .filter(|(_, e)| e.mime != HLS)
            .map(|(&id, e)| (e.last_used, id))
            .collect();
        if media.len() > KEEP_MEDIA_ENTRIES {
            let remove_count = media.len() - KEEP_MEDIA_ENTRIES;
            media.select_nth_unstable_by_key(remove_count, |&(used, _)| used);
            for &(_, id) in &media[..remove_count] {
                self.remove(id);
            }
        }
        let mut hls: Vec<(u64, u64)> = self
            .streams
            .iter()
            .filter(|(_, e)| e.mime == HLS)
            .map(|(&id, e)| (e.last_used, id))
            .collect();
        if hls.len() > MAX_HLS_ENTRIES {
            let remove_count = hls.len() - MAX_HLS_ENTRIES;
            hls.select_nth_unstable_by_key(remove_count, |&(used, _)| used);
            for &(_, id) in &hls[..remove_count] {
                self.remove(id);
            }
        }
    }

    fn remove(&mut self, id: u64) {
        if let Some(entry) = self.streams.remove(&id) {
            if let Some(urls) = self.by_key.get_mut(&entry.mime) {
                if urls.get(&entry.url).copied() == Some(id) {
                    urls.remove(&entry.url);
                }
                if urls.is_empty() {
                    self.by_key.remove(&entry.mime);
                }
            }
        }
    }
}

struct Proxy {
    port: u16,
    /// Any local process can reach a loopback port, so every URL carries this
    /// secret first and requests without it are refused.
    token: String,
    table: Mutex<StreamTable>,
}

fn proxy() -> Option<&'static Proxy> {
    static P: OnceLock<Option<Proxy>> = OnceLock::new();
    P.get_or_init(|| {
        let listener = TcpListener::bind("127.0.0.1:0").ok()?;
        let port = listener.local_addr().ok()?.port();
        std::thread::Builder::new()
            .name("stream-proxy".into())
            .spawn(move || {
                for conn in listener.incoming().flatten() {
                    std::thread::spawn(move || {
                        let _ = serve(conn);
                    });
                }
            })
            .ok()?;
        let token = {
            use rand::Rng;
            let mut rng = rand::rng();
            (0..24).map(|_| format!("{:02x}", rng.random::<u8>())).collect()
        };
        Some(Proxy { port, token, table: Mutex::new(StreamTable::default()) })
    })
    .as_ref()
}

impl Proxy {
    /// Where every local URL starts: the port and the secret.
    fn base(&self) -> String {
        format!("http://127.0.0.1:{}/{}", self.port, self.token)
    }
}

/// The request path after the secret, or None when the secret is missing or wrong.
fn strip_token<'a>(path: &'a str, token: &str) -> Option<&'a str> {
    let rest = path.strip_prefix('/')?;
    let given = rest.get(..token.len())?;
    let same = given.bytes().zip(token.bytes()).fold(0u8, |acc, (a, b)| acc | (a ^ b)) == 0;
    let rest = &rest[token.len()..];
    (same && rest.starts_with('/')).then_some(rest)
}

/// Marks entries served as HLS playlists / plain pass-through instead of ranged media.
const HLS: &str = "#hls";
const PASS: &str = "#pass";

fn register(p: &Proxy, url: &str, len: Option<u64>, mime: &str) -> u64 {
    p.table.lock().register(url, len, mime)
}

/// Returns a local URL that serves `url` to mpv. Non-googlevideo URLs pass through.
pub fn local_url(url: &str, len: Option<u64>, mime: &str) -> String {
    if !url.contains("googlevideo.com") {
        return url.to_string();
    }
    let Some(p) = proxy() else { return url.to_string() };
    let id = register(p, url, len, mime);
    format!("{}/s/{id}", p.base())
}

/// Serves an HLS master playlist to mpv through the proxy. Every playlist and
/// segment is fetched by the app (so it uses the app's network settings, e.g.
/// IPv4 only, which the stream URLs are bound to), and variants taller than
/// `max_height` (0 = no limit) are left out so mpv plays the chosen quality.
pub fn local_hls(url: &str, max_height: u32, audio: Option<&str>) -> String {
    playback_hls(url, max_height, audio, false)
}

pub(super) fn playback_hls(url: &str, max_height: u32, audio: Option<&str>, prefer_avc: bool) -> String {
    let Some(p) = proxy() else { return url.to_string() };
    let id = register(p, url, None, HLS);
    let mut url = format!("{}/h/{id}.m3u8?max={max_height}", p.base());
    if let Some(audio) = audio {
        url.push_str("&audio=");
        url.push_str(&crate::api::http::urlencode(audio));
    }
    if prefer_avc {
        url.push_str("&avc=1");
    }
    url
}

/// Serves a single HTTP(S) resource (such as a caption track) through the
/// authenticated local proxy so mpv uses the app's configured SOCKS/HTTP proxy.
pub fn local_pass(url: &str) -> String {
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return url.to_string();
    }
    let Some(p) = proxy() else { return url.to_string() };
    let id = register(p, url, None, PASS);
    format!("{}/p/{id}", p.base())
}

const CAPTION: &str = "text/vtt";
// Auto-generated tracks also get the repeated-line fix for rolling captions.
const CAPTION_ASR: &str = "text/vtt; asr";

/// Serves normalized VOD captions, falling back to the original track. `subrandr` says whether
/// mpv can render YouTube's styled srv3 captions itself (`subrandr-version` is set).
pub(super) fn local_caption(track: &crate::api::types::CaptionTrack, subrandr: bool) -> String {
    let url = &track.url;
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return url.to_string();
    }
    let Some(p) = proxy() else { return url.to_string() };
    let id = register(p, url, None, if track.auto { CAPTION_ASR } else { CAPTION });
    match track.srv3_url.as_deref().filter(|_| subrandr && !track.auto) {
        Some(srv3) => format!("{}/c/{id}.vtt?srv3={}", p.base(), register(p, srv3, None, PASS)),
        None => format!("{}/c/{id}.vtt", p.base()),
    }
}

/// Render a caption track for mpv. Styled tracks are served as their srv3 version when mpv
/// renders it through subrandr (it sniffs the content, so the `.vtt` URL does not matter).
/// Everything else is normalized WebVTT. The flag is false when a wanted srv3 version could not
/// be fetched, so the plain fallback is not cached in its place.
fn render_caption(raw: &str, auto: bool, srv3_url: Option<&str>) -> Option<(String, &'static str, bool)> {
    let Some(url) = srv3_url.filter(|_| super::captions::is_styled(raw)) else {
        return Some((super::captions::render_webvtt(raw, auto)?, "text/vtt", true));
    };
    match crate::api::http::get_text(url).ok().filter(|srv3| srv3.contains("<timedtext")) {
        Some(srv3) => Some((srv3, "application/xml", true)),
        None => Some((super::captions::render_webvtt(raw, auto)?, "text/vtt", false)),
    }
}

/// Set when YouTube refused to translate a caption track and the original was served instead.
static TRANSLATION_REFUSED: AtomicBool = AtomicBool::new(false);

/// Whether a caption translation was refused since the last call.
pub(super) fn take_translation_refused() -> bool {
    TRANSLATION_REFUSED.swap(false, Ordering::Relaxed)
}

/// The untranslated version of a caption URL, or None when it asks for no translation.
fn without_translation(url: &str) -> Option<String> {
    let (base, query) = url.split_once('?')?;
    let kept: Vec<&str> = query.split('&').filter(|p| !p.starts_with("tlang=")).collect();
    (kept.len() < query.split('&').count()).then(|| format!("{base}?{}", kept.join("&")))
}

type CaptionBody = (Arc<[u8]>, &'static str);

// mpv can probe and reopen the same caption track; keep its ranges consistent. `key` is the
// caption path, which names the track and its srv3 variant.
fn caption_body(key: &str, url: &str, auto: bool, srv3_url: Option<&str>) -> Option<CaptionBody> {
    static CACHE: Mutex<VecDeque<(String, CaptionBody)>> = Mutex::new(VecDeque::new());
    const MAX_CACHE: usize = 32 * 1024 * 1024;
    if let Some(body) = CACHE.lock().iter().find(|(k, _)| k == key).map(|(_, body)| body.clone()) {
        return Some(body);
    }
    let Ok(raw) = crate::api::http::get_bytes(url, &[]) else {
        // YouTube limits how often it translates (HTTP 429): show the original captions then.
        let original = without_translation(url)?;
        let body = caption_body(&format!("{key}#original"), &original, auto, srv3_url.and_then(without_translation).as_deref())?;
        // mpv opens a track more than once: report it once.
        static REPORTED: Mutex<Option<(String, std::time::Instant)>> = Mutex::new(None);
        let mut reported = REPORTED.lock();
        if !reported.as_ref().is_some_and(|(k, at)| k == key && at.elapsed().as_secs() < 10) {
            *reported = Some((key.to_string(), std::time::Instant::now()));
            TRANSLATION_REFUSED.store(true, Ordering::Relaxed);
        }
        return Some(body);
    };
    let (bytes, mime, cache) = std::str::from_utf8(&raw)
        .ok()
        .and_then(|text| render_caption(text, auto, srv3_url))
        .map_or((raw, "text/vtt", true), |(text, mime, cache)| (text.into_bytes(), mime, cache));
    let body: CaptionBody = (bytes.into(), mime);
    if cache && body.0.len() <= MAX_CACHE {
        let mut cache = CACHE.lock();
        // Another probe may have cached the track during the fetch.
        if let Some(old) = cache.iter().find(|(k, _)| k == key).map(|(_, body)| body.clone()) {
            return Some(old);
        }
        let mut size = cache.iter().map(|(_, (b, _))| b.len()).sum::<usize>() + body.0.len();
        while cache.len() >= 16 || size > MAX_CACHE {
            let Some((_, (old, _))) = cache.pop_front() else { break };
            size -= old.len();
        }
        cache.push_back((key.to_string(), body.clone()));
    }
    Some(body)
}

pub(super) fn hls_attr(line: &str, key: &str) -> Option<String> {
    // match KEY= at an attribute boundary (so AUDIO= doesn't hit "VIDEO-RANGE=..."-like names)
    let mut search = line;
    loop {
        let i = search.find(&format!("{key}="))?;
        let before = search[..i].chars().last();
        let rest = &search[i + key.len() + 1..];
        if matches!(before, Some(':') | Some(',')) {
            return Some(match rest.strip_prefix('"') {
                Some(q) => q.split('"').next()?.to_string(),
                None => rest.split(',').next()?.to_string(),
            });
        }
        search = rest;
    }
}

/// Reduces a master playlist to the one variant mpv should play (best fit for
/// `max_height` and the codec preference) plus its default audio rendition.
/// ffmpeg opens every playlist a master lists before starting, so serving the
/// full master (often 30+ playlists) delays the start by many seconds.
pub(super) fn select_master(text: &str, max_height: u32, audio_name: Option<&str>, prefer_avc: bool) -> Option<String> {
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let mut header = Vec::new();
    let mut medias = Vec::new();
    let mut variants: Vec<(&str, &str)> = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let l = lines[i];
        if l.starts_with("#EXT-X-STREAM-INF") {
            if let Some(u) = lines.get(i + 1).filter(|u| !u.starts_with('#')) {
                variants.push((l, u));
                i += 2;
                continue;
            }
        } else if l.starts_with("#EXT-X-MEDIA") {
            medias.push(l);
        } else if l.starts_with("#EXT-X-I-FRAME-STREAM-INF") || !l.starts_with('#') {
            // i-frame playlists aren't needed for playback
        } else {
            header.push(l);
        }
        i += 1;
    }
    let class = |l: &str| -> u32 {
        hls_attr(l, "RESOLUTION")
            .and_then(|r| r.split_once('x').and_then(|(w, h)| Some(crate::api::streams::quality_class(w.parse().ok()?, h.parse().ok()?))))
            .unwrap_or(0)
    };
    let pref = crate::store::settings_snapshot().codec_pref.clone();
    let codec_rank = |l: &str| -> u32 {
        let c = hls_attr(l, "CODECS").unwrap_or_default().to_lowercase();
        let kind = if c.contains("av01") { "av1" } else if c.contains("vp09") || c.contains("vp9") { "vp9" } else { "h264" };
        if kind == pref { 3 } else if kind == "h264" { 2 } else { 1 }
    };
    let bw = |l: &str| hls_attr(l, "BANDWIDTH").and_then(|b| b.parse::<u64>().ok()).unwrap_or(0);
    let compatible = |l: &str| prefer_avc && crate::api::streams::is_avc(&hls_attr(l, "CODECS").unwrap_or_default());
    let fits: Vec<&(&str, &str)> = variants.iter().filter(|(l, _)| max_height == 0 || class(l) <= max_height).collect();
    let chosen = if fits.is_empty() {
        variants.iter().min_by_key(|(l, _)| (class(l), bw(l)))
    } else {
        fits.into_iter().max_by_key(|(l, _)| (compatible(l), class(l), !crate::api::streams::is_hdr_codecs(&hls_attr(l, "CODECS").unwrap_or_default()), codec_rank(l), bw(l)))
    };
    let (inf, uri) = chosen?;
    let mut out = String::new();
    for h in header {
        out.push_str(h);
        out.push('\n');
    }
    if let Some(group) = hls_attr(inf, "AUDIO") {
        let in_group: Vec<&&str> = medias
            .iter()
            .filter(|m| hls_attr(m, "TYPE").as_deref() == Some("AUDIO") && hls_attr(m, "GROUP-ID").as_deref() == Some(group.as_str()))
            .collect();
        // the requested track, else the original, else the default, else the first
        let name_of = |m: &str| crate::api::streams::hls_media_name(m).unwrap_or_default();
        let audio = audio_name
            .and_then(|want| in_group.iter().find(|m| name_of(m) == want))
            .or_else(|| in_group.iter().find(|m| m.contains("acont=original") || m.contains("acont%3Doriginal") || crate::api::streams::is_original_audio_label(&name_of(m))))
            .or_else(|| in_group.iter().find(|m| hls_attr(m, "DEFAULT").as_deref() == Some("YES")))
            .or_else(|| in_group.first())
            .copied();
        if let Some(m) = audio {
            out.push_str(m);
            out.push('\n');
        }
    }
    out.push_str(inf);
    out.push('\n');
    out.push_str(uri);
    out.push('\n');
    Some(out)
}

/// Rewrites one playlist so all its URLs point back at the proxy. Whether a
/// URI is another playlist or media is decided by the tag it belongs to.
fn rewrite_playlist(p: &Proxy, base: &str, text: &str, max_height: u32) -> String {
    let fragmented_mp4 = text.lines().any(|line| line.trim_start().starts_with("#EXT-X-MAP:"));
    let local = |u: &str, playlist: bool| -> String {
        let Some(url) = playlist_url(base, u) else {
            return format!("{}/invalid", p.base());
        };
        if playlist {
            format!("{}/h/{}.m3u8?max=0", p.base(), register(p, &url, None, HLS))
        } else {
            // libavformat checks segment extensions against the detected
            // container. YouTube often identifies the segment only by a number.
            let path = url.split(['?', '#']).next().unwrap_or(&url);
            let extension = path.rsplit('/').next().and_then(|s| s.rsplit_once('.')).map(|(_, ext)| ext);
            let ext = match extension {
                Some(ext) if !ext.is_empty() && ext.len() <= 8 && ext.bytes().all(|c| c.is_ascii_alphanumeric()) => ext,
                _ if fragmented_mp4 => "m4s",
                _ => "ts",
            };
            format!("{}/p/{}.{ext}", p.base(), register(p, &url, None, PASS))
        }
    };
    let lines: Vec<&str> = text.lines().collect();
    // which variants fit the quality limit (if none do, keep them all)
    let height_of = |l: &str| -> Option<u32> {
        let r = l.split("RESOLUTION=").nth(1)?.split(',').next()?;
        let (w, h) = r.split_once('x')?;
        Some(crate::api::streams::quality_class(w.parse().ok()?, h.parse().ok()?))
    };
    let any_fits = max_height == 0
        || lines.iter().any(|l| l.starts_with("#EXT-X-STREAM-INF") && height_of(l).map(|h| h <= max_height).unwrap_or(true));
    let mut out = String::with_capacity(text.len());
    let mut skip_next_uri = false;
    let mut next_is_playlist = false;
    for line in lines {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        if t.starts_with("#EXT-X-STREAM-INF") {
            if any_fits && max_height > 0 && height_of(t).map(|h| h > max_height).unwrap_or(false) {
                skip_next_uri = true;
                continue;
            }
            next_is_playlist = true;
        }
        if !t.starts_with('#') {
            if skip_next_uri {
                skip_next_uri = false;
                continue;
            }
            out.push_str(&local(t, next_is_playlist));
            next_is_playlist = false;
            out.push('\n');
            continue;
        }
        // tags carrying URIs: renditions / i-frame lists are playlists, EXT-X-MAP and keys are media
        if let Some(i) = t.find("URI=\"") {
            let rest = &t[i + 5..];
            if let Some(j) = rest.find('"') {
                let u = &rest[..j];
                let playlist = t.starts_with("#EXT-X-MEDIA") || t.starts_with("#EXT-X-I-FRAME-STREAM-INF");
                out.push_str(&t[..i + 5]);
                out.push_str(&local(u, playlist));
                out.push_str(&rest[j..]);
                out.push('\n');
                continue;
            }
        }
        out.push_str(t);
        out.push('\n');
    }
    out
}

pub(super) fn playlist_url(base: &str, uri: &str) -> Option<String> {
    if uri.starts_with("https://") || uri.starts_with("http://") {
        return Some(uri.to_owned());
    }
    let resolved = url::Url::parse(base).ok()?.join(uri).ok()?;
    matches!(resolved.scheme(), "https" | "http").then(|| resolved.into())
}

fn serve_playlist(conn: &mut TcpStream, p: &Proxy, url: &str, max_height: u32, audio: Option<&str>, prefer_avc: bool) -> std::io::Result<()> {
    let mut text = cached_playlist(url);
    if text.is_none() {
        if let Some(Slot::Playlist(playlist)) = take_opening(url) {
            text = Some(playlist);
        }
    }
    if text.is_none() {
        text = super::shorts_preload::cached(url)
            .and_then(|media| std::str::from_utf8(&media.bytes).ok().map(Arc::from));
    }
    if text.is_none() {
        if let Ok(mut r) = request_hops(url, &OpenPlan::new(None, std::time::Duration::from_secs(25))) {
            if let Ok(body) = r.body_mut().with_config().limit(16 << 20).read_to_string() {
                let body: Arc<str> = body.into();
                remember_media_playlist(url, body.clone());
                text = Some(body);
            }
        }
    }
    let Some(text) = text else {
        // A DPI-shaped link can delay the TLS handshake past every retry. Let
        // mpv's libcurl try the same playlist directly: its TLS fingerprint
        // differs and it can succeed where our agent keeps timing out.
        write!(conn, "HTTP/1.1 302 Found\r\nLocation: {url}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")?;
        return conn.flush();
    };
    register_playlist_order(url, &text);
    let selected = text.contains("#EXT-X-STREAM-INF").then(|| select_master(&text, max_height, audio, prefer_avc)).flatten();
    let body = rewrite_playlist(p, url, selected.as_deref().unwrap_or(&text), max_height);
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/vnd.apple.mpegurl\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    conn.write_all(head.as_bytes())?;
    conn.write_all(body.as_bytes())?;
    conn.flush()
}

#[derive(Clone, Copy)]
struct PassSpan {
    start: u64,
    len: Option<u64>,
    total: Option<u64>,
}

fn invalid_pass(message: &str) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidData, message)
}

/// Describe the bytes carried by the HTTP response, not the requested range.
fn pass_span(
    r: &ureq::http::Response<ureq::Body>,
    requested: Option<(u64, Option<u64>)>,
) -> std::io::Result<PassSpan> {
    let hdr = |name: &str| r.headers().get(name).and_then(|v| v.to_str().ok());
    if r.headers().contains_key("content-encoding")
        && !hdr("content-encoding").is_some_and(|v| v.eq_ignore_ascii_case("identity"))
    {
        return Err(invalid_pass("encoded media response cannot be resumed by byte offset"));
    }
    let length = if r.headers().contains_key("content-length") {
        Some(hdr("content-length").and_then(|v| v.parse::<u64>().ok())
            .ok_or_else(|| invalid_pass("invalid media Content-Length"))?)
    } else {
        None
    };
    match r.status().as_u16() {
        200 if matches!(requested, None | Some((0, None))) => {
            Ok(PassSpan { start: 0, len: length, total: length })
        }
        206 => {
            let (wanted_start, wanted_end) = requested
                .ok_or_else(|| invalid_pass("unexpected partial media response"))?;
            let (positions, size) = hdr("content-range")
                .and_then(|v| v.strip_prefix("bytes "))
                .and_then(|v| v.split_once('/'))
                .ok_or_else(|| invalid_pass("missing or malformed media Content-Range"))?;
            let (first, last) = positions.split_once('-')
                .and_then(|(a, b)| Some((a.parse::<u64>().ok()?, b.parse::<u64>().ok()?)))
                .ok_or_else(|| invalid_pass("invalid media Content-Range positions"))?;
            let total = if size == "*" {
                None
            } else {
                Some(size.parse::<u64>().map_err(|_| invalid_pass("invalid media total size"))?)
            };
            let len = last.checked_sub(first).and_then(|n| n.checked_add(1))
                .ok_or_else(|| invalid_pass("invalid media Content-Range length"))?;
            if first != wanted_start
                || wanted_end.is_some_and(|end| last > end)
                || total.is_some_and(|n| last >= n)
                || length.is_some_and(|n| n != len)
            {
                return Err(invalid_pass("media Content-Range does not match request"));
            }
            Ok(PassSpan { start: first, len: Some(len), total })
        }
        _ => Err(invalid_pass("unexpected media response status or ignored initial range")),
    }
}

/// Validate a recovery response and determine the number of bytes to discard
/// from its body. A known original length is never enlarged by a retry.
fn resume_pass_span(
    r: &ureq::http::Response<ureq::Body>,
    original: &mut PassSpan,
    offset: u64,
    expected: &mut Option<u64>,
) -> std::io::Result<u64> {
    let end = expected.map(|len| original.start + (len - 1));
    let whole = r.status().as_u16() == 200;
    let resumed = pass_span(r, if whole { None } else { Some((offset, end)) })?;
    if let (Some(a), Some(b)) = (original.total, resumed.total) {
        if a != b {
            return Err(invalid_pass("media representation length changed during resume"));
        }
    }

    if whole {
        // Range ignored: the body starts at zero. Only the requested suffix
        // will be forwarded, even if the server sends the entire resource.
        if let Some(total) = resumed.total {
            if offset > total || end.is_some_and(|last| last >= total) {
                return Err(invalid_pass("full resume response cannot cover requested bytes"));
            }
            if expected.is_none() {
                *expected = Some(total - original.start);
            }
        }
        original.total = original.total.or(resumed.total);
        return Ok(offset);
    }

    let len = resumed.len.ok_or_else(|| invalid_pass("missing resumed range length"))?;
    if let Some(last) = end {
        if len != last - offset + 1 {
            return Err(invalid_pass("resumed range does not reach original end"));
        }
    } else {
        // An initially lengthless full response needs a known representation
        // end before a partial response can prove it completed that response.
        let total = resumed.total
            .ok_or_else(|| invalid_pass("cannot establish end of resumed media"))?;
        if len != total - offset {
            return Err(invalid_pass("resumed range does not reach representation end"));
        }
        *expected = Some(total - original.start);
    }
    original.total = original.total.or(resumed.total);
    Ok(0)
}

/// Plain pass-through (HLS segments): forwards the request and streams the reply.
fn serve_pass(conn: &mut TcpStream, url: &str, range: Option<(u64, Option<u64>)>, head_only: bool) -> std::io::Result<()> {
    if matches!(range, None | Some((0, None))) && !head_only {
        if let Some(Slot::Segment(response)) = take_opening(url) {
            return relay_pass(conn, url, range, false, *response);
        }
    }
    if let Some(media) = super::shorts_preload::cached(url) {
        let total = media.total;
        let (start, end) = range.unwrap_or((0, None));
        let end = end.unwrap_or(total - 1).min(total - 1);
        if start <= end && end < media.bytes.len() as u64 {
            if range.is_some() {
                write!(conn, "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {start}-{end}/{total}\r\n")?;
            } else {
                conn.write_all(b"HTTP/1.1 200 OK\r\n")?;
            }
            write!(conn, "Content-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", media.mime, end - start + 1)?;
            if !head_only {
                conn.write_all(&media.bytes[start as usize..=end as usize])?;
                media.record_served(end - start + 1);
            }
            return conn.flush();
        }
    }
    if matches!(range, None | Some((0, None))) && !head_only
        && std::env::var_os("ST_DISABLE_HLS_PREFETCH").is_none()
        && is_indexed_segment(url)
    {
        return serve_streaming_segment(conn, url);
    }
    let Some(r) = open_pass(url, range) else {
        // Same fallback as for playlists: redirect the segment to mpv's
        // libcurl instead of returning 502 when our agent cannot reach the CDN.
        write!(conn, "HTTP/1.1 302 Found\r\nLocation: {url}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")?;
        return conn.flush();
    };
    relay_pass(conn, url, range, head_only, r)
}

fn relay_pass(
    conn: &mut TcpStream,
    url: &str,
    range: Option<(u64, Option<u64>)>,
    head_only: bool,
    r: ureq::http::Response<ureq::Body>,
) -> std::io::Result<()> {
    let status = r.status().as_u16();
    let mut span = match pass_span(&r, range) {
        Ok(span) => span,
        Err(e) => {
            if crate::perf::on() {
                eprintln!("[proxy] invalid media response: {e}");
            }
            return conn.write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        }
    };
    let hdr = |k: &str| r.headers().get(k).and_then(|v| v.to_str().ok()).map(str::to_string);
    let mut head = format!(
        "HTTP/1.1 {status} {}\r\nContent-Type: {}\r\nConnection: close\r\n",
        if status == 206 { "Partial Content" } else { "OK" },
        hdr("content-type").unwrap_or_else(|| "application/octet-stream".into())
    );
    let mut expected = span.len;
    let chunked = expected.is_none();
    if let Some(l) = expected {
        head.push_str(&format!("Content-Length: {l}\r\n"));
    } else {
        head.push_str("Transfer-Encoding: chunked\r\n");
    }
    if let Some(cr) = hdr("content-range") {
        head.push_str(&format!("Content-Range: {cr}\r\n"));
    }
    // A strong validator, when supplied, helps detect a changed representation.
    let etag = hdr("etag").filter(|tag| tag.starts_with('"') && tag.ends_with('"'));
    head.push_str("\r\n");
    conn.write_all(head.as_bytes())?;
    if head_only {
        return Ok(());
    }
    let mut body = r.into_body().into_reader();
    let mut sent = 0u64;
    let mut resumes = 0;
    let mut buf = [0; 32 * 1024];
    let mut writer = std::io::BufWriter::with_capacity(buf.len() + 32, conn);
    loop {
        if expected == Some(sent) {
            break;
        }
        let limit = expected.map_or(buf.len() as u64, |n| (n - sent).min(buf.len() as u64)) as usize;
        let error = match body.read(&mut buf[..limit]) {
            Ok(0) if expected.is_none() => break,
            Ok(0) => std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "incomplete media response"),
            Ok(n) => {
                if chunked {
                    write!(writer, "{n:x}\r\n")?;
                    writer.write_all(&buf[..n])?;
                    writer.write_all(b"\r\n")?;
                } else {
                    writer.write_all(&buf[..n])?;
                }
                writer.flush()?;
                sent += n as u64;
                continue;
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => e,
        };
        if crate::perf::on() {
            eprintln!("[proxy] segment read error after {sent} bytes: {error}");
        }
        resumes += 1;
        if resumes > 5 {
            return Err(error);
        }
        let offset = span.start.checked_add(sent)
            .ok_or_else(|| invalid_pass("media resume offset overflow"))?;
        let end = expected.map(|len| span.start + (len - 1));
        let Some(r) = open_pass(url, Some((offset, end))) else { return Err(error) };
        if let Some(tag) = etag.as_deref() {
            if r.headers().get("etag").is_some_and(|v| v.to_str().ok() != Some(tag)) {
                return Err(invalid_pass("media ETag changed during resume"));
            }
        }
        let skip = resume_pass_span(&r, &mut span, offset, &mut expected)?;
        body = r.into_body().into_reader();
        if skip != 0 && std::io::copy(&mut (&mut body).take(skip), &mut std::io::sink())? != skip {
            return Err(std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "incomplete media prefix"));
        }
    }
    // Only finish a chunked response after the original span has completed.
    // Errors above close the connection without sending the terminating chunk.
    if chunked {
        writer.write_all(b"0\r\n\r\n")?;
    }
    writer.flush()
}

fn format_elapsed(d: std::time::Duration) -> String {
    format!("{:.2}s", d.as_secs_f64())
}

/// Timeout for one TCP connect + TLS handshake on the manual-hop agent.
/// Healthy DPI-bypassed handshakes to googlevideo complete in 20-160 ms (p99 ~162 ms
/// measured), while a middlebox-dropped ClientHello never answers. Abandoning a
/// stalled handshake after ~650 ms lets retries roll fresh connections ~3x sooner
/// than the old 2 s timeout without cutting off healthy handshakes.
/// Env `ST_OPENPASS_CONN_TIMEOUT_MS` overrides the default of 650 ms.
fn open_connect_timeout() -> std::time::Duration {
    let ms = std::env::var("ST_OPENPASS_CONN_TIMEOUT_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|ms| *ms > 0)
        .unwrap_or(650);
    std::time::Duration::from_millis(ms)
}

/// Max wait for response headers after sending a hop request. Healthy GVS header
/// latency is ~20-150 ms; a post-handshake stall should be retried on a fresh
/// connection rather than tying up a slot for 6+ s. Env `ST_OPENPASS_RECV_TIMEOUT_MS`.
fn open_recv_timeout() -> std::time::Duration {
    let ms = std::env::var("ST_OPENPASS_RECV_TIMEOUT_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|ms| *ms > 0)
        .unwrap_or(2500);
    std::time::Duration::from_millis(ms)
}

/// Delay after which a still-running hop attempt gets parallel "hedge" attempts
/// (fresh sockets and fresh SNI case masks). Healthy pooled/fast attempts finish
/// within this window and never trigger extra requests. Env `ST_OPENPASS_HEDGE_MS`.
fn open_hedge_delay() -> std::time::Duration {
    let ms = std::env::var("ST_OPENPASS_HEDGE_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(250);
    std::time::Duration::from_millis(ms)
}

/// Overall header budget for a whole manual redirect chain. Unlike ureq's
/// `timeout_global`, this only bounds acquiring the final response (headers) —
/// once returned, the caller streams the body limited only by `timeout_per_read`.
/// Env `ST_OPENPASS_BUDGET_MS` overrides the default of 30000 ms.
fn open_budget() -> std::time::Duration {
    let ms = std::env::var("ST_OPENPASS_BUDGET_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|ms| *ms > 0)
        .unwrap_or(30_000);
    std::time::Duration::from_millis(ms)
}

struct OpenPlan {
    range: Option<String>,
    max_redirects: u32,
    hop_attempts: u32,
    budget: std::time::Duration,
    hedge_delay: std::time::Duration,
}

impl OpenPlan {
    fn new(range: Option<String>, budget: std::time::Duration) -> Self {
        let hop_attempts = std::env::var("ST_OPENPASS_HOP_ATTEMPTS")
            .ok()
            .and_then(|v| v.parse::<u32>().ok())
            .filter(|n| *n > 0)
            .unwrap_or(200);
        Self { range, max_redirects: 8, hop_attempts, budget, hedge_delay: open_hedge_delay() }
    }
}

enum HopFailure {
    /// The server answered with a non-retried 4xx status.
    Http(Box<ureq::http::Response<ureq::Body>>),
    /// Transport failure / 5xx retries exhausted, or the header budget ran out.
    Transport(ureq::Error),
    /// Redirect loop limit exceeded, or a 3xx lacked a usable http(s) Location.
    Redirect,
}

fn base_host_for_log(raw: &str) -> String {
    url::Url::parse(raw).ok().and_then(|u| u.host_str().map(str::to_owned)).unwrap_or_default()
}

fn short_url(raw: &str) -> String {
    if let Ok(u) = url::Url::parse(raw) {
        let host = u.host_str().unwrap_or("?");
        let port = u.port().map(|p| format!(":{p}")).unwrap_or_default();
        let path: String = u.path().chars().take(120).collect();
        return format!("{host}{port}{path}");
    }
    raw[..raw.len().min(120)].to_string()
}

enum AttemptOutcome {
    Response(ureq::http::Response<ureq::Body>),
    Error(ureq::Error),
}

/// Performs one single HTTP GET attempt on the shared agent (runs in a worker
/// thread of the hedge coordinator) and reports its own elapsed time.
fn one_hop_attempt(
    agent: &ureq::Agent,
    url: &str,
    range: Option<&str>,
) -> (std::time::Duration, AttemptOutcome) {
    let t0 = std::time::Instant::now();
    let mut req = agent
        .get(url)
        .header("User-Agent", crate::api::http::BROWSER_UA)
        .header("Accept-Encoding", "identity");
    if let Some(rg) = range {
        req = req.header("Range", rg);
    }
    // Never set Host explicitly: ureq derives it from this hop's URI.
    match req.call() {
        Ok(r) => (t0.elapsed(), AttemptOutcome::Response(r)),
        Err(e) => (t0.elapsed(), AttemptOutcome::Error(e)),
    }
}

/// Follows redirects hop by hop and retries EACH hop independently. Retries use
/// hedged parallelism: attempt 1 runs alone; only if it has not answered within
/// `open_hedge_delay()` (typical sign of a middlebox-dropped ClientHello) further
/// attempts are launched in parallel (up to 4 in flight), each with a fresh socket
/// and a fresh SNI case pattern from `dpi.rs`. The first usable answer wins and
/// leftover workers finish on their own short timeouts and discard their result.
/// Healthy pooled/fast answers and deterministic 4xx (400/401/403/404) return after
/// a single attempt with no extra requests. Bounded by `plan.budget` (headers only)
/// and a safety cap `plan.hop_attempts`.
fn request_hops(url: &str, plan: &OpenPlan) -> Result<ureq::http::Response<ureq::Body>, HopFailure> {
    let dbg = std::env::var_os("ST_OPENPASS_DEBUG").is_some();
    let deadline = std::time::Instant::now() + plan.budget;
    let mut current_url = url.to_owned();
    let mut redirects = 0u32;
    const MAX_PARALLEL: u32 = 4;

    'hops: loop {
        let agent = open_agent(&current_url);
        let hedge_delay = plan.hedge_delay;
        let (tx, rx) = std::sync::mpsc::channel::<(u32, std::time::Duration, AttemptOutcome)>();
        let mut launched = 0u32;
        let mut active = 0u32;
        let mut last_err: Option<ureq::Error> = None;
        let mut fast_fails = 0u32;
        let hop_start = std::time::Instant::now();
        let mut next_launch_at = hop_start; // launch attempt #1 immediately

        // Result of this hop's attempts: move to next hop URL or finish request.
        enum HopStep {
            Redirect(String),
        }

        let step = 'hop_inner: loop {
            let now = std::time::Instant::now();
            if now >= deadline {
                break Err(HopFailure::Transport(last_err.unwrap_or(ureq::Error::ConnectionFailed)));
            }
            // Launch scheduled attempts (initial, backoff-next, or parallel hedge).
            if active < MAX_PARALLEL && now >= next_launch_at && launched < plan.hop_attempts {
                launched += 1;
                active += 1;
                let id = launched;
                let a = agent.clone();
                let u = current_url.clone();
                let rg = plan.range.clone();
                let wtx = tx.clone();
                let spawned = std::thread::Builder::new().spawn(move || {
                    let (dt, outcome) = one_hop_attempt(&a, &u, rg.as_deref());
                    let _ = wtx.send((id, dt, outcome));
                });
                if spawned.is_err() {
                    last_err = Some(ureq::Error::ConnectionFailed);
                    break Err(HopFailure::Transport(last_err.take().unwrap_or(ureq::Error::ConnectionFailed)));
                }
                next_launch_at = now + hedge_delay;
                continue;
            }
            if active == 0 {
                // No worker running and cannot launch more (limit or past schedule).
                if launched >= plan.hop_attempts {
                    break Err(HopFailure::Transport(last_err.unwrap_or(ureq::Error::ConnectionFailed)));
                }
                if next_launch_at >= deadline {
                    break Err(HopFailure::Transport(last_err.unwrap_or(ureq::Error::ConnectionFailed)));
                }
                // Small backoff after a fast failure before next sequential try.
                let wait = next_launch_at.saturating_duration_since(now);
                std::thread::sleep(wait);
                next_launch_at = std::time::Instant::now();
                continue;
            }

            // Compute how long to block waiting for a worker result.
            let mut wait_until = deadline;
            if active < MAX_PARALLEL && launched < plan.hop_attempts && next_launch_at < wait_until {
                wait_until = next_launch_at;
            }
            let wait = wait_until.saturating_duration_since(std::time::Instant::now());
            let msg = if wait.is_zero() {
                match rx.try_recv() {
                    Ok(v) => Ok(v),
                    Err(std::sync::mpsc::TryRecvError::Empty) => Err(std::sync::mpsc::RecvTimeoutError::Timeout),
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => Err(std::sync::mpsc::RecvTimeoutError::Disconnected),
                }
            } else {
                rx.recv_timeout(wait)
            };

            match msg {
                Ok((id, elapsed, outcome)) => {
                    active -= 1;
                    match outcome {
                        AttemptOutcome::Response(r) => {
                            let status = r.status().as_u16();
                            if matches!(status, 301 | 302 | 303 | 307 | 308) {
                                let location = r
                                    .headers()
                                    .get("location")
                                    .and_then(|v| v.to_str().ok())
                                    .map(str::to_owned);
                                drop(r);
                                let next = location
                                    .as_deref()
                                    .and_then(|loc| url::Url::parse(&current_url).ok()?.join(loc).ok());
                                let Some(next) = next.filter(|u| matches!(u.scheme(), "http" | "https")) else {
                                    if dbg {
                                        eprintln!("[open_pass] bad/missing Location on {status} from {} ({})", short_url(&current_url), location.as_deref().unwrap_or("<none>"));
                                    }
                                    break Err(HopFailure::Redirect);
                                };
                                redirects += 1;
                                if redirects > plan.max_redirects {
                                    if dbg {
                                        eprintln!("[open_pass] redirect limit {} exceeded at {}", plan.max_redirects, short_url(&current_url));
                                    }
                                    break Err(HopFailure::Redirect);
                                }
                                if dbg {
                                    eprintln!(
                                        "[open_pass] redirect {status} hop {} -> {} in {} (from {} attempt {id}, launched {launched})",
                                        redirects,
                                        short_url(next.as_str()),
                                        format_elapsed(elapsed),
                                        short_url(&current_url)
                                    );
                                }
                                break 'hop_inner Ok(HopStep::Redirect(next.to_string()));
                            }
                            if status < 400 {
                                if dbg {
                                    eprintln!(
                                        "[open_pass] OK {status} hop {} attempt {} in {} {} (launched {launched})",
                                        redirects + 1,
                                        id,
                                        format_elapsed(elapsed),
                                        short_url(&current_url)
                                    );
                                }
                                return Ok(r);
                            }
                            if matches!(status, 400 | 401 | 403 | 404) {
                                if dbg {
                                    let server = r.headers().get("server").and_then(|v| v.to_str().ok()).unwrap_or("?").to_string();
                                    let mut headers = String::new();
                                    for (name, value) in r.headers().iter() {
                                        headers.push_str(&format!("  {name}: {}\n", String::from_utf8_lossy(value.as_bytes())));
                                    }
                                    let itag = url::Url::parse(&current_url).ok().and_then(|u| {
                                        u.query_pairs().find(|(k, _)| k == "itag").map(|(_, v)| v.into_owned())
                                    }).or_else(|| current_url.split("/itag/").nth(1).and_then(|r| r.split('/').next()).map(str::to_owned));
                                    eprintln!(
                                        "[open_pass] fatal status {status} server={server} hop {} attempt {} in {} itag={itag:?} range={:?} host={}\n{headers}",
                                        redirects + 1,
                                        id,
                                        format_elapsed(elapsed),
                                        plan.range,
                                        base_host_for_log(&current_url),
                                    );
                                }
                                return Err(HopFailure::Http(Box::new(r)));
                            }
                            last_err = Some(ureq::Error::StatusCode(status));
                            if elapsed < hedge_delay { fast_fails += 1; } else { fast_fails = 0; }
                            if dbg {
                                eprintln!(
                                    "[open_pass] retryable status {status} hop {} attempt {} in {} {}",
                                    redirects + 1,
                                    id,
                                    format_elapsed(elapsed),
                                    short_url(&current_url)
                                );
                            }
                            drop(r);
                            if fast_fails >= 8 && active == 0 {
                                break Err(HopFailure::Transport(last_err.take().unwrap_or(ureq::Error::ConnectionFailed)));
                            }
                            if active == 0 {
                                next_launch_at = std::time::Instant::now() + std::time::Duration::from_millis(30);
                            }
                        }
                        AttemptOutcome::Error(e) => {
                            if dbg {
                                eprintln!(
                                    "[open_pass] ERR hop {} attempt {} {e} in {} {} (active {} of launched {})",
                                    redirects + 1,
                                    id,
                                    format_elapsed(elapsed),
                                    short_url(&current_url),
                                    active,
                                    launched
                                );
                            }
                            last_err = Some(e);
                            if elapsed < hedge_delay { fast_fails += 1; } else { fast_fails = 0; }
                            if fast_fails >= 8 {
                                break Err(HopFailure::Transport(last_err.take().unwrap_or(ureq::Error::ConnectionFailed)));
                            }
                            if active == 0 {
                                next_launch_at = std::time::Instant::now() + std::time::Duration::from_millis(30);
                            }
                        }
                    }
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    // Time to launch another parallel hedge (if budget allows) — handled at loop top.
                    if next_launch_at > std::time::Instant::now() {
                        next_launch_at = std::time::Instant::now();
                    }
                }
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                    if launched >= plan.hop_attempts || std::time::Instant::now() >= deadline {
                        break Err(HopFailure::Transport(last_err.unwrap_or(ureq::Error::ConnectionFailed)));
                    }
                    next_launch_at = std::time::Instant::now();
                }
            }
        };

        match step {
            Ok(HopStep::Redirect(next)) => {
                current_url = next;
                // Move to the next hop immediately; `rx` drops here so any leftover
                // hedge workers drop their results as soon as they finish.
                continue 'hops;
            }
            Err(e) => return Err(e),
        }
    }
}

/// Requests `url` (optionally a byte range), following redirects and retrying
/// per hop. The response body is NOT read here and carries no global timeout.
fn open_pass(url: &str, range: Option<(u64, Option<u64>)>) -> Option<ureq::http::Response<ureq::Body>> {
    let rg = range.map(|(a, b)| match b {
        Some(b) => format!("bytes={a}-{b}"),
        None => format!("bytes={a}-"),
    });
    request_hops(url, &OpenPlan::new(rg, open_budget())).ok()
}

fn agent_family(url: &str, settings: &crate::store::Settings) -> ureq::config::IpFamily {
    crate::api::http::family_of_url(url)
        .filter(|_| crate::store::proxy_setting().is_none())
        .unwrap_or_else(|| crate::api::http::family(settings))
}

/// The agent to fetch `url` with: over the address family a googlevideo URL was
/// handed out to (it only plays from that address), else the current one.
pub(crate) fn agent(url: &str) -> ureq::Agent {
    static AGENT: crate::api::http::NetworkAgent = crate::api::http::NetworkAgent::new();
    let settings = crate::store::settings_snapshot();
    let family = agent_family(url, &settings);
    AGENT.get_with(&settings, family, |builder| {
        builder
            .http_status_as_error(false)
            .timeout_connect(Some(std::time::Duration::from_secs(3)))
            .timeout_recv_response(Some(std::time::Duration::from_secs(8)))
            // Idle/read timeout, not a total-body budget: a slow but healthy
            // segment can take minutes as long as bytes keep arriving.
            .timeout_per_read(Some(std::time::Duration::from_secs(10)))
    })
}

/// Agent for manual redirect following: never follows 3xx itself and never
/// turns 3xx/4xx/5xx into errors. Deliberately has NO `timeout_global` or
/// `timeout_per_call`: `timeout_recv_response` ends at the response headers, so
/// a long segment body streams under `timeout_per_read` alone afterwards.
fn open_agent(url: &str) -> ureq::Agent {
    static OPEN_AGENT: crate::api::http::NetworkAgent = crate::api::http::NetworkAgent::new();
    let settings = crate::store::settings_snapshot();
    let family = agent_family(url, &settings);
    OPEN_AGENT.get_with(&settings, family, |builder| {
        builder
            .http_status_as_error(false)
            .max_redirects(0)
            .max_redirects_will_error(false)
            .timeout_connect(Some(open_connect_timeout()))
            .timeout_recv_response(Some(open_recv_timeout()))
            .timeout_per_read(Some(std::time::Duration::from_secs(10)))
    })
}

/// Learns the total size with a 1-byte request when the API didn't provide it.
fn probe_len(url: &str) -> Option<u64> {
    // A 1-byte probe must fail fast when the host is unreachable (e.g. TCP SYN
    // retransmissions on Windows can take >250 ms per attempt instead of an
    // instant RST): the caller falls back to a 502 promptly.
    let plan = OpenPlan::new(Some("bytes=0-0".into()), std::time::Duration::from_secs(3));
    let r = request_hops(url, &plan).ok()?;
    let cr = r.headers().get("content-range")?.to_str().ok()?.to_string();
    cr.rsplit('/').next()?.trim().parse().ok()
}

fn fetch_range(url: &str, start: u64, end: u64) -> Result<ureq::http::Response<ureq::Body>, ureq::Error> {
    let plan = OpenPlan::new(Some(format!("bytes={start}-{end}")), std::time::Duration::from_secs(20));
    match request_hops(url, &plan) {
        Ok(r) => Ok(r),
        // Keep returning the HTTP response on 4xx like the old http_status_as_error(false)
        // call did, so the caller's fresh-URL 403 grace window still sees status 403.
        Err(HopFailure::Http(r)) => Ok(*r),
        Err(HopFailure::Transport(e)) => Err(e),
        Err(HopFailure::Redirect) => Err(ureq::Error::TooManyRedirects),
    }
}

fn serve(mut conn: TcpStream) -> std::io::Result<()> {
    conn.set_nodelay(true).ok();
    let mut reader = BufReader::new(conn.try_clone()?);
    let mut request_line = String::new();
    reader.read_line(&mut request_line)?;
    let mut range: Option<(u64, Option<u64>)> = None;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        let lower = line.to_ascii_lowercase();
        if let Some(v) = lower.strip_prefix("range:") {
            if let Some(spec) = v.trim().strip_prefix("bytes=") {
                let (a, b) = spec.split_once('-').unwrap_or((spec, ""));
                if let Ok(a) = a.trim().parse::<u64>() {
                    range = Some((a, b.trim().parse::<u64>().ok()));
                }
            }
        }
    }
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("");
    let Some(p) = proxy() else { return Ok(()) };
    let Some(path) = strip_token(path, &p.token) else {
        return conn.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    };
    if crate::perf::on() {
        eprintln!("[proxy] {method} {path} range={range:?}");
    }
    let id_of = |rest: &str| -> Option<u64> { rest.split(['?', '.']).next()?.parse().ok() };
    let lookup = |rest: &str| -> Option<String> { p.table.lock().get_url(id_of(rest)?) };
    let query = path.split_once('?').map_or("", |q| q.1);
    let param = |k: &str| query.split('&').find_map(|kv| kv.strip_prefix(k).and_then(|v| v.strip_prefix('=')));
    if let Some(rest) = path.strip_prefix("/h/") {
        let max = param("max").and_then(|m| m.parse().ok()).unwrap_or(0);
        let audio = param("audio").map(crate::api::http::urldecode);
        return match lookup(rest) {
            Some(url) => serve_playlist(&mut conn, p, &url, max, audio.as_deref(), param("avc") == Some("1")),
            None => conn.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"),
        };
    }
    if let Some(rest) = path.strip_prefix("/c/") {
        let caption = id_of(rest).and_then(|id| p.table.lock().get_stream(id));
        // The srv3 version of a styled track, for an mpv that renders it (see local_caption).
        let srv3_url = param("srv3").and_then(lookup);
        return match caption {
            Some((url, _, mime, _)) => match caption_body(rest, &url, mime == CAPTION_ASR, srv3_url.as_deref()) {
                Some((body, mime)) => super::captions::write_http_response(&mut conn, &body, mime, range, method == "HEAD"),
                // A failed normalization fetch should not disable captions.
                None => serve_pass(&mut conn, &url, range, method == "HEAD"),
            },
            _ => conn.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"),
        };
    }
    if let Some(rest) = path.strip_prefix("/p/") {
        return match lookup(rest) {
            Some(url) => serve_pass(&mut conn, &url, range, method == "HEAD"),
            None => conn.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"),
        };
    }
    let id: Option<u64> = path.strip_prefix("/s/").and_then(|s| s.parse().ok());
    let entry = id.and_then(|id| p.table.lock().get_stream(id));
    let Some((url, mut len, mime, added)) = entry else {
        conn.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")?;
        return Ok(());
    };
    let cached = super::shorts_preload::cached(&url);
    if len.is_none() {
        len = cached.as_ref().map(|m| m.total).or_else(|| probe_len(&url));
        if let (Some(id), Some(l)) = (id, len) {
            p.table.lock().set_len(id, l);
        }
    }
    let Some(total) = len else {
        conn.write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")?;
        return Ok(());
    };
    let (start, end) = match range {
        Some((a, b)) => (a.min(total), b.unwrap_or(total.saturating_sub(1)).min(total.saturating_sub(1))),
        None => (0, total.saturating_sub(1)),
    };
    if start >= total || end < start {
        let h = format!("HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{total}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        conn.write_all(h.as_bytes())?;
        return Ok(());
    }
    let body_len = end - start + 1;
    let head = if range.is_some() {
        format!(
            "HTTP/1.1 206 Partial Content\r\nContent-Type: {mime}\r\nAccept-Ranges: bytes\r\nContent-Range: bytes {start}-{end}/{total}\r\nContent-Length: {body_len}\r\nConnection: close\r\n\r\n"
        )
    } else {
        format!("HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nAccept-Ranges: bytes\r\nContent-Length: {body_len}\r\nConnection: close\r\n\r\n")
    };
    conn.write_all(head.as_bytes())?;
    if method == "HEAD" {
        return Ok(());
    }
    let mut pos = start;
    if let Some(media) = cached.filter(|media| media.total == total && start < media.bytes.len() as u64) {
        let stop = (end + 1).min(media.bytes.len() as u64);
        conn.write_all(&media.bytes[start as usize..stop as usize])?;
        media.record_served(stop - start);
        pos = stop;
    }
    // First chunk is requested inline (keeps the first upstream Range strictly
    // ordered), its body is streamed to mpv as it arrives, and while it streams
    // a small window of subsequent chunks downloads in parallel. Subsequent
    // chunks are assembled from verified-length byte buffers so mpv gets an
    // uninterrupted byte stream in exact offset order.
    let mut first = true;
    let mut stalls = 0;
    let mut buf = vec![0u8; 64 * 1024];
    let mut window: HashMap<u64, (u64, Arc<RangeChunkSlot>)> = HashMap::new();

    while pos <= end {
        let size = if first { FIRST_CHUNK } else { CHUNK };
        let was_first = first;
        first = false;
        let chunk_end = pos.saturating_add(size - 1).min(end);

        if was_first {
            // Stream the first chunk from upstream to mpv as bytes arrive, and keep
            // fetching any remaining tail of this chunk on read errors so `pos`
            // always lands on the exact chunk boundary before entering the window.
            let target_end = chunk_end;
            let first_deadline = std::time::Instant::now() + std::time::Duration::from_secs(4);
            let mut started_window = false;
            loop {
                if pos > target_end {
                    break;
                }
                if pos <= target_end && std::time::Instant::now() >= first_deadline {
                    return Ok(());
                }
                let resp = fetch_range(&url, pos, target_end);
                let status = resp.as_ref().ok().map(|r| r.status().as_u16());
                match resp {
                    Ok(r) if r.status().as_u16() == 206 || (r.status().as_u16() == 200 && pos == start) => {
                        if !started_window {
                            ensure_window_tail(&url, target_end, end, &mut window);
                            started_window = true;
                        }
                        let mut body = r.into_body().into_reader();
                        while pos <= target_end {
                            let n = match body.read(&mut buf) {
                                Ok(n) => n,
                                Err(_) => break,
                            };
                            if n == 0 { break; }
                            if let Err(e) = conn.write_all(&buf[..n]) {
                                return Err(e);
                            }
                            pos += n as u64;
                        }
                    }
                    _ if status == Some(403) && added.elapsed() < FRESH_URL_WAIT => {
                        std::thread::sleep(std::time::Duration::from_millis(200));
                    }
                    _ => {
                        std::thread::sleep(std::time::Duration::from_millis(300));
                    }
                }
                // Safety bound against an endlessly failing upstream on this chunk:
                // give up after generous attempts (request_hops itself retries).
                if pos <= target_end && !started_window {
                    // Count retries only before the first successful header open to
                    // keep existing unit tests bounded on dead ports.
                    stalls += 1;
                    if stalls > 12 {
                        return Ok(());
                    }
                }
            }
            stalls = 0;
        } else {
            ensure_window_tail(&url, chunk_end, end, &mut window);
            let mut attempt = 0;
            loop {
                // Ensure current chunk is present in window (e.g. after a retry).
                if !window.contains_key(&pos) {
                    spawn_range_chunk(&url, pos, chunk_end, &mut window);
                }
                let slot = window.get(&pos).map(|(_, s)| s.clone());
                let mut got: Option<Result<Vec<u8>, ureq::Error>> = None;
                if let Some(slot) = slot {
                    let mut res = slot.result.lock();
                    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
                    while res.is_none() {
                        let remain = deadline.saturating_duration_since(std::time::Instant::now());
                        if remain.is_zero() { break; }
                        if slot.cv.wait_for(&mut res, remain).timed_out() { break; }
                    }
                    if let Some(r) = res.take() {
                        got = Some(match r {
                            Ok(bytes) => Ok(bytes),
                            Err(e) => Err(e),
                        });
                    }
                }
                match got {
                    Some(Ok(bytes)) if bytes.len() as u64 == chunk_end - pos + 1 => {
                        if let Err(e) = conn.write_all(&bytes) {
                            return Err(e);
                        }
                        pos += bytes.len() as u64;
                        window.remove(&pos.saturating_sub(bytes.len() as u64));
                        // Advance window behind consumed chunk.
                        ensure_window_tail(&url, chunk_end, end, &mut window);
                        break;
                    }
                    _ => {
                        window.remove(&pos);
                        if attempt < 3 {
                            attempt += 1;
                            std::thread::sleep(std::time::Duration::from_millis(200 * attempt));
                            spawn_range_chunk(&url, pos, chunk_end, &mut window);
                        } else {
                            return Ok(());
                        }
                    }
                }
            }
        }

        if pos <= chunk_end {
            stalls += 1;
            if stalls > 5 {
                return Ok(());
            }
        }
    }
    conn.flush()
}

struct RangeChunkSlot {
    result: Mutex<Option<Result<Vec<u8>, ureq::Error>>>,
    cv: parking_lot::Condvar,
}

/// Fetches a byte range and returns its body only if the exact requested number
/// of bytes arrived with a matching status (206, or 200 for offset 0).
fn fetch_chunk_verified(url: &str, start: u64, end: u64) -> Result<Vec<u8>, ureq::Error> {
    let expected = end.saturating_sub(start) + 1;
    let mut r = fetch_range(url, start, end)?;
    let status = r.status().as_u16();
    if status != 206 && !(status == 200 && start == 0) {
        return Err(ureq::Error::StatusCode(status));
    }
    let mut reader = r.body_mut().as_reader().take(expected.saturating_add(1));
    let mut buf = Vec::with_capacity(expected.min(8 << 20) as usize);
    std::io::Read::read_to_end(&mut reader, &mut buf)
        .map_err(|_| ureq::Error::ConnectionFailed)?;
    if buf.len() as u64 != expected {
        return Err(ureq::Error::ConnectionFailed);
    }
    Ok(buf)
}

fn spawn_range_chunk(url: &str, start: u64, end: u64, window: &mut HashMap<u64, (u64, Arc<RangeChunkSlot>)>) {
    let slot = Arc::new(RangeChunkSlot {
        result: Mutex::new(None),
        cv: parking_lot::Condvar::new(),
    });
    window.insert(start, (end, slot.clone()));
    let u = url.to_owned();
    let _ = std::thread::Builder::new().spawn(move || {
        let res = fetch_chunk_verified(&u, start, end);
        *slot.result.lock() = Some(res);
        slot.cv.notify_all();
    });
}

/// Ensures background downloads are running for up to `AHEAD` chunks following
/// `after_end` (stepping by `CHUNK` from the highest scheduled chunk end).
fn ensure_window_tail(url: &str, after_end: u64, total_end: u64, window: &mut HashMap<u64, (u64, Arc<RangeChunkSlot>)>) {
    const AHEAD: u64 = 4; // 4 parallel chunk downloads ahead (~32 MiB window)
    if after_end >= total_end || window.len() >= AHEAD as usize {
        return;
    }
    let mut highest_end = after_end;
    for (_, (e, _)) in window.iter() {
        if *e > highest_end {
            highest_end = *e;
        }
    }
    let mut next_start = highest_end.saturating_add(1);
    while next_start <= total_end && window.len() < AHEAD as usize {
        let c_end = next_start.saturating_add(CHUNK - 1).min(total_end);
        spawn_range_chunk(url, next_start, c_end, window);
        next_start = c_end.saturating_add(1);
    }
}

// ---- streaming HLS segment cache & lookahead prefetch ----------------------
//
// One shared slot per segment URL. A single background worker downloads the
// segment body from YouTube (using the same `pass_span`/`resume_pass_span`
// validation and resume rules as `relay_pass`) into a growing memory buffer and
// notifies Condvar readers. Readers stream bytes to mpv as soon as they arrive
// (no whole-segment prebuffering delay on start or seek) and finished buffers stay
// cached in RAM. Lookahead keeps the next `SEG_LOOKAHEAD` segments of a playlist
// downloading in parallel, and a seek (`SEG_EPOCH` bump) promptly cancels
// unread background downloads from the previous position.
//
// Lock discipline: holding `SEG_CACHE` we never lock `SegSlot::state` (only atomic
// flags on the slot are read); holding `SegSlot::state` we never lock `SEG_CACHE`.

const SEG_CACHE_LIMIT_BYTES: usize = 192 << 20; // cap on completed cached bytes
const SEG_MAX_BYTES: u64 = 96 << 20; // refuse runaway segment bodies > 96 MiB
const SEG_LOOKAHEAD: usize = 3; // segments to prefetch ahead in each playlist
const MAX_BG_SEG_FETCH: usize = 4; // max concurrent background segment downloads

struct SegSlot {
    state: Mutex<SegSlotState>,
    cv: parking_lot::Condvar,
    complete_flag: std::sync::atomic::AtomicBool,
    failed_flag: std::sync::atomic::AtomicBool,
    readers_count: std::sync::atomic::AtomicUsize,
    ready_len: std::sync::atomic::AtomicUsize,
}

struct SegSlotState {
    headers: Option<(u16, String, Option<u64>)>, // status, mime, content-length
    data: Vec<u8>,
    complete: bool,
    failed: bool,
    bg_only: bool,
    last_used: u64,
}

struct SegCache {
    slots: HashMap<String, Arc<SegSlot>>,
    total_bytes: usize,
    tick: u64,
    bg_active: usize,
    index: HashMap<String, (Arc<Vec<String>>, usize)>,
    recent_idx: HashMap<usize, usize>,
}

static SEG_CACHE: std::sync::LazyLock<parking_lot::Mutex<SegCache>> = std::sync::LazyLock::new(|| {
    parking_lot::Mutex::new(SegCache {
        slots: HashMap::new(),
        total_bytes: 0,
        tick: 0,
        bg_active: 0,
        index: HashMap::new(),
        recent_idx: HashMap::new(),
    })
});
static SEG_EPOCH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

struct BgPermitGuard(bool);
impl Drop for BgPermitGuard {
    fn drop(&mut self) {
        if self.0 {
            let mut cache = SEG_CACHE.lock();
            cache.bg_active = cache.bg_active.saturating_sub(1);
        }
    }
}

struct ReaderGuard(Arc<SegSlot>);
impl ReaderGuard {
    fn attach(slot: &Arc<SegSlot>) -> Self {
        slot.readers_count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Self(slot.clone())
    }
}
impl Drop for ReaderGuard {
    fn drop(&mut self) {
        self.0.readers_count.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
    }
}

/// Records the ordered segment URLs of a media playlist. Master playlists and
/// `#EXT-X-MAP` init sections are intentionally excluded so init requests on
/// seeks never trigger lookahead of segments from the start of the video.
fn register_playlist_order(base_url: &str, text: &str) {
    if text.contains("#EXT-X-STREAM-INF") || !text.contains("#EXTINF") {
        return;
    }
    let mut media: Vec<String> = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(u) = playlist_url(base_url, line) {
            media.push(u);
        }
    }
    if media.is_empty() {
        return;
    }
    let arc_list = Arc::new(media);
    let mut cache = SEG_CACHE.lock();
    if cache.index.len() > 120_000 {
        cache.index.clear();
        cache.recent_idx.clear();
    }
    for (i, u) in arc_list.iter().enumerate() {
        cache.index.insert(u.clone(), (arc_list.clone(), i));
    }
}

fn is_indexed_segment(url: &str) -> bool {
    SEG_CACHE.lock().index.contains_key(url)
}

fn remove_slot_if_same(cache: &mut SegCache, url: &str, slot: &Arc<SegSlot>) {
    if cache.slots.get(url).is_some_and(|cur| Arc::ptr_eq(cur, slot)) {
        cache.slots.remove(url);
    }
}

/// Evicts completed cached buffers (no active readers) by oldest last_used until
/// total completed bytes fit within `SEG_CACHE_LIMIT_BYTES`.
fn evict_segment_cache_locked(cache: &mut SegCache, keep: &Arc<SegSlot>) {
    while cache.total_bytes > SEG_CACHE_LIMIT_BYTES {
        let victim = cache
            .slots
            .iter()
            .filter(|(_, s)| {
                !Arc::ptr_eq(s, keep)
                    && s.complete_flag.load(std::sync::atomic::Ordering::Relaxed)
                    && s.readers_count.load(std::sync::atomic::Ordering::Relaxed) == 0
            })
            .min_by_key(|(_, s)| s.state.lock().last_used)
            .map(|(u, s)| (u.clone(), s.clone()));
        let Some((k, slot)) = victim else { break };
        // Safe: we only lock slot.state when we never hold another slot's lock,
        // and eviction never touches SEG_CACHE from inside slot.state critical sections.
        cache.slots.remove(&k);
        cache.total_bytes = cache.total_bytes.saturating_sub(slot.ready_len.load(std::sync::atomic::Ordering::Relaxed));
        let mut st = slot.state.lock();
        st.data = Vec::new();
        st.data.shrink_to_fit();
        // Keep st.complete false so any future direct slot reference treats it as miss;
        // slot is removed from map so new lookups create a fresh task.
        st.complete = false;
        drop(st);
    }
}

/// Returns an existing live/cached slot or claims a new slot and starts its
/// download worker. Background requests (`bg == true`) are limited by
/// `MAX_BG_SEG_FETCH`; foreground requests always get a worker.
fn get_or_spawn_slot(url: &str, bg: bool) -> Option<Arc<SegSlot>> {
    let (slot, counted_bg, is_new) = {
        let mut cache = SEG_CACHE.lock();
        if let Some(existing) = cache.slots.get(url).cloned() {
            if existing.failed_flag.load(std::sync::atomic::Ordering::Relaxed) {
                remove_slot_if_same(&mut cache, url, &existing);
            } else {
                cache.tick = cache.tick.wrapping_add(1);
                let now_tick = cache.tick;
                if !bg {
                    let mut st = existing.state.lock();
                    st.bg_only = false;
                    st.last_used = now_tick;
                }
                return Some(existing);
            }
        }
        let counted_bg = if bg {
            if cache.bg_active >= MAX_BG_SEG_FETCH {
                return None;
            }
            cache.bg_active += 1;
            true
        } else {
            false
        };
        cache.tick = cache.tick.wrapping_add(1);
        let slot = Arc::new(SegSlot {
            state: Mutex::new(SegSlotState {
                headers: None,
                data: Vec::new(),
                complete: false,
                failed: false,
                bg_only: bg,
                last_used: cache.tick,
            }),
            cv: parking_lot::Condvar::new(),
            complete_flag: std::sync::atomic::AtomicBool::new(false),
            failed_flag: std::sync::atomic::AtomicBool::new(false),
            readers_count: std::sync::atomic::AtomicUsize::new(0),
            ready_len: std::sync::atomic::AtomicUsize::new(0),
        });
        cache.slots.insert(url.to_owned(), slot.clone());
        (slot, counted_bg, true)
    };
    if is_new {
        let u = url.to_owned();
        let s = slot.clone();
        let spawned = std::thread::Builder::new().spawn(move || {
            let _permit = BgPermitGuard(counted_bg);
            run_seg_slot_worker(&u, &s);
        });
        if spawned.is_err() {
            let mut cache = SEG_CACHE.lock();
            remove_slot_if_same(&mut cache, url, &slot);
            if counted_bg {
                cache.bg_active = cache.bg_active.saturating_sub(1);
            }
            slot.failed_flag.store(true, std::sync::atomic::Ordering::Relaxed);
            slot.state.lock().failed = true;
            return None;
        }
    }
    Some(slot)
}

fn bg_task_cancelled(slot: &Arc<SegSlot>, epoch: u64) -> bool {
    if SEG_EPOCH.load(std::sync::atomic::Ordering::Relaxed) == epoch {
        return false;
    }
    // Only cancel if no reader is attached and this slot is still background-only.
    let st = slot.state.lock();
    st.bg_only && slot.readers_count.load(std::sync::atomic::Ordering::Relaxed) == 0
}

fn mark_slot_failed(url: &str, slot: &Arc<SegSlot>) {
    {
        let mut st = slot.state.lock();
        st.failed = true;
        st.complete = false;
    }
    slot.failed_flag.store(true, std::sync::atomic::Ordering::Relaxed);
    slot.cv.notify_all();
    let mut cache = SEG_CACHE.lock();
    remove_slot_if_same(&mut cache, url, slot);
}

/// Downloads segment body into `slot.data` with resume on transport errors,
/// appending chunks and waking Condvar readers as bytes arrive. Uses `pass_span`
/// and `resume_pass_span` exactly like `relay_pass`. Returns final data length on
/// full completion, or None on failure/cancellation.
fn fill_seg_slot(url: &str, slot: &Arc<SegSlot>) -> Option<usize> {
    let fail_reason = |why: &str| {
        if cfg!(test) || std::env::var_os("ST_OPENPASS_DEBUG").is_some() {
            eprintln!("[seg-slot] failed url={} reason={why}", short_url(url));
        }
        None
    };
    let epoch = SEG_EPOCH.load(std::sync::atomic::Ordering::Relaxed);
    let started = std::time::Instant::now();
    let mut sent = 0u64;
    let mut span = PassSpan { start: 0, len: None, total: None };
    let mut expected: Option<u64> = None;
    let mut etag: Option<String> = None;
    let mut no_progress_fails = 0u32;
    let mut buf = [0u8; 32 * 1024];

    loop {
        if expected == Some(sent) {
            return Some(slot.state.lock().data.len());
        }
        if bg_task_cancelled(slot, epoch) {
            return fail_reason("cancelled before/during body stream");
        }
        if started.elapsed() > std::time::Duration::from_secs(45) || no_progress_fails >= 8 {
            return fail_reason(&format!(
                "resume budget exhausted at sent={sent} expected={expected:?} no_progress_fails={no_progress_fails}"
            ));
        }

        let offset = span.start.checked_add(sent)?;
        let end = expected.and_then(|len| span.start.checked_add(len - 1));
        let req_range = if sent == 0 { None } else { Some((offset, end)) };
        let r = match open_pass(url, req_range) {
            Some(r) => r,
            None => {
                no_progress_fails += 1;
                std::thread::sleep(std::time::Duration::from_millis(40 * no_progress_fails.min(5) as u64));
                continue;
            }
        };
        if etag.is_none() {
            etag = r.headers().get("etag").and_then(|v| v.to_str().ok()).map(str::to_owned)
                .filter(|tag| tag.starts_with('"') && tag.ends_with('"'));
        } else if let Some(tag) = etag.as_deref() {
            if etag_mismatch(&r, tag) {
                return fail_reason("ETag changed during resume");
            }
        }

        let mut cand_span = span;
        let mut cand_expected = expected;
        let skip = if sent == 0 {
            match pass_span(&r, None) {
                Ok(sp) => {
                    cand_span = sp;
                    cand_expected = sp.len;
                    0
                }
                Err(e) => {
                    no_progress_fails += 1;
                    if cfg!(test) {
                        eprintln!("[seg-slot] initial pass_span rejected: {e}");
                    }
                    std::thread::sleep(std::time::Duration::from_millis(40));
                    continue;
                }
            }
        } else {
            match resume_pass_span(&r, &mut cand_span, offset, &mut cand_expected) {
                Ok(sk) => sk,
                Err(e) => {
                    no_progress_fails += 1;
                    if cfg!(test) { eprintln!("[seg-slot] resume_pass_span rejected offset={offset}: {e} (retry {no_progress_fails})"); }
                    std::thread::sleep(std::time::Duration::from_millis(40 * no_progress_fails.min(5) as u64));
                    continue;
                }
            }
        };

        if slot.state.lock().headers.is_none() {
            let status = r.status().as_u16();
            let mime = r.headers().get("content-type").and_then(|v| v.to_str().ok())
                .unwrap_or("application/octet-stream").to_string();
            let mut st = slot.state.lock();
            if st.headers.is_none() {
                st.headers = Some((status, mime, cand_expected));
                st.data.reserve(cand_expected.unwrap_or(4 << 20).min(SEG_MAX_BYTES) as usize);
            }
        }
        span = cand_span;
        expected = cand_expected;
        slot.cv.notify_all();

        let mut body = r.into_body().into_reader();
        let mut skipped = 0u64;
        let mut skip_failed = false;
        while skipped < skip {
            let want = (skip - skipped).min(buf.len() as u64) as usize;
            match std::io::Read::read(&mut body, &mut buf[..want]) {
                Ok(0) => { skip_failed = true; break; }
                Ok(n) => skipped += n as u64,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => {
                    if cfg!(test) { eprintln!("[seg-slot] prefix skip read error at offset={offset} skipped={skipped}/{skip}: {e}"); }
                    skip_failed = true;
                    break;
                }
            }
        }
        if skip_failed {
            no_progress_fails += 1;
            continue;
        }

        let before = sent;
        let mut broke_for_reconnect = false;
        loop {
            if expected == Some(sent) {
                break;
            }
            if bg_task_cancelled(slot, epoch) {
                return fail_reason("cancelled during body stream");
            }
            let limit = expected.map_or(buf.len() as u64, |n| (n - sent).min(buf.len() as u64)) as usize;
            match std::io::Read::read(&mut body, &mut buf[..limit]) {
                Ok(0) if expected.is_none() => return Some(slot.state.lock().data.len()),
                Ok(0) => {
                    if cfg!(test) { eprintln!("[seg-slot] incomplete read: got 0 at sent={sent} expected={expected:?}"); }
                    broke_for_reconnect = true;
                    break;
                }
                Ok(n) => {
                    {
                        let mut st = slot.state.lock();
                        if st.data.len() as u64 > SEG_MAX_BYTES {
                            return fail_reason("segment exceeded SEG_MAX_BYTES");
                        }
                        st.data.extend_from_slice(&buf[..n]);
                    }
                    sent += n as u64;
                    slot.cv.notify_all();
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => {
                    if cfg!(test) { eprintln!("[seg-slot] read error at sent={sent} expected={expected:?}: {e} ({:?})", e.kind()); }
                    broke_for_reconnect = true;
                    break;
                }
            }
        }
        if sent > before {
            no_progress_fails = 0;
        } else if broke_for_reconnect {
            no_progress_fails += 1;
        }
    }
}

fn etag_mismatch(r: &ureq::http::Response<ureq::Body>, tag: &str) -> bool {
    r.headers().get("etag").is_some_and(|v| v.to_str().ok() != Some(tag))
}

fn run_seg_slot_worker(url: &str, slot: &Arc<SegSlot>) {
    let len = fill_seg_slot(url, slot);
    match len {
        Some(n) => {
            {
                let mut st = slot.state.lock();
                st.complete = true;
            }
            slot.complete_flag.store(true, std::sync::atomic::Ordering::Relaxed);
            slot.ready_len.store(n, std::sync::atomic::Ordering::Relaxed);
            let mut cache = SEG_CACHE.lock();
            cache.total_bytes += n;
            evict_segment_cache_locked(&mut cache, slot);
            slot.cv.notify_all();
        }
        None => {
            mark_slot_failed(url, slot);
        }
    }
}

/// Schedules background prefetch of the next `SEG_LOOKAHEAD` segments in the same
/// playlist after `url`. No-op for URLs outside a known media playlist.
fn trigger_segment_lookahead(url: &str) {
    if std::env::var_os("ST_DISABLE_HLS_PREFETCH").is_some() {
        return;
    }
    let upcoming: Vec<String> = {
        let cache = SEG_CACHE.lock();
        match cache.index.get(url) {
            Some((list, idx)) if *idx < list.len() => {
                let end = (*idx + SEG_LOOKAHEAD).min(list.len() - 1);
                if *idx >= end { Vec::new() } else { list[(*idx + 1)..=end].to_vec() }
            }
            _ => Vec::new(),
        }
    };
    for next in upcoming {
        let _ = get_or_spawn_slot(&next, true);
    }
}

/// Streams a known full HLS segment to `conn` from its shared slot (starting the
/// slot download if needed). First bytes are forwarded as soon as upstream body
/// data arrives; complete slots are served straight from RAM.
fn serve_streaming_segment(conn: &mut TcpStream, url: &str) -> std::io::Result<()> {
    // Track sequential position and detect seek jumps to cancel old prefetches.
    {
        let mut cache = SEG_CACHE.lock();
        if let Some((list, idx)) = cache.index.get(url) {
            let key = Arc::as_ptr(list) as usize;
            let idx = *idx;
            if let Some(prev) = cache.recent_idx.get(&key) {
                if idx.abs_diff(*prev) > 6 {
                    SEG_EPOCH.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
            }
            cache.recent_idx.insert(key, idx);
        }
    }
    trigger_segment_lookahead(url);

    let Some(slot) = get_or_spawn_slot(url, false) else {
        write!(conn, "HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")?;
        return conn.flush();
    };
    let _reader = ReaderGuard::attach(&slot);
    // Also keep `bg_only` false on slot state.
    slot.state.lock().bg_only = false;

    // Wait until upstream headers arrive (or slot failed).
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
    let headers = {
        let mut st = slot.state.lock();
        while st.headers.is_none() && !st.failed {
            let remain = deadline.saturating_duration_since(std::time::Instant::now());
            if remain.is_zero() { break; }
            if slot.cv.wait_for(&mut st, remain).timed_out() { break; }
        }
        st.headers.clone()
    };
    let Some((status, mime, expected_len)) = headers else {
        write!(conn, "HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")?;
        return conn.flush();
    };

    let mut head = format!(
        "HTTP/1.1 {status} {}\r\nContent-Type: {mime}\r\nConnection: close\r\n",
        if status == 206 { "Partial Content" } else { "OK" }
    );
    let chunked = expected_len.is_none();
    if let Some(l) = expected_len {
        head.push_str(&format!("Content-Length: {l}\r\n"));
    } else {
        head.push_str("Transfer-Encoding: chunked\r\n");
    }
    head.push_str("\r\n");
    conn.write_all(head.as_bytes())?;

    let mut pos = 0usize;
    loop {
        let next_chunk: Option<Vec<u8>> = {
            let st = slot.state.lock();
            if pos < st.data.len() {
                let stop = (pos + 64 * 1024).min(st.data.len());
                Some(st.data[pos..stop].to_vec())
            } else {
                None
            }
        };
        if let Some(bytes) = next_chunk {
            let n = bytes.len();
            if chunked {
                write!(conn, "{n:x}\r\n")?;
            }
            conn.write_all(&bytes)?;
            if chunked {
                write!(conn, "\r\n")?;
            }
            conn.flush()?;
            pos += n;
            continue;
        }
        let (complete, failed) = {
            let st = slot.state.lock();
            (st.complete, st.failed)
        };
        if complete {
            if chunked {
                write!(conn, "0\r\n\r\n")?;
            }
            return conn.flush();
        }
        if failed {
            // Close without completing the advertised length: mpv's libcurl
            // retries the remaining byte offset on a fresh connection.
            return Ok(());
        }
        let mut st = slot.state.lock();
        slot.cv.wait_for(&mut st, std::time::Duration::from_secs(5));
    }
}

// ---- opening prefetch ----------------------------------------------------
// mpv opens an HLS video one request at a time: the rendition playlists, then
// the first segments of each rendition, each a fresh round trip to YouTube.
// For the video being opened, the proxy fetches those in parallel as soon as
// playback starts, and mpv's requests wait for (or take) the copies.

enum Slot {
    Pending,
    Playlist(Arc<str>),
    Segment(Box<ureq::http::Response<ureq::Body>>),
    Failed,
}

#[derive(Default)]
struct Opening {
    /// bumps with every new video so late downloads of the previous one are dropped
    generation: u64,
    slots: HashMap<String, Slot>,
    bytes: usize,
}

static OPENING: Mutex<Option<Opening>> = Mutex::new(None);
static OPENING_READY: parking_lot::Condvar = parking_lot::Condvar::new();
const OPENING_SEGMENTS: usize = 3;
const OPENING_LIMIT: usize = 32 << 20;

impl Opening {
    fn reset(&mut self) -> u64 {
        self.generation += 1;
        self.slots.clear();
        self.bytes = 0;
        self.generation
    }

    fn cancel(&mut self, generation: u64) {
        if self.generation == generation {
            self.reset();
            OPENING_READY.notify_all();
        }
    }
}

pub(super) struct OpeningGuard(u64);

impl Drop for OpeningGuard {
    fn drop(&mut self) {
        if let Some(o) = OPENING.lock().as_mut() {
            o.cancel(self.0);
        }
    }
}

/// Starts fetching what mpv will ask for first when it opens `master_url`.
pub(super) fn prefetch_opening(
    master_url: &str,
    max_height: u32,
    audio: Option<&str>,
    prefer_avc: bool,
    start: f64,
) -> OpeningGuard {
    let generation = OPENING.lock().get_or_insert_with(Opening::default).reset();
    OPENING_READY.notify_all();
    // copies mpv never asked for (it seeked away, or the video was left) don't stay in memory
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(60));
        let mut o = OPENING.lock();
        if let Some(o) = o.as_mut().filter(|o| o.generation == generation) {
            o.slots.retain(|_, slot| matches!(slot, Slot::Pending));
            o.bytes = 0;
        }
    });
    let master_url = master_url.to_owned();
    let audio = audio.map(str::to_owned);
    std::thread::spawn(move || {
        let master = fetch_text(&master_url);
        let Some(master) = master else { return };
        let Some(selected) = select_master(&master, max_height, audio.as_deref(), prefer_avc) else { return };
        for uri in rendition_uris(&selected) {
            let Some(url) = playlist_url(&master_url, &uri) else { continue };
            if !claim(generation, &url) {
                continue;
            }
            std::thread::spawn(move || {
                let text = fetch_text(&url);
                finish(generation, &url, text.clone().map(Slot::Playlist));
                let Some(text) = text else { return };
                // byte-range playlists share one file: leave those to mpv
                if text.contains("#EXT-X-BYTERANGE") || !text.lines().any(|l| l.trim() == "#EXT-X-ENDLIST") {
                    return;
                }
                for media in opening_media(&text, start)
                    .into_iter()
                    .take(OPENING_SEGMENTS + 2)
                    .filter_map(|u| playlist_url(&url, &u))
                {
                    if !claim(generation, &media) {
                        continue;
                    }
                    std::thread::spawn(move || {
                        let body = open_pass(&media, None).map(|r| Slot::Segment(Box::new(r)));
                        finish(generation, &media, body);
                    });
                }
            });
        }
    });
    OpeningGuard(generation)
}

/// The init section and the segments mpv plays first from `start` seconds, in
/// order. Opening a stream reads its first segment to learn the format, also
/// when playback then starts further in, so that one is always included.
fn opening_media(text: &str, start: f64) -> Vec<String> {
    let mut out = Vec::new();
    let mut segments = 0;
    let mut first = true;
    let mut at = 0.0;
    let mut duration = 0.0;
    for line in text.lines().map(str::trim) {
        if line.starts_with("#EXT-X-MAP:") {
            out.extend(hls_attr(line, "URI"));
        } else if let Some(d) = line.strip_prefix("#EXTINF:") {
            duration = d.split(',').next().and_then(|d| d.trim().parse::<f64>().ok()).unwrap_or(0.0);
        } else if !line.is_empty() && !line.starts_with('#') {
            let end = at + duration;
            at = end;
            if end <= start {
                if std::mem::take(&mut first) {
                    out.push(line.to_owned());
                }
                continue;
            }
            first = false;
            out.push(line.to_owned());
            segments += 1;
            if segments == OPENING_SEGMENTS {
                break;
            }
        }
    }
    out
}

fn rendition_uris(selected: &str) -> Vec<String> {
    selected
        .lines()
        .filter_map(|line| {
            if line.starts_with("#EXT-X-MEDIA:") {
                hls_attr(line, "URI")
            } else if !line.is_empty() && !line.starts_with('#') {
                Some(line.trim().to_owned())
            } else {
                None
            }
        })
        .collect()
}

fn claim(generation: u64, url: &str) -> bool {
    let mut o = OPENING.lock();
    let Some(o) = o.as_mut().filter(|o| o.generation == generation && o.bytes < OPENING_LIMIT) else { return false };
    if o.slots.contains_key(url) {
        return false;
    }
    o.slots.insert(url.to_owned(), Slot::Pending);
    true
}

fn finish(generation: u64, url: &str, body: Option<Slot>) {
    let mut o = OPENING.lock();
    if let Some(o) = o.as_mut().filter(|o| o.generation == generation) {
        let slot = match body {
            Some(Slot::Playlist(text)) if o.bytes + text.len() <= OPENING_LIMIT => {
                o.bytes += text.len();
                Slot::Playlist(text)
            }
            Some(segment @ Slot::Segment(_)) => segment,
            _ => Slot::Failed,
        };
        o.slots.insert(url.to_owned(), slot);
    }
    drop(o);
    OPENING_READY.notify_all();
}

fn take_opening(url: &str) -> Option<Slot> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(12);
    let mut o = OPENING.lock();
    loop {
        let state = o.as_mut()?;
        match state.slots.get(url)? {
            Slot::Pending => {}
            Slot::Failed => return None,
            Slot::Playlist(text) => {
                state.bytes -= text.len();
                return state.slots.remove(url);
            }
            Slot::Segment(_) => return state.slots.remove(url),
        }
        if OPENING_READY.wait_until(&mut o, deadline).timed_out() {
            return None;
        }
    }
}

fn fetch_text(url: &str) -> Option<Arc<str>> {
    if let Some(text) = cached_playlist(url) {
        register_playlist_order(url, &text);
        return Some(text);
    }
    let body = fetch_bytes(url)?;
    let text: Arc<str> = std::str::from_utf8(&body).ok()?.into();
    remember_media_playlist(url, text.clone());
    register_playlist_order(url, &text);
    Some(text)
}

fn fetch_bytes(url: &str) -> Option<Vec<u8>> {
    let plan = OpenPlan::new(None, std::time::Duration::from_secs(25));
    let mut r = request_hops(url, &plan).ok()?;
    r.body_mut().with_config().limit(32 << 20).read_to_vec().ok()
}

#[cfg(test)]
mod opening_tests {
    use super::*;

    const PLAYLIST: &str = "#EXTM3U
#EXT-X-MAP:URI=\"init.mp4\"
#EXTINF:5.0,
s0.ts
#EXTINF:5.0,
s1.ts
#EXTINF:5.0,
s2.ts
#EXTINF:5.0,
s3.ts
#EXTINF:5.0,
s4.ts
#EXT-X-ENDLIST
";

    #[test]
    fn opening_reuses_only_complete_audio_playlists() {
        let url = "https://example.invalid/audio.m3u8?track=original";
        remember_media_playlist(url, PLAYLIST.trim_end_matches("#EXT-X-ENDLIST\n").into());
        assert!(cached_playlist(url).is_none());

        remember_media_playlist(url, PLAYLIST.into());
        assert_eq!(fetch_text(url).as_deref(), Some(PLAYLIST));
        assert!(cached_playlist("https://example.invalid/audio.m3u8?track=dub").is_none());
    }

    #[test]
    fn from_the_start_takes_the_init_and_first_segments() {
        assert_eq!(opening_media(PLAYLIST, 0.0), ["init.mp4", "s0.ts", "s1.ts", "s2.ts"]);
    }

    #[test]
    fn cancelling_an_old_opening_leaves_the_new_one_alone() {
        let mut opening = super::Opening::default();
        let old = opening.reset();
        let current = opening.reset();
        opening.slots.insert("audio".into(), super::Slot::Pending);

        opening.cancel(old);
        assert!(opening.slots.contains_key("audio"));
        opening.cancel(current);
        assert!(opening.slots.is_empty());
        assert_ne!(opening.generation, current);
    }

    #[test]
    fn resuming_takes_the_first_segment_and_the_ones_at_the_position() {
        assert_eq!(opening_media(PLAYLIST, 12.0), ["init.mp4", "s0.ts", "s2.ts", "s3.ts", "s4.ts"]);
    }
}

#[cfg(test)]
mod caption_fallback_tests {
    use super::without_translation;

    #[test]
    fn only_translated_captions_have_an_original_to_fall_back_to() {
        assert_eq!(without_translation("https://x/api/timedtext?v=a&fmt=vtt&tlang=de").as_deref(), Some("https://x/api/timedtext?v=a&fmt=vtt"));
        assert_eq!(without_translation("https://x/api/timedtext?v=a&fmt=vtt"), None);
        assert_eq!(without_translation("https://x/api/timedtext"), None);
    }
}

#[cfg(test)]
mod token_tests {
    #[test]
    fn requests_need_the_secret() {
        let t = "0123abcd";
        assert_eq!(super::strip_token("/0123abcd/s/5", t), Some("/s/5"));
        assert_eq!(super::strip_token("/s/5", t), None);
        assert_eq!(super::strip_token("/0123abce/s/5", t), None);
        assert_eq!(super::strip_token("/0123abcds/5", t), None);
        assert_eq!(super::strip_token("/01", t), None);
    }

    #[test]
    fn local_url_proxies_googlevideo_streams() {
        let proxied = super::local_url(
            "https://r1.googlevideo.com/videoplayback?expire=1&id=x",
            Some(1234),
            "video/mp4",
        );
        assert!(proxied.starts_with("http://127.0.0.1:"), "{proxied}");
        assert!(proxied.contains("/s/"), "{proxied}");
        assert_eq!(
            super::local_url("/tmp/video.mp4", None, "video/mp4"),
            "/tmp/video.mp4"
        );
        assert_eq!(
            super::local_url("https://example.com/video.mp4", None, "video/mp4"),
            "https://example.com/video.mp4"
        );
    }

    #[test]
    fn local_pass_proxies_only_http_urls_with_secret() {
        assert_eq!(super::local_pass("/tmp/local.vtt"), "/tmp/local.vtt");
        let proxied = super::local_pass("https://www.youtube.com/api/timedtext?v=abc");
        let rest = proxied.strip_prefix("http://127.0.0.1:").expect("loopback url");
        let path = rest.split_once('/').expect("path").1;
        let (token, tail) = path.split_once('/').expect("token prefix");
        assert_eq!(token.len(), 48, "48-hex-char session secret");
        assert!(tail.starts_with("p/"), "pass route: {tail}");
    }
}

#[cfg(test)]
mod live_hls_table_tests {
    use super::*;

    fn test_proxy() -> Proxy {
        Proxy {
            port: 12345,
            token: "testtoken".into(),
            table: Mutex::new(StreamTable::default()),
        }
    }

    #[test]
    fn live_playlist_reloads_deduplicate_and_never_evict_playlists() {
        let p = test_proxy();
        let master = "https://manifest.googlevideo.com/api/manifest/hls_variant/master.m3u8";
        let media = "https://manifest.googlevideo.com/api/manifest/hls_playlist/live720.m3u8";
        let master_id = register(&p, master, None, HLS);
        let media_id = register(&p, media, None, HLS);

        // Simulate 50 reloads of a 720-segment sliding DVR window (advancing 1 segment per reload).
        let mut reload0_seg0 = None;
        let mut reload0_seg1 = None;
        for reload in 0..50usize {
            // Simulate mpv requesting the media playlist before rewriting it.
            assert_eq!(p.table.lock().get_url(media_id).as_deref(), Some(media));
            let mut playlist = String::from("#EXTM3U\n#EXT-X-TARGETDURATION:5\n");
            for seg in reload..(reload + 720) {
                playlist.push_str("#EXTINF:5.0,\n");
                playlist.push_str(&format!(
                    "https://rr1.googlevideo.com/videoplayback/sq/{seg}/file/seg.ts\n"
                ));
            }
            let rewritten = rewrite_playlist(&p, media, &playlist, 0);
            if reload == 0 {
                let mut lines = rewritten.lines().filter(|l| l.contains("/p/"));
                reload0_seg0 = lines.next().map(str::to_owned);
                reload0_seg1 = lines.next().map(str::to_owned);
            } else if reload == 1 {
                // Segments 1..719 were already registered, so seg 1 reuses its existing proxy URL.
                let lines: Vec<&str> = rewritten.lines().filter(|l| l.contains("/p/")).collect();
                assert_eq!(lines.len(), 720);
                assert_eq!(Some(lines[0].to_string()), reload0_seg1);
                assert_ne!(Some(lines[0].to_string()), reload0_seg0);
            }
        }

        let mut table = p.table.lock();
        // 2 HLS playlists + 720 initial segments + 49 newly arrived segments = 771 entries.
        assert_eq!(table.streams.len(), 771);
        let indexed: usize = table.by_key.values().map(HashMap::len).sum();
        assert_eq!(
            indexed,
            table.streams.len(),
            "dedup index must stay in sync with streams"
        );
        assert_eq!(table.get_url(master_id).as_deref(), Some(master));
        assert_eq!(table.get_url(media_id).as_deref(), Some(media));
    }

    #[test]
    fn long_vod_keeps_every_segment_of_its_video_and_audio_playlists() {
        let p = test_proxy();
        // a 14.5 h video: 11 068 segments of 5.33 s in each rendition
        let playlist = |itag: u32| {
            let mut text = String::from("#EXTM3U\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-TARGETDURATION:7\n");
            for sq in 0..11_068 {
                text.push_str(&format!("#EXTINF:5.333333,\nhttps://rr1.googlevideo.com/videoplayback/itag/{itag}/sq/{sq}/file/seg.ts\n"));
            }
            text.push_str("#EXT-X-ENDLIST\n");
            text
        };
        let base = "https://manifest.googlevideo.com/api/manifest/hls_playlist/";
        let video = rewrite_playlist(&p, base, &playlist(311), 0);
        let audio = rewrite_playlist(&p, base, &playlist(234), 0);
        let mut table = p.table.lock();
        for line in video.lines().chain(audio.lines()).filter(|l| l.contains("/p/")) {
            let id: u64 = line.rsplit('/').next().and_then(|f| f.split('.').next()).and_then(|n| n.parse().ok()).unwrap();
            assert!(table.get_url(id).is_some(), "segment {line} was evicted");
        }
    }

    #[test]
    fn unique_segment_churn_past_eviction_limit_keeps_hls_playlists_and_bounds_table() {
        let p = test_proxy();
        let master = "https://manifest.googlevideo.com/api/manifest/hls_variant/master.m3u8";
        let media = "https://manifest.googlevideo.com/api/manifest/hls_playlist/live1080.m3u8";
        let master_id = register(&p, master, None, HLS);
        let media_id = register(&p, media, None, HLS);

        // Even if every reload produces 720 brand-new unique segment URLs (past MAX_ENTRIES),
        // cleanup must stay bounded and NEVER evict the active HLS playlist entries.
        let mut last_seg_id = 0;
        for reload in 0..(MAX_ENTRIES / 720 + 20) {
            assert_eq!(p.table.lock().get_url(media_id).as_deref(), Some(media));
            for seg in 0..720usize {
                let url =
                    format!("https://rr1.googlevideo.com/videoplayback/r{reload}/sq/{seg}/seg.ts");
                last_seg_id = register(&p, &url, None, PASS);
            }
        }

        let mut table = p.table.lock();
        assert!(
            table.streams.len() <= MAX_ENTRIES,
            "table grew to {}",
            table.streams.len()
        );
        let indexed: usize = table.by_key.values().map(HashMap::len).sum();
        assert_eq!(
            indexed,
            table.streams.len(),
            "dedup index must stay in sync with streams"
        );
        assert_eq!(table.get_url(master_id).as_deref(), Some(master));
        assert_eq!(table.get_url(media_id).as_deref(), Some(media));
        assert!(
            table.get_url(last_seg_id).is_some(),
            "most recent segment must remain resolvable"
        );
    }

    #[test]
    fn hls_cap_evicts_least_recently_used_playlists_and_keeps_index_in_sync() {
        let p = test_proxy();
        let active = "https://manifest.googlevideo.com/api/manifest/hls_playlist/active.m3u8";
        let active_id = register(&p, active, None, HLS);

        let mut stale_ids = Vec::with_capacity(MAX_HLS_ENTRIES + 50);
        for i in 0..(MAX_HLS_ENTRIES + 50) {
            let url =
                format!("https://manifest.googlevideo.com/api/manifest/hls_playlist/old{i}.m3u8");
            stale_ids.push(register(&p, &url, None, HLS));
        }
        // Keep the active playlist fresher than the oldest stale playlists.
        assert_eq!(p.table.lock().get_url(active_id).as_deref(), Some(active));

        // Fill with non-HLS entries until eviction triggers.
        for seg in 0..MAX_ENTRIES {
            let url = format!("https://rr1.googlevideo.com/videoplayback/seg/{seg}.ts");
            register(&p, &url, None, PASS);
        }

        let mut table = p.table.lock();
        let hls_count = table.streams.values().filter(|e| e.mime == HLS).count();
        assert_eq!(hls_count, MAX_HLS_ENTRIES);
        assert!(table.streams.len() <= MAX_ENTRIES);
        let indexed: usize = table.by_key.values().map(HashMap::len).sum();
        assert_eq!(
            indexed,
            table.streams.len(),
            "dedup index must stay in sync with streams"
        );
        assert_eq!(table.get_url(active_id).as_deref(), Some(active));
        assert!(
            table.get_url(stale_ids[0]).is_none(),
            "oldest untouched HLS playlist should be evicted once cap is exceeded"
        );
    }

    #[test]
    fn register_deduplicates_by_url_and_mime_and_fills_missing_length() {
        let p = test_proxy();
        let url = "https://rr1.googlevideo.com/videoplayback?id=1";
        let id_pass = register(&p, url, None, PASS);
        let id_pass_again = register(&p, url, Some(4096), PASS);
        let id_pass_no_len = register(&p, url, None, PASS);
        let id_hls = register(&p, url, None, HLS);
        assert_eq!(id_pass, id_pass_again);
        assert_eq!(id_pass, id_pass_no_len);
        assert_ne!(id_pass, id_hls);
        let mut table = p.table.lock();
        assert_eq!(
            table.get_stream(id_pass).map(|(_, l, _, _)| l),
            Some(Some(4096))
        );
        let indexed: usize = table.by_key.values().map(HashMap::len).sum();
        assert_eq!(indexed, table.streams.len());
    }
}

#[cfg(test)]
mod range_prefetch_tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn request(socket: &TcpStream) -> String {
        socket.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let mut reader = BufReader::new(socket);
        let mut request = String::new();
        while !request.ends_with("\r\n\r\n") {
            assert_ne!(reader.read_line(&mut request).unwrap(), 0);
        }
        request.to_ascii_lowercase()
    }

    // A mock CDN whose first response is interrupted after a known prefix.
    // Keep the read timeout unchanged: the timeout variant leaves the first
    // socket open until the proxy's real per-read timeout causes a second GET.
    fn accept_pass(listener: &TcpListener, wait: Duration) -> TcpStream {
        let deadline = Instant::now() + wait;
        loop {
            match listener.accept() {
                Ok((socket, _)) => {
                    socket.set_nonblocking(false).unwrap();
                    return socket;
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock && Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(e) => panic!("mock CDN did not receive request: {e}"),
            }
        }
    }

    fn interrupted_pass(
        initial_range: &str,
        first: &'static [u8],
        resume_range: &'static str,
        second: &'static [u8],
        timeout: bool,
    ) -> Vec<u8> {
        let upstream = TcpListener::bind("127.0.0.1:0").unwrap();
        upstream.set_nonblocking(true).unwrap();
        let url = format!("http://{}/segment", upstream.local_addr().unwrap());
        let p = proxy().unwrap();
        let id = register(p, &url, None, PASS);
        let expected_initial = initial_range.to_ascii_lowercase();
        let server = std::thread::spawn(move || {
            let mut socket = accept_pass(&upstream, Duration::from_secs(5));
            let first_request = request(&socket);
            assert!(first_request.contains("accept-encoding: identity\r\n"), "{first_request}");
            if expected_initial.is_empty() {
                assert!(!first_request.contains("\r\nrange:"), "{first_request}");
            } else {
                assert!(first_request.contains(&expected_initial), "{first_request}");
            }
            socket.write_all(first).unwrap();
            let held = if timeout {
                Some(socket)
            } else {
                drop(socket);
                None
            };
            let mut resumed = accept_pass(&upstream, Duration::from_secs(if timeout { 20 } else { 5 }));
            let resumed_request = request(&resumed);
            assert!(resumed_request.contains(resume_range), "{resumed_request}");
            assert!(resumed_request.contains("accept-encoding: identity\r\n"), "{resumed_request}");
            resumed.write_all(second).unwrap();
            drop(held);
        });
        let mut client = TcpStream::connect(("127.0.0.1", p.port)).unwrap();
        client.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
        write!(client, "GET /{}/p/{id} HTTP/1.1\r\nHost: localhost\r\n{initial_range}Connection: close\r\n\r\n", p.token).unwrap();
        let mut result = Vec::new();
        let read = client.read_to_end(&mut result);
        server.join().unwrap();
        read.unwrap();
        result
    }

    fn pass_body(response: &[u8]) -> &[u8] {
        let end = response.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        &response[end + 4..]
    }

    #[test]
    fn hls_pass_resumes_after_real_read_timeout() {
        let response = interrupted_pass(
            "",
            b"HTTP/1.1 200 OK\r\nContent-Length: 6\r\nConnection: close\r\n\r\nabc",
            "range: bytes=3-5\r\n",
            b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 3-5/6\r\nContent-Length: 3\r\nConnection: close\r\n\r\ndef",
            true,
        );
        assert!(response.starts_with(b"HTTP/1.1 200 OK\r\n"));
        assert_eq!(pass_body(&response), b"abcdef");
    }

    #[test]
    fn hls_pass_resumes_after_premature_eof() {
        let response = interrupted_pass(
            "",
            b"HTTP/1.1 200 OK\r\nContent-Length: 6\r\nConnection: close\r\n\r\nabc",
            "range: bytes=3-5\r\n",
            b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 3-5/6\r\nContent-Length: 3\r\nConnection: close\r\n\r\ndef",
            false,
        );
        assert_eq!(pass_body(&response), b"abcdef");
    }

    #[test]
    fn hls_pass_ignored_resume_range_does_not_overrun_bounded_span() {
        let response = interrupted_pass(
            "Range: bytes=2-5\r\n",
            b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 2-5/8\r\nContent-Length: 4\r\nConnection: close\r\n\r\ncd",
            "range: bytes=4-5\r\n",
            b"HTTP/1.1 200 OK\r\nContent-Length: 8\r\nConnection: close\r\n\r\nabcdefgh",
            false,
        );
        assert!(response.starts_with(b"HTTP/1.1 206 Partial Content\r\n"));
        assert_eq!(pass_body(&response), b"cdef");
    }

    #[test]
    fn hls_pass_rejects_resume_with_wrong_offset() {
        let response = interrupted_pass(
            "",
            b"HTTP/1.1 200 OK\r\nContent-Length: 6\r\nConnection: close\r\n\r\nabc",
            "range: bytes=3-5\r\n",
            b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 2-5/6\r\nContent-Length: 4\r\nConnection: close\r\n\r\ncdef",
            false,
        );
        // Headers were already sent; failure is represented by a short body,
        // never by appending bytes at the wrong offset or another status line.
        assert_eq!(pass_body(&response), b"abc");
    }

    #[test]
    fn hls_pass_rejects_resume_with_changed_total() {
        let response = interrupted_pass(
            "",
            b"HTTP/1.1 200 OK\r\nContent-Length: 6\r\nConnection: close\r\n\r\nabc",
            "range: bytes=3-5\r\n",
            b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 3-5/7\r\nContent-Length: 3\r\nConnection: close\r\n\r\ndef",
            false,
        );
        assert_eq!(pass_body(&response), b"abc");
    }

    #[test]
    fn hls_pass_rejects_chunked_resume_without_provable_end() {
        let response = interrupted_pass(
            "",
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n3\r\nabc\r\n",
            "range: bytes=3-\r\n",
            b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 3-5/*\r\nContent-Length: 3\r\nConnection: close\r\n\r\ndef",
            false,
        );
        let body = pass_body(&response);
        assert!(body.windows(3).any(|w| w == b"abc"), "{body:?}");
        assert!(!body.ends_with(b"0\r\n\r\n"), "{body:?}");
        assert!(!body.windows(3).any(|w| w == b"def"), "{body:?}");
    }

    #[test]
    fn hls_pass_rejects_invalid_content_range_length() {
        let response = interrupted_pass(
            "",
            b"HTTP/1.1 200 OK\r\nContent-Length: 6\r\nConnection: close\r\n\r\nabc",
            "range: bytes=3-5\r\n",
            b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 3-5/6\r\nContent-Length: 2\r\nConnection: close\r\n\r\nde",
            false,
        );
        assert_eq!(pass_body(&response), b"abc");
    }

    #[test]
    fn opening_forwards_the_first_bytes_before_the_segment_finishes() {
        let upstream = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", upstream.local_addr().unwrap());
        let master = format!("{base}/master.m3u8");
        remember_vod_playlist(
            &master,
            "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1000\nvideo.m3u8\n".into(),
        );
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let (mut playlist, _) = upstream.accept().unwrap();
            assert!(request(&playlist).starts_with("get /video.m3u8 "));
            let body = "#EXTM3U\n#EXTINF:5,\npart.ts\n#EXT-X-ENDLIST\n";
            write!(
                playlist,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
            let (mut socket, _) = upstream.accept().unwrap();
            assert!(request(&socket).starts_with("get /part.ts "));
            socket
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 6\r\nConnection: close\r\n\r\nabc")
                .unwrap();
            tx.send(socket).unwrap();
        });

        let _opening = prefetch_opening(&master, 1080, None, false, 0.0);
        let mut socket = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let proxy = proxy().unwrap();
        let id = register(proxy, &format!("{base}/part.ts"), None, PASS);
        let mut client = TcpStream::connect(("127.0.0.1", proxy.port)).unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        write!(
            client,
            "GET /{}/p/{id} HTTP/1.1\r\nHost: localhost\r\n\r\n",
            proxy.token
        )
        .unwrap();
        let mut reader = BufReader::new(client);
        let mut line = String::new();
        while !line.ends_with("\r\n\r\n") {
            assert_ne!(reader.read_line(&mut line).unwrap(), 0);
        }
        let mut bytes = [0; 6];
        reader.read_exact(&mut bytes[..3]).unwrap();
        socket.write_all(b"def").unwrap();
        reader.read_exact(&mut bytes[3..]).unwrap();
        assert_eq!(&bytes, b"abcdef");
    }

    #[test]
    fn requests_the_next_range_before_the_first_body_finishes() {
        let upstream = TcpListener::bind("127.0.0.1:0").unwrap();
        let total = FIRST_CHUNK + 3;
        let proxy = proxy().unwrap();
        let url = format!("http://{}/data", upstream.local_addr().unwrap());
        let id = register(proxy, &url, Some(total), "application/octet-stream");
        let server = std::thread::spawn(move || {
            let (mut first, _) = upstream.accept().unwrap();
            assert!(request(&first).contains(&format!("range: bytes=0-{}", FIRST_CHUNK - 1)));
            write!(first, "HTTP/1.1 206 Partial Content\r\nContent-Length: {FIRST_CHUNK}\r\nConnection: close\r\n\r\n").unwrap();
            upstream.set_nonblocking(true).unwrap();
            let deadline = Instant::now() + Duration::from_secs(3);
            let second = loop {
                match upstream.accept() {
                    Ok((socket, _)) => break Some(socket),
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock && Instant::now() < deadline => {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    Err(_) => break None,
                }
            };
            let Some(mut second) = second else { return false };
            assert!(request(&second).contains(&format!("range: bytes={FIRST_CHUNK}-{}", total - 1)));
            second.write_all(b"HTTP/1.1 206 Partial Content\r\nContent-Length: 3\r\nConnection: close\r\n\r\nend").unwrap();
            first.write_all(&vec![b'a'; FIRST_CHUNK as usize]).unwrap();
            true
        });
        let mut client = TcpStream::connect(("127.0.0.1", proxy.port)).unwrap();
        client.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        write!(client, "GET /{}/s/{id} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n", proxy.token).unwrap();
        let mut result = Vec::new();
        let bytes = client.read_to_end(&mut result);
        assert!(server.join().unwrap(), "next request started after the first body");
        bytes.unwrap();
        let body = result.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
        assert_eq!(result.len() - body, total as usize);
        assert!(result[body..body + FIRST_CHUNK as usize].iter().all(|&b| b == b'a'));
        assert!(result.ends_with(b"end"));
    }

    #[test]
    fn unknown_length_with_an_unreachable_upstream_is_502() {
        let proxy = proxy().unwrap();
        // Bind and release a port so connections to it are refused.
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let id = register(proxy, &format!("http://127.0.0.1:{port}/gone"), None, "video/mp4");
        let mut client = TcpStream::connect(("127.0.0.1", proxy.port)).unwrap();
        client.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        write!(client, "GET /{}/s/{id} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n", proxy.token).unwrap();
        let mut response = String::new();
        client.read_to_string(&mut response).unwrap();
        assert!(response.starts_with("HTTP/1.1 502"), "{response}");
    }
}

#[cfg(test)]
mod hop_retry_tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    struct Recorded {
        path: String,
        headers: String,
    }

    struct MockServer {
        base: String,
        requests: Arc<Mutex<Vec<Recorded>>>,
        stop: Arc<AtomicBool>,
        handle: Option<std::thread::JoinHandle<()>>,
    }

    impl Drop for MockServer {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
            if let Some(addr) = self.base.strip_prefix("http://") {
                let _ = TcpStream::connect(addr);
            }
            if let Some(h) = self.handle.take() {
                let _ = h.join();
            }
        }
    }

    impl MockServer {
        fn count(&self, path: &str) -> usize {
            self.requests.lock().iter().filter(|r| r.path == path).count()
        }
    }

    /// Local mock CDN. Handler returns raw response bytes, or `None` to close the
    /// TCP connection without sending a reply (simulating a dropped hop).
    fn start_server<F>(mut handler: F) -> MockServer
    where
        F: FnMut(&str, &str, &str) -> Option<Vec<u8>> + Send + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let requests: Arc<Mutex<Vec<Recorded>>> = Arc::new(Mutex::new(Vec::new()));
        let reqs2 = requests.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let stop2 = stop.clone();
        let thread_base = base.clone();
        let handle = std::thread::spawn(move || {
            while !stop2.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((mut socket, _)) => {
                        socket.set_nonblocking(false).unwrap();
                        socket.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
                        socket.set_write_timeout(Some(Duration::from_secs(3))).unwrap();
                        let mut reader = BufReader::new(socket.try_clone().unwrap());
                        let mut head = String::new();
                        loop {
                            let mut line = String::new();
                            match reader.read_line(&mut line) {
                                Ok(0) | Err(_) => break,
                                Ok(_) => {
                                    head.push_str(&line);
                                    if line == "\r\n" || line == "\n" {
                                        break;
                                    }
                                }
                            }
                        }
                        if head.trim().is_empty() {
                            continue;
                        }
                        let path = head.split_whitespace().nth(1).unwrap_or("").to_string();
                        let lower = head.to_ascii_lowercase();
                        let reply = handler(&path, &lower, &thread_base);
                        reqs2.lock().push(Recorded { path, headers: lower });
                        if let Some(bytes) = reply {
                            let _ = socket.write_all(&bytes);
                            let _ = socket.flush();
                        }
                        drop(socket);
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        MockServer { base, requests, stop, handle: Some(handle) }
    }

    fn redirect(location: &str, code: &str) -> Vec<u8> {
        format!("HTTP/1.1 {code}\r\nLocation: {location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").into_bytes()
    }

    #[test]
    fn per_hop_retry_passes_chain_without_repeating_passed_hops() {
        let mut h1_calls = 0;
        let server = start_server(move |path, _, base| match path {
            "/h0" => Some(redirect("/h1", "302 Found")),
            "/h1" => {
                h1_calls += 1;
                if h1_calls <= 3 {
                    None // drop connection before any response bytes
                } else {
                    Some(redirect(&format!("{base}/h2"), "302 Found"))
                }
            }
            "/h2" => Some(b"HTTP/1.1 200 OK\r\nContent-Length: 11\r\nConnection: close\r\n\r\nhello-chain".to_vec()),
            _ => Some(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec()),
        });

        let t0 = Instant::now();
        let mut r = open_pass(&format!("{}/h0", server.base), None).expect("chain must succeed");
        assert_eq!(r.status().as_u16(), 200);
        let body = r.body_mut().with_config().limit(1024).read_to_string().unwrap();
        assert_eq!(body, "hello-chain");
        assert!(t0.elapsed() < Duration::from_secs(10), "took {:?}", t0.elapsed());

        assert_eq!(server.count("/h0"), 1, "successful first hop must not be repeated");
        assert_eq!(server.count("/h1"), 4, "second hop must be retried in place 3 times then succeed");
        assert_eq!(server.count("/h2"), 1);
    }

    #[test]
    fn status_403_is_not_retried() {
        let server = start_server(|_, _, _| {
            Some(b"HTTP/1.1 403 Forbidden\r\nServer: gvs 1.0\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec())
        });
        let t0 = Instant::now();
        assert!(open_pass(&format!("{}/seg", server.base), None).is_none());
        assert!(t0.elapsed() < Duration::from_secs(2), "took {:?}", t0.elapsed());
        assert_eq!(server.requests.lock().len(), 1);
    }

    #[test]
    fn status_400_is_not_retried() {
        let server = start_server(|_, _, _| {
            Some(b"HTTP/1.1 400 Bad Request\r\nServer: gvs 1.0\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec())
        });
        let t0 = Instant::now();
        assert!(open_pass(&format!("{}/seg", server.base), None).is_none());
        assert!(t0.elapsed() < Duration::from_secs(2), "took {:?}", t0.elapsed());
        assert_eq!(server.requests.lock().len(), 1);
    }

    #[test]
    fn range_and_host_are_preserved_across_redirect() {
        let server = start_server(|path, _, base| match path {
            "/r1" => Some(redirect(&format!("{base}/r2"), "307 Temporary Redirect")),
            "/r2" => {
                let body = vec![b'x'; 100];
                let mut head = b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 100-199/500\r\nContent-Length: 100\r\nConnection: close\r\n\r\n".to_vec();
                head.extend_from_slice(&body);
                Some(head)
            }
            _ => None,
        });
        let authority = server.base.strip_prefix("http://").unwrap();
        let r = open_pass(&format!("{}/r1", server.base), Some((100, Some(199)))).expect("206 expected");
        assert_eq!(r.status().as_u16(), 206);

        let reqs = server.requests.lock();
        assert_eq!(reqs.len(), 2);
        for rec in reqs.iter() {
            assert!(rec.headers.contains("range: bytes=100-199\r\n"), "{}", rec.headers);
            assert!(rec.headers.contains(&format!("host: {authority}\r\n")), "{}", rec.headers);
            assert!(!rec.headers.contains("host: localhost"), "{}", rec.headers);
        }
    }

    #[test]
    fn redirect_loop_is_bounded() {
        let server = start_server(|path, _, _| match path {
            "/loop1" => Some(redirect("/loop2", "302 Found")),
            _ => Some(redirect("/loop1", "302 Found")),
        });
        let t0 = Instant::now();
        assert!(open_pass(&format!("{}/loop1", server.base), None).is_none());
        assert!(t0.elapsed() < Duration::from_secs(10), "took {:?}", t0.elapsed());
        assert_eq!(server.requests.lock().len(), 9, "initial request + max_redirects (8)");
    }

    #[test]
    fn fetch_bytes_loads_playlist_with_redirect_and_hop_retries() {
        let playlist = "#EXTM3U\n#EXT-X-TARGETDURATION:5\n#EXTINF:5.0,\nseg0.ts\n#EXT-X-ENDLIST\n";
        let expected = playlist.to_string();
        let mut pl_calls = 0;
        let server = start_server(move |path, _, base| match path {
            "/start.m3u8" => Some(redirect(&format!("{base}/media.m3u8"), "302 Found")),
            "/media.m3u8" => {
                pl_calls += 1;
                if pl_calls <= 2 {
                    None
                } else {
                    Some(format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{expected}", expected.len()).into_bytes())
                }
            }
            _ => None,
        });
        let bytes = fetch_bytes(&format!("{}/start.m3u8", server.base)).expect("playlist fetched");
        assert_eq!(String::from_utf8(bytes).unwrap(), playlist);
        assert_eq!(server.count("/start.m3u8"), 1);
        assert_eq!(server.count("/media.m3u8"), 3);
    }
}

#[cfg(test)]
mod live_proxy_tests {
    use super::*;
    use std::io::Read;
    use std::time::{Duration, Instant};

    fn get(url: &str) -> (u16, usize) {
        let agent: ureq::Agent = ureq::Agent::config_builder().http_status_as_error(false).build().into();
        let mut r = agent.get(url).header("Range", "bytes=0-65535").call().unwrap();
        let status = r.status().as_u16();
        let mut buf = Vec::new();
        let _ = r.body_mut().as_reader().take(65536).read_to_end(&mut buf);
        (status, buf.len())
    }

    /// A real video through the proxy: served with the secret, refused without it.
    #[test]
    #[ignore = "network"]
    fn serves_real_streams_only_with_the_secret() {
        for id in ["dQw4w9WgXcQ", "bvMPTXaLq5k"] {
            let info = crate::api::streams::get_streams(id).unwrap();
            let url = if let Some(hls) = &info.hls_url {
                super::local_hls(hls, 720, None)
            } else {
                let f = info.video.first().unwrap();
                super::local_url(&f.url, f.content_length, &f.mime)
            };
            assert!(url.starts_with("http://127.0.0.1:"), "{url}");
            let (status, n) = get(&url);
            eprintln!("{id}: {} via {} -> {status}, {n} bytes", info.source, &url[..url.len().min(90)]);
            assert!((200..300).contains(&status) && n > 0, "{id}: {status}");
            // the same path without the secret
            let p = super::proxy().unwrap();
            let bare = url.replacen(&format!("/{}", p.token), "", 1);
            assert_eq!(get(&bare).0, 403);
        }
    }

    fn text(url: &str) -> String {
        let agent: ureq::Agent = ureq::Agent::config_builder().http_status_as_error(false).build().into();
        agent.get(url).call().unwrap().body_mut().read_to_string().unwrap()
    }

    /// A 4K video (VID overrides it): its segments are bigger than the socket
    /// buffers, so a reader that stops part-way also stops the upstream read.
    fn hls_4k_master() -> (String, String) {
        let id = std::env::var("VID").unwrap_or_else(|_| "LXb3EKWsInQ".into());
        let info = crate::api::streams::get_streams(&id).unwrap();
        (id, super::local_hls(info.hls_url.as_deref().expect("an HLS stream"), 2160, None))
    }

    /// A reader that pauses part-way through a segment for longer than the
    /// upstream body timeout still gets the whole segment.
    #[test]
    #[ignore = "network, ~45 s"]
    fn hls_segment_survives_a_paused_reader() {
        let (id, master) = hls_4k_master();
        let variant = text(&master).lines().filter(|l| l.contains("/h/")).last().expect("variant").to_string();
        let seg = text(&variant).lines().filter(|l| l.contains("/p/")).nth(3).expect("segment").to_string();
        let agent: ureq::Agent = ureq::Agent::config_builder().http_status_as_error(false).build().into();
        let full = agent.get(&seg).call().unwrap().body_mut().with_config().limit(256 << 20).read_to_vec().unwrap();
        assert!(full.len() > 8 << 20, "segment too small to block the proxy: {}", full.len());
        let mut r = agent.get(&seg).call().unwrap().into_body().into_reader();
        let mut slow = vec![0u8; 64 * 1024];
        r.read_exact(&mut slow).unwrap();
        std::thread::sleep(std::time::Duration::from_secs(40));
        let rest = r.read_to_end(&mut slow);
        eprintln!("{id}: segment {} bytes, paused read got {} ({rest:?})", full.len(), slow.len());
        assert!(slow == full, "the paused read lost part of the segment");
    }

    /// End to end: mpv pauses for longer than the upstream body timeout while its
    /// cache is full (so mid-segment), then plays on. The picture must keep going.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "network, macOS libmpv, ~90 s"]
    fn mpv_plays_on_after_a_long_pause() {
        use std::time::{Duration, Instant};
        let (id, master) = hls_4k_master();
        let log = std::env::temp_dir().join(format!("streamtube-pause-test-{}.log", std::process::id()));
        let frames = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
        let counter = frames.clone();
        let mpv = crate::player::mpv::Mpv::new(
            &[
                ("vo", "libmpv"),
                ("ao", "null"),
                ("hwdec", "auto-copy"),
                ("config", "no"),
                ("keep-open", "yes"),
                ("cache", "yes"),
                ("demuxer-max-bytes", "48MiB"),
                ("demuxer-readahead-secs", "40"),
                ("network-timeout", "20"),
                ("log-file", log.to_str().unwrap()),
            ],
            move |ev| {
                if matches!(ev, crate::player::mpv::MpvEvent::Frame) {
                    counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
            },
        )
        .expect("libmpv");
        mpv.set_render_size(64, 36);
        mpv.command_sync(&["loadfile", &master]).unwrap();
        let time = || mpv.get_string("time-pos").and_then(|t| t.parse::<f64>().ok()).unwrap_or(0.0);
        let until = |secs: f64, limit: u64| {
            let end = Instant::now() + Duration::from_secs(limit);
            while time() < secs && Instant::now() < end {
                std::thread::sleep(Duration::from_millis(200));
            }
            time()
        };
        assert!(until(3.0, 60) >= 3.0, "playback did not start");
        mpv.set("pause", "yes");
        std::thread::sleep(Duration::from_secs(45));
        let paused_at = time();
        let before = frames.load(std::sync::atomic::Ordering::Relaxed);
        mpv.set("pause", "no");
        // play well past what the cache held when the pause began
        let reached = until(paused_at + 45.0, 120);
        let after = frames.load(std::sync::atomic::Ordering::Relaxed) - before;
        drop(mpv);
        let log_text = std::fs::read_to_string(&log).unwrap_or_default();
        let broken = log_text
            .lines()
            .filter(|l| l.contains("Error while decoding") || l.contains("Invalid frame marker") || l.contains("video EOF"))
            .count();
        eprintln!("{id}: paused at {paused_at:.1}s, reached {reached:.1}s, {after} frames after resuming, {broken} decode-error/EOF lines, log {}", log.display());
        assert!(reached >= paused_at + 45.0, "playback stopped at {reached:.1}s");
        assert_eq!(broken, 0, "the video broke after the pause, see {}", log.display());
        assert!(after > 45 * 20, "only {after} video frames in 45 s after resuming");
    }

    struct DpiTestSettings(Option<crate::store::Settings>);
    impl DpiTestSettings {
        fn enable_case() -> Self {
            let prev = (*crate::store::settings_snapshot()).clone();
            crate::store::update_settings(|s| {
                s.dpi_bypass = true;
                s.dpi_strategy = "case".into();
                s.ipv4_only = true;
                s.proxy.clear();
            });
            Self(Some(prev))
        }
    }
    impl Drop for DpiTestSettings {
        fn drop(&mut self) {
            if let Some(prev) = self.0.take() {
                crate::store::update_settings(|s| *s = prev.clone());
            }
        }
    }

    #[test]
    #[ignore = "live: DPI network, set ST_HLS_MASTER"]
    fn live_local_proxy_serves_hls_segments() {
        use std::io::Read as _;
        let _settings = DpiTestSettings::enable_case();
        let master = std::env::var("ST_HLS_MASTER").expect("ST_HLS_MASTER env");
        let client = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .max_redirects(0)
            .timeout_global(Some(Duration::from_secs(60)))
            .build()
            .new_agent();

        let get_text = |url: &str, label: &str| -> (String, Duration) {
            let t0 = Instant::now();
            let mut r = client.get(url).call().unwrap_or_else(|e| panic!("{label} local fetch failed: {e:?} after {:?}", t0.elapsed()));
            let status = r.status().as_u16();
            let text = r.body_mut().with_config().limit(32 << 20).read_to_string().unwrap();
            assert!(status < 400, "{label} status {status}");
            (text, t0.elapsed())
        };

        let local_master = local_hls(&master, 1080, None);
        let (master_text, master_dt) = get_text(&local_master, "master");
        println!("[e2e-hls] local master fetched in {master_dt:?}: {} bytes", master_text.len());
        let variant_local = master_text
            .lines()
            .map(str::trim)
            .find(|l| l.starts_with("http://127.0.0.1") && !l.is_empty())
            .expect("master has a rewritten variant URL")
            .to_string();
        let (variant_text, variant_dt) = get_text(&variant_local, "variant");
        println!("[e2e-hls] local variant fetched in {variant_dt:?}: {} bytes", variant_text.len());

        let init_url = variant_text.lines().find_map(|l| {
            let t = l.trim();
            if t.starts_with("#EXT-X-MAP:") {
                let s = t.find("URI=\"")? + 5;
                let e = t[s..].find('"')? + s;
                Some(t[s..e].to_string())
            } else {
                None
            }
        });
        if let Some(u) = init_url {
            let t0 = Instant::now();
            let r = client.get(&u).call().expect("init segment fetch");
            assert!(r.status().as_u16() < 400, "init status {}", r.status());
            let mut buf = Vec::new();
            let mut rd = r.into_body().into_reader();
            rd.read_to_end(&mut buf).unwrap();
            println!("[e2e-hls] init segment: {} bytes in {:?}", buf.len(), t0.elapsed());
            assert!(!buf.is_empty());
        }

        let seg_urls: Vec<String> = variant_text
            .lines()
            .map(str::trim)
            .filter(|l| l.starts_with("http://127.0.0.1"))
            .take(12)
            .map(str::to_string)
            .collect();
        assert!(seg_urls.len() >= 2, "expected at least two segments, got {}", seg_urls.len());
        let total_start = Instant::now();
        let mut first_seg_dt = None;
        let mut total_bytes = 0usize;
        for (i, u) in seg_urls.iter().enumerate() {
            let t0 = Instant::now();
            let r = client.get(u).call().unwrap_or_else(|e| panic!("seg {i} local fetch failed: {e:?} after {:?}", t0.elapsed()));
            let status = r.status().as_u16();
            let mut buf = Vec::new();
            let mut rd = r.into_body().into_reader();
            rd.read_to_end(&mut buf).unwrap();
            let dt = t0.elapsed();
            total_bytes += buf.len();
            first_seg_dt.get_or_insert(dt);
            println!("[e2e-hls] seg {i}: status={status} bytes={} in {dt:?}", buf.len());
            assert_eq!(status, 200, "seg {i} status");
            assert!(buf.len() > 1000, "seg {i} too small: {}", buf.len());
        }
        println!(
            "[e2e-hls] OK: {} segments, total {} bytes, total elapsed {:?}, first seg {:?}, first seg wall from start {:?}",
            seg_urls.len(),
            total_bytes,
            total_start.elapsed(),
            first_seg_dt.unwrap(),
            master_dt + variant_dt + first_seg_dt.unwrap()
        );
    }

    }

#[cfg(test)]
mod stream_and_hedge_tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    fn http200(body: &[u8], mime: &str) -> Vec<u8> {
        let mut v = format!("HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).into_bytes();
        v.extend_from_slice(body);
        v
    }

    struct ConcurrentServer {
        base: String,
        stop: Arc<AtomicBool>,
        handle: Option<std::thread::JoinHandle<()>>,
    }

    impl Drop for ConcurrentServer {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
            if let Some(a) = self.base.strip_prefix("http://") {
                let _ = TcpStream::connect(a);
            }
            if let Some(h) = self.handle.take() {
                let _ = h.join();
            }
        }
    }

    /// Concurrent local mock: every accepted connection is served on its own
    /// thread so a hanging/slow request never blocks parallel hedge or cache tests.
    fn start_concurrent_server<F>(handler: F) -> ConcurrentServer
    where
        F: Fn(&str, &str) -> Option<Vec<u8>> + Send + Sync + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let stop = Arc::new(AtomicBool::new(false));
        let stop2 = stop.clone();
        let h = Arc::new(handler);
        let handle = std::thread::spawn(move || {
            while !stop2.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((mut sock, _)) => {
                        let h = h.clone();
                        let stop_conn = stop2.clone();
                        std::thread::spawn(move || {
                            sock.set_nonblocking(false).unwrap();
                            sock.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
                            sock.set_write_timeout(Some(Duration::from_secs(5))).unwrap();
                            let mut reader = BufReader::new(sock.try_clone().unwrap());
                            let mut head = String::new();
                            loop {
                                let mut line = String::new();
                                match reader.read_line(&mut line) {
                                    Ok(0) | Err(_) => return,
                                    Ok(_) => {
                                        head.push_str(&line);
                                        if line == "\r\n" || line == "\n" { break; }
                                    }
                                }
                            }
                            if head.trim().is_empty() || stop_conn.load(Ordering::SeqCst) { return; }
                            let path = head.split_whitespace().nth(1).unwrap_or("").to_string();
                            let lower = head.to_ascii_lowercase();
                            if let Some(bytes) = h(&path, &lower) {
                                let _ = sock.write_all(&bytes);
                                let _ = sock.flush();
                            }
                        });
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(5)),
                    Err(_) => break,
                }
            }
        });
        ConcurrentServer { base, stop, handle: Some(handle) }
    }

    fn hedge_plan(hedge_ms: u64, budget_ms: u64, max_attempts: u32) -> OpenPlan {
        OpenPlan {
            range: None,
            max_redirects: 2,
            hop_attempts: max_attempts,
            budget: Duration::from_millis(budget_ms),
            hedge_delay: Duration::from_millis(hedge_ms),
        }
    }

    #[test]
    fn hedging_faster_second_attempt_wins_over_slow_first() {
        let calls = Arc::new(AtomicUsize::new(0));
        let c2 = calls.clone();
        let server = start_concurrent_server(move |_, _| {
            let n = c2.fetch_add(1, Ordering::SeqCst);
            if n == 0 {
                std::thread::sleep(Duration::from_millis(900));
                Some(http200(b"slow-first", "text/plain"))
            } else {
                Some(http200(b"fast-second", "text/plain"))
            }
        });
        let url = format!("{}/h", server.base);
        let t0 = Instant::now();
        let mut r = request_hops(&url, &hedge_plan(50, 4000, 20)).unwrap_or_else(|_| panic!("hedged request should succeed"));
        let elapsed = t0.elapsed();
        let body = r.body_mut().with_config().limit(1024).read_to_string().unwrap();
        assert_eq!(body, "fast-second");
        assert!(elapsed < Duration::from_millis(700), "hedge took too long: {elapsed:?}");
        assert!(calls.load(Ordering::SeqCst) >= 2, "second attempt was not launched");
    }

    #[test]
    fn hedging_does_not_duplicate_fast_responses() {
        let calls = Arc::new(AtomicUsize::new(0));
        let c2 = calls.clone();
        let server = start_concurrent_server(move |_, _| {
            c2.fetch_add(1, Ordering::SeqCst);
            Some(http200(b"fast", "text/plain"))
        });
        let url = format!("{}/fast", server.base);
        let r = request_hops(&url, &hedge_plan(150, 2000, 10)).unwrap_or_else(|_| panic!("fast request failed"));
        assert_eq!(r.status().as_u16(), 200);
        std::thread::sleep(Duration::from_millis(350));
        assert_eq!(calls.load(Ordering::SeqCst), 1, "fast answer must not spawn duplicate requests");
    }

    #[test]
    fn hedging_stops_launching_at_budget_when_all_stall() {
        let server = start_concurrent_server(|_, _| {
            std::thread::sleep(Duration::from_millis(3000));
            Some(http200(b"late", "text/plain"))
        });
        let url = format!("{}/stall", server.base);
        let t0 = Instant::now();
        let res = request_hops(&url, &hedge_plan(40, 500, 50));
        let elapsed = t0.elapsed();
        assert!(matches!(res, Err(HopFailure::Transport(_))), "expected transport failure on budget");
        assert!(elapsed < Duration::from_millis(1200), "budget was not respected: {elapsed:?}");
    }

    fn call_stream(url: &str) -> (u16, Vec<u8>, String) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let u = url.to_owned();
        let h = std::thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            sock.set_write_timeout(Some(Duration::from_secs(15))).unwrap();
            serve_streaming_segment(&mut sock, &u)
        });
        let mut client = TcpStream::connect(addr).unwrap();
        client.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        let mut raw = Vec::new();
        client.read_to_end(&mut raw).unwrap();
        let _ = h.join();
        let sep = raw.windows(4).position(|w| w == b"\r\n\r\n").expect("HTTP headers") + 4;
        let head = String::from_utf8_lossy(&raw[..sep]).into_owned();
        let status = head.split_whitespace().nth(1).and_then(|s| s.parse().ok()).unwrap_or(0);
        (status, raw[sep..].to_vec(), head)
    }

    fn remove_test_slot(url: &str) {
        let mut cache = SEG_CACHE.lock();
        if let Some(s) = cache.slots.remove(url) {
            let n = s.ready_len.load(Ordering::Relaxed);
            cache.total_bytes = cache.total_bytes.saturating_sub(n);
        }
    }

    static CACHE_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn stream_slot_serves_complete_bytes_and_second_hit_skips_network() {
        let _g = CACHE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let body: Vec<u8> = (0..180_000).map(|i| ((i * 31) % 251) as u8).collect();
        let expected = body.clone();
        let calls = Arc::new(AtomicUsize::new(0));
        let c2 = calls.clone();
        let server = start_concurrent_server(move |_, _| {
            c2.fetch_add(1, Ordering::SeqCst);
            Some(http200(&body, "video/mp2t"))
        });
        let url = format!("{}/seg-one.ts", server.base);
        remove_test_slot(&url);

        let (st1, got1, head1) = call_stream(&url);
        assert_eq!(st1, 200);
        assert_eq!(got1, expected);
        assert!(head1.to_ascii_lowercase().contains("content-length: 180000"), "{head1}");

        let (st2, got2, _) = call_stream(&url);
        assert_eq!(st2, 200);
        assert_eq!(got2, expected);
        assert_eq!(calls.load(Ordering::SeqCst), 1, "cached segment must not hit upstream again");
        remove_test_slot(&url);
    }

    #[test]
    fn concurrent_readers_share_one_upstream_download() {
        let _g = CACHE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let body: Vec<u8> = (0..120_000).map(|i| ((i * 17) % 253) as u8).collect();
        let expected = body.clone();
        let calls = Arc::new(AtomicUsize::new(0));
        let c2 = calls.clone();
        let server = start_concurrent_server(move |_, _| {
            c2.fetch_add(1, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(120));
            Some(http200(&body, "video/mp2t"))
        });
        let url = format!("{}/shared.ts", server.base);
        remove_test_slot(&url);

        let results = std::thread::scope(|sc| {
            let handles: Vec<_> = (0..4).map(|_| sc.spawn(|| call_stream(&url))).collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect::<Vec<_>>()
        });
        for (st, got, _) in results {
            assert_eq!(st, 200);
            assert_eq!(got, expected);
        }
        assert_eq!(calls.load(Ordering::SeqCst), 1, "concurrent readers must share a single slot download");
        remove_test_slot(&url);
    }

    #[test]
    fn slot_resumes_across_ignored_range_and_truncated_prefixes() {
        let _g = CACHE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let full: Vec<u8> = (0..120_000).map(|i| ((i * 13) % 249) as u8).collect();
        let expected = full.clone();
        let calls = Arc::new(AtomicUsize::new(0));
        let c2 = calls.clone();
        let server = start_concurrent_server(move |_, headers| {
            let n = c2.fetch_add(1, Ordering::SeqCst);
            match n {
                0 => {
                    // Initial response truncates at 40 KiB.
                    let mut v = b"HTTP/1.1 200 OK\r\nContent-Type: video/mp2t\r\nContent-Length: 120000\r\nConnection: close\r\n\r\n".to_vec();
                    v.extend_from_slice(&full[..40_960]);
                    Some(v)
                }
                1 => {
                    // Server ignores Range (sends 200 full) and cuts mid-prefix skip.
                    let mut v = b"HTTP/1.1 200 OK\r\nContent-Type: video/mp2t\r\nContent-Length: 120000\r\nConnection: close\r\n\r\n".to_vec();
                    v.extend_from_slice(&full[..20_000]);
                    Some(v)
                }
                2 => {
                    // Range resume honored partially, then cuts mid-body again.
                    assert!(headers.contains("range: bytes="), "expected Range header, got {headers}");
                    let start = headers.split("range: bytes=").nth(1).and_then(|r| r.split('-').next())
                        .and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
                    let tail = &full[start..];
                    let mut v = format!("HTTP/1.1 206 Partial Content\r\nContent-Type: video/mp2t\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/120000\r\nConnection: close\r\n\r\n",
                        tail.len(), start, full.len() - 1).into_bytes();
                    let cut = (tail.len() / 2).max(1024);
                    v.extend_from_slice(&tail[..cut]);
                    Some(v)
                }
                _ => {
                    let start = headers.split("range: bytes=").nth(1).and_then(|r| r.split('-').next())
                        .and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
                    let tail = &full[start..];
                    let mut v = format!("HTTP/1.1 206 Partial Content\r\nContent-Type: video/mp2t\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/120000\r\nConnection: close\r\n\r\n",
                        tail.len(), start, full.len() - 1).into_bytes();
                    v.extend_from_slice(tail);
                    Some(v)
                }
            }
        });
        let url = format!("{}/resilient.ts", server.base);
        remove_test_slot(&url);
        let (st, got, _) = call_stream(&url);
        assert_eq!(st, 200);
        assert_eq!(got, expected, "slot must recover full body across repeated mid-body/prefix failures");
        assert!(calls.load(Ordering::SeqCst) >= 4);
        remove_test_slot(&url);
    }

    #[test]
    fn truncated_body_is_not_cached_as_complete_and_recovers() {
        let _g = CACHE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let full: Vec<u8> = (0..20_000).map(|i| (i % 251) as u8).collect();
        let expected = full.clone();
        let body_for_server = full.clone();
        let good = Arc::new(AtomicBool::new(false));
        let g2 = good.clone();
        let calls = Arc::new(AtomicUsize::new(0));
        let c2 = calls.clone();
        let server = start_concurrent_server(move |_, _| {
            c2.fetch_add(1, Ordering::SeqCst);
            if g2.load(Ordering::SeqCst) {
                Some(http200(&body_for_server, "video/mp2t"))
            } else {
                let mut v = b"HTTP/1.1 200 OK\r\nContent-Type: video/mp2t\r\nContent-Length: 20000\r\nConnection: close\r\n\r\n".to_vec();
                v.extend_from_slice(&body_for_server[..300]);
                Some(v)
            }
        });
        let url = format!("{}/flaky.ts", server.base);
        remove_test_slot(&url);

        let (_, got_bad, _) = call_stream(&url);
        assert!(got_bad.len() < 20_000, "truncated body must not be padded/faked");
        {
            let cache = SEG_CACHE.lock();
            assert!(cache.slots.get(&url).map(|s| !s.complete_flag.load(Ordering::Relaxed)).unwrap_or(true),
                "incomplete slot must not remain cached as complete");
        }

        good.store(true, Ordering::SeqCst);
        let (st_ok, got_ok, _) = call_stream(&url);
        assert_eq!(st_ok, 200);
        assert_eq!(got_ok, expected);
        let after_good = calls.load(Ordering::SeqCst);
        let (_, got_cached, _) = call_stream(&url);
        assert_eq!(got_cached, expected);
        assert_eq!(calls.load(Ordering::SeqCst), after_good, "recovered complete segment should be cached");
        remove_test_slot(&url);
    }

    #[test]
    fn epoch_bump_cancels_unread_background_download_and_frees_permit() {
        let _g = CACHE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let addr = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop2 = stop.clone();
        let srv = std::thread::spawn(move || {
            while !stop2.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((mut sock, _)) => {
                        std::thread::spawn(move || {
                            let mut buf = [0u8; 4096];
                            let _ = std::io::Read::read(&mut sock, &mut buf);
                            let head = b"HTTP/1.1 200 OK\r\nContent-Type: video/mp2t\r\nContent-Length: 4000000\r\nConnection: close\r\n\r\n";
                            if sock.write_all(head).is_err() { return; }
                            let chunk = [7u8; 16 * 1024];
                            for _ in 0..120 {
                                if sock.write_all(&chunk).is_err() { return; }
                                std::thread::sleep(Duration::from_millis(10));
                            }
                        });
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(5)),
                    Err(_) => break,
                }
            }
        });

        let baseline_bg = SEG_CACHE.lock().bg_active;
        let url = format!("http://{addr}/old-pos.ts");
        remove_test_slot(&url);
        let slot = get_or_spawn_slot(&url, true).expect("background slot spawned");
        let mut saw_body = false;
        for _ in 0..300 {
            if slot.state.lock().data.len() > 0 { saw_body = true; break; }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(saw_body, "background download did not start streaming body");
        assert!(slot.state.lock().bg_only, "slot should still be background-only with no readers");

        SEG_EPOCH.fetch_add(1, Ordering::SeqCst);
        let mut cancelled = false;
        for _ in 0..300 {
            let gone_from_map = SEG_CACHE.lock().slots.get(&url).is_none();
            if slot.failed_flag.load(Ordering::Relaxed) && gone_from_map {
                cancelled = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(cancelled, "stale background task was not aborted and removed");

        let mut permit_released = false;
        for _ in 0..200 {
            if SEG_CACHE.lock().bg_active <= baseline_bg { permit_released = true; break; }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(permit_released, "background permit was leaked");

        stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(addr);
        let _ = srv.join();
    }

    #[test]
    fn progressive_window_delivers_exact_bytes_when_chunks_finish_out_of_order() {
        let total = FIRST_CHUNK + 2 * CHUNK;
        let server = start_concurrent_server(move |path, lower| {
            if path != "/data" { return None; }
            let spec = lower.split("bytes=").nth(1).and_then(|r| r.split_whitespace().next()).unwrap_or("0-");
            let (a, b) = spec.split_once('-').unwrap_or(("0", ""));
            let start: u64 = a.parse().unwrap_or(0);
            let end: u64 = b.parse().ok().map(|v: u64| v.min(total - 1)).unwrap_or(total - 1);
            if start == FIRST_CHUNK {
                std::thread::sleep(Duration::from_millis(400));
            }
            let len = end - start + 1;
            let body: Vec<u8> = (start..=end).map(|p| (p.wrapping_mul(31) % 251) as u8).collect();
            let mut head = format!("HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {start}-{end}/{total}\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n").into_bytes();
            head.extend_from_slice(&body);
            Some(head)
        });
        let proxy = proxy().unwrap();
        let url = format!("{}/data", server.base);
        let id = register(proxy, &url, Some(total), "application/octet-stream");
        let mut client = TcpStream::connect(("127.0.0.1", proxy.port)).unwrap();
        client.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        write!(client, "GET /{}/s/{id} HTTP/1.1\r\nHost: localhost\r\n\r\n", proxy.token).unwrap();
        let mut raw = Vec::new();
        client.read_to_end(&mut raw).unwrap();
        let sep = raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
        let head = String::from_utf8_lossy(&raw[..sep]).to_ascii_lowercase();
        assert!(raw.starts_with(b"HTTP/1.1 200"), "{head}");
        assert!(head.contains(&format!("content-length: {total}")), "{head}");
        let body = &raw[sep..];
        assert_eq!(body.len() as u64, total, "wrong total byte count from window");
        for (i, b) in body.iter().enumerate() {
            assert_eq!(*b, ((i as u64).wrapping_mul(31) % 251) as u8, "byte mismatch at offset {i}");
        }
    }
}
