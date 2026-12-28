//! Shared watch queue supporting "Add to queue", "Play next", reorder and remove.
use crate::api::types::VideoItem;

#[derive(Clone, Debug, Default)]
pub struct VideoQueue {
    items: Vec<VideoItem>,
}

impl VideoQueue {
    pub fn items(&self) -> &[VideoItem] {
        &self.items
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Appends a video to the end of the queue (deduplicating by video id).
    pub fn add_to_queue(&mut self, video: VideoItem) {
        if video.id.is_empty() || self.items.iter().any(|v| v.id == video.id) {
            return;
        }
        self.items.push(video);
    }

    /// Moves/inserts a video at the front so it plays immediately next.
    pub fn play_next(&mut self, video: VideoItem) {
        if video.id.is_empty() {
            return;
        }
        self.items.retain(|v| v.id != video.id);
        self.items.insert(0, video);
    }

    pub fn remove(&mut self, video_id: &str) -> bool {
        let before = self.items.len();
        self.items.retain(|v| v.id != video_id);
        self.items.len() != before
    }

    pub fn move_item(&mut self, from: usize, to: usize) -> bool {
        if from >= self.items.len() || to >= self.items.len() {
            return false;
        }
        if from != to {
            let item = self.items.remove(from);
            self.items.insert(to, item);
        }
        true
    }

    pub fn pop_next(&mut self) -> Option<VideoItem> {
        if self.items.is_empty() {
            None
        } else {
            Some(self.items.remove(0))
        }
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vid(id: &str) -> VideoItem {
        VideoItem {
            id: id.into(),
            title: format!("Title {id}"),
            ..Default::default()
        }
    }

    #[test]
    fn add_play_next_reorder_and_remove() {
        let mut q = VideoQueue::default();
        q.add_to_queue(vid("a"));
        q.add_to_queue(vid("b"));
        q.add_to_queue(vid("a")); // duplicate ignored
        assert_eq!(q.len(), 2);

        q.play_next(vid("c"));
        assert_eq!(q.items().iter().map(|v| v.id.as_str()).collect::<Vec<_>>(), vec!["c", "a", "b"]);

        q.play_next(vid("b")); // moves existing item to front
        assert_eq!(q.items().iter().map(|v| v.id.as_str()).collect::<Vec<_>>(), vec!["b", "c", "a"]);

        assert!(q.move_item(2, 1));
        assert_eq!(q.items().iter().map(|v| v.id.as_str()).collect::<Vec<_>>(), vec!["b", "a", "c"]);

        assert!(q.remove("a"));
        assert!(!q.remove("missing"));
        assert_eq!(q.pop_next().map(|v| v.id), Some("b".into()));
        assert_eq!(q.pop_next().map(|v| v.id), Some("c".into()));
        assert!(q.is_empty());
    }
}
