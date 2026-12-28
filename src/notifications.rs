//! Upload notification inbox, sleep timer, and stable volume filter constant.

/// libmpv audio filter string for YouTube-style "Stable volume" loudness normalization.
pub const STABLE_VOLUME_AF: &str = "loudnorm=I=-16:TP=-1.5:LRA=11";
const MAX_NOTIFICATIONS: usize = 200;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotificationItem {
    pub video_id: String,
    pub title: String,
    pub channel_name: String,
    pub published_text: String,
    pub read: bool,
}

#[derive(Clone, Debug, Default)]
pub struct NotificationInbox {
    items: Vec<NotificationItem>,
}

impl NotificationInbox {
    pub fn items(&self) -> &[NotificationItem] {
        &self.items
    }

    pub fn unread_count(&self) -> usize {
        self.items.iter().filter(|n| !n.read).count()
    }

    /// Prepends a new upload alert if this `video_id` is not already in the inbox.
    pub fn push(&mut self, mut item: NotificationItem) -> bool {
        if item.video_id.is_empty() || self.items.iter().any(|n| n.video_id == item.video_id) {
            return false;
        }
        item.read = false;
        self.items.insert(0, item);
        self.items.truncate(MAX_NOTIFICATIONS);
        true
    }

    pub fn mark_read(&mut self, video_id: &str) -> bool {
        if let Some(item) = self.items.iter_mut().find(|n| n.video_id == video_id) {
            let changed = !item.read;
            item.read = true;
            changed
        } else {
            false
        }
    }

    pub fn mark_all_read(&mut self) {
        for item in &mut self.items {
            item.read = true;
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct SleepTimer {
    remaining_secs: Option<u64>,
}

impl SleepTimer {
    pub fn set_minutes(&mut self, minutes: u64) {
        self.remaining_secs = (minutes > 0).then_some(minutes.saturating_mul(60));
    }

    pub fn cancel(&mut self) {
        self.remaining_secs = None;
    }

    pub fn remaining_secs(&self) -> Option<u64> {
        self.remaining_secs
    }

    /// Advances the timer by `elapsed_secs`. Returns `true` exactly when it expires.
    pub fn tick(&mut self, elapsed_secs: u64) -> bool {
        let Some(left) = self.remaining_secs else {
            return false;
        };
        if elapsed_secs >= left {
            self.remaining_secs = None;
            true
        } else {
            self.remaining_secs = Some(left - elapsed_secs);
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alert(id: &str) -> NotificationItem {
        NotificationItem {
            video_id: id.into(),
            title: format!("Video {id}"),
            channel_name: "Channel".into(),
            published_text: "1m ago".into(),
            read: false,
        }
    }

    #[test]
    fn inbox_deduplicates_and_tracks_unread() {
        let mut inbox = NotificationInbox::default();
        assert!(inbox.push(alert("v1")));
        assert!(!inbox.push(alert("v1")));
        assert!(inbox.push(alert("v2")));
        assert_eq!(inbox.unread_count(), 2);
        assert_eq!(inbox.items()[0].video_id, "v2");

        assert!(inbox.mark_read("v2"));
        assert!(!inbox.mark_read("v2"));
        assert_eq!(inbox.unread_count(), 1);
        inbox.mark_all_read();
        assert_eq!(inbox.unread_count(), 0);
    }

    #[test]
    fn sleep_timer_counts_down_and_fires_once() {
        let mut t = SleepTimer::default();
        assert!(!t.tick(10));
        t.set_minutes(1);
        assert_eq!(t.remaining_secs(), Some(60));
        assert!(!t.tick(25));
        assert_eq!(t.remaining_secs(), Some(35));
        assert!(t.tick(35));
        assert_eq!(t.remaining_secs(), None);
        assert!(!t.tick(5));
    }

    #[test]
    fn stable_volume_filter_is_loudnorm() {
        assert!(STABLE_VOLUME_AF.starts_with("loudnorm="));
    }
}
