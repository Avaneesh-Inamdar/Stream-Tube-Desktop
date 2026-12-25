//! Subscription feed: parallel per-channel fetching with caching (like FreeTube's local feed).
use crate::api::types::*;
use crate::api::{innertube, services};
use crate::store::{self, Subscription};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

pub const VIDEOS_TAB: &str = "EgZ2aWRlb3PyBgQKAjoA";
pub const SHORTS_TAB: &str = "EgZzaG9ydHPyBgUKA5oBAA==";
pub const LIVE_TAB: &str = "EgdzdHJlYW1z8gYECgJ6AA==";

pub fn cached_feed(channel_filter: Option<&[String]>) -> (Vec<VideoItem>, Option<i64>) {
    let subs = store::subscriptions();
    let mut all = Vec::new();
    let mut oldest: Option<i64> = None;
    for s in subs {
        if let Some(f) = channel_filter {
            if !f.contains(&s.channel_id) {
                continue;
            }
        }
        if let Some((vids, at)) = store::feed_cache_get(&s.channel_id) {
            oldest = Some(oldest.map_or(at, |o: i64| o.min(at)));
            all.extend(vids);
        }
    }
    sort_feed(&mut all);
    (all, oldest)
}

pub fn sort_feed(v: &mut Vec<VideoItem>) {
    v.sort_by(|a, b| b.published_ts.unwrap_or(0).cmp(&a.published_ts.unwrap_or(0)));
    let mut seen = std::collections::HashSet::new();
    v.retain(|x| seen.insert(x.id.clone()));
}

fn fetch_channel(sub: &Subscription, full: bool, shorts: bool, live: bool) -> Option<Vec<VideoItem>> {
    let mut out: Vec<VideoItem> = Vec::new();
    let mut ok = false;
    if full {
        if let Ok(p) = innertube::channel(&sub.channel_id, Some(VIDEOS_TAB)) {
            ok = true;
            // refresh name/avatar in subscription list
            if !p.info.name.is_empty() {
                store::subscribe(&sub.channel_id, &p.info.name, p.info.avatar.as_deref());
            }
            let rss_dates = None::<()>;
            let _ = rss_dates;
            out.extend(p.page.items.into_iter().filter_map(|i| match i {
                Item::Video(v) => Some(v),
                _ => None,
            }));
            for (tab, flag) in [(SHORTS_TAB, shorts), (LIVE_TAB, live)] {
                if flag {
                    if let Ok(t) = innertube::channel(&sub.channel_id, Some(tab)) {
                        out.extend(t.page.items.into_iter().filter_map(|i| match i {
                            Item::Video(mut v) => {
                                if v.channel_name.is_empty() {
                                    v.channel_name = sub.name.clone();
                                }
                                v.channel_id.get_or_insert(sub.channel_id.clone());
                                // shorts lack dates; place them by fetch time ordering
                                if v.published_ts.is_none() {
                                    v.published_ts = Some(crate::api::json::now() - 7 * 86400);
                                }
                                Some(v)
                            }
                            _ => None,
                        }));
                    }
                }
            }
        }
    }
    if !ok {
        if let Ok((_, vids)) = services::channel_rss(&sub.channel_id) {
            ok = true;
            out = vids;
            if !shorts {
                out.retain(|v| !v.is_short);
            }
        }
    }
    if !ok {
        return None;
    }
    for v in out.iter_mut() {
        if v.channel_name.is_empty() {
            v.channel_name = sub.name.clone();
        }
        v.channel_id.get_or_insert(sub.channel_id.clone());
        if v.channel_avatar.is_none() {
            v.channel_avatar = sub.avatar.clone();
        }
    }
    Some(out)
}

/// How often the sidebar looks for new uploads.
pub const UPLOAD_CHECK_INTERVAL: std::time::Duration = std::time::Duration::from_secs(30 * 60);

/// The newest dated video. Shorts from a channel's tab carry a made-up time and no
/// date text, so they don't count.
fn latest_upload<'a>(videos: impl Iterator<Item = &'a VideoItem>) -> Option<(&'a str, i64)> {
    videos
        .filter(|v| !v.is_upcoming && v.published_text.is_some())
        .filter_map(|v| v.published_ts.map(|ts| (v.id.as_str(), ts)))
        // the first of equally old ones: channels list the newest first
        .reduce(|newest, v| if v.1 > newest.1 { v } else { newest })
}

/// Notes the latest upload of every subscribed channel that appears in the account's feed.
pub fn record_account_feed(videos: &[VideoItem]) {
    for sub in store::subscriptions() {
        if let Some(latest) = latest_upload(videos.iter().filter(|v| v.channel_id.as_ref() == Some(&sub.channel_id))) {
            store::record_upload(&sub.channel_id, Some(latest));
        }
    }
}

/// Looks for new uploads, for the sidebar's order and dots. The account's feed covers
/// its channels in a few requests; the others, and those never checked, take one RSS
/// request each.
pub fn check_uploads() {
    let account = crate::api::auth::signed_in().then(|| crate::api::auth::subscriptions_videos(4).ok()).flatten();
    let mut subs = store::subscriptions();
    if let Some((videos, _)) = &account {
        record_account_feed(videos);
        let known = store::channels_with_known_uploads();
        let followed = crate::api::auth::account_channels();
        subs.retain(|s| !known.contains(&s.channel_id) || !followed.contains(&s.channel_id));
    }
    let s = store::settings_snapshot();
    let shorts = s.feed_include_shorts && !s.hide_shorts;
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..8.min(subs.len()) {
            scope.spawn(|| {
                while let Some(sub) = subs.get(next.fetch_add(1, Ordering::SeqCst)) {
                    if let Ok((_, videos)) = services::channel_rss(&sub.channel_id) {
                        store::record_upload(&sub.channel_id, latest_upload(videos.iter().filter(|v| shorts || !v.is_short)));
                    }
                }
            });
        }
    });
}

/// Refreshes the feed for all (or filtered) subscriptions. `progress(done, total)` is called from worker threads.
pub fn refresh(channel_filter: Option<Vec<String>>, progress: impl Fn(usize, usize) + Send + Sync + 'static) -> (Vec<VideoItem>, usize) {
    let s = store::settings_snapshot();
    let full = s.feed_source != "rss";
    let (shorts, live) = (s.feed_include_shorts && !s.hide_shorts, s.feed_include_live);
    let subs: Vec<Subscription> = store::subscriptions()
        .into_iter()
        .filter(|x| channel_filter.as_ref().map(|f| f.contains(&x.channel_id)).unwrap_or(true))
        .collect();
    let total = subs.len();
    let subs = Arc::new(subs);
    let next = Arc::new(AtomicUsize::new(0));
    let done = Arc::new(AtomicUsize::new(0));
    let failed = Arc::new(AtomicUsize::new(0));
    let progress = Arc::new(progress);
    let workers = 8.min(total.max(1));
    let mut handles = Vec::new();
    for _ in 0..workers {
        let (subs, next, done, failed, progress) = (subs.clone(), next.clone(), done.clone(), failed.clone(), progress.clone());
        handles.push(std::thread::spawn(move || {
            loop {
                let i = next.fetch_add(1, Ordering::SeqCst);
                let Some(sub) = subs.get(i) else { break };
                match fetch_channel(sub, full, shorts, live) {
                    Some(v) => {
                        store::feed_cache_put(&sub.channel_id, &v);
                        store::record_upload(&sub.channel_id, latest_upload(v.iter()));
                    }
                    None => {
                        failed.fetch_add(1, Ordering::SeqCst);
                    }
                }
                let d = done.fetch_add(1, Ordering::SeqCst) + 1;
                progress(d, total);
            }
        }));
    }
    for h in handles {
        let _ = h.join();
    }
    let filter = channel_filter.as_deref();
    let (feed, _) = cached_feed(filter);
    (feed, failed.load(Ordering::SeqCst))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_latest_upload_skips_undated_shorts_and_premieres() {
        let v = |id: &str, ts: i64, dated: bool, upcoming: bool| VideoItem {
            id: id.into(),
            published_ts: Some(ts),
            published_text: dated.then(|| "1 day ago".into()),
            is_upcoming: upcoming,
            ..Default::default()
        };
        let videos = [v("premiere", 900, true, true), v("newest", 500, true, false), v("same day", 500, true, false), v("short", 800, false, false)];
        assert_eq!(latest_upload(videos.iter()), Some(("newest", 500)));
        assert_eq!(latest_upload([].iter()), None);
    }
}
