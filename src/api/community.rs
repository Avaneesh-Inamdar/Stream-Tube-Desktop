//! Parser for YouTube channel Community / Posts tab items.
use serde_json::Value;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommunityPost {
    pub id: String,
    pub author: String,
    pub time_text: String,
    pub text: String,
    pub image: Option<String>,
    pub vote_count: Option<String>,
    pub comment_count: Option<String>,
    pub poll_options: Vec<String>,
    pub attached_video_id: Option<String>,
}

fn join_runs(v: &Value) -> String {
    if let Some(s) = v.get("simpleText").and_then(Value::as_str) {
        return s.to_string();
    }
    v.get("runs")
        .and_then(Value::as_array)
        .map(|runs| {
            runs.iter()
                .filter_map(|r| r.get("text").and_then(Value::as_str))
                .collect::<String>()
        })
        .unwrap_or_default()
}

fn parse_post(r: &Value) -> Option<CommunityPost> {
    let id = r.get("postId").and_then(Value::as_str)?.to_string();
    let author = r.get("authorText").map(join_runs).unwrap_or_default();
    let time_text = r.get("publishedTimeText").map(join_runs).unwrap_or_default();
    let text = r.get("contentText").map(join_runs).unwrap_or_default();
    let vote_count = r.get("voteCount").map(join_runs).filter(|s| !s.is_empty());
    let comment_count = r
        .pointer("/actionButtons/commentActionButtonsRenderer/replyButton/buttonRenderer/text")
        .map(join_runs)
        .filter(|s| !s.is_empty());

    let attachment = r.get("backstageAttachment");
    let image = attachment
        .and_then(|a| a.pointer("/backstageImageRenderer/image/thumbnails"))
        .and_then(Value::as_array)
        .and_then(|arr| arr.last())
        .and_then(|t| t.get("url"))
        .and_then(Value::as_str)
        .filter(|u| crate::ui::is_web_url(u))
        .map(str::to_string);

    let attached_video_id = attachment
        .and_then(|a| a.pointer("/videoRenderer/videoId"))
        .and_then(Value::as_str)
        .map(str::to_string);

    let poll_options = attachment
        .and_then(|a| a.pointer("/pollRenderer/choices"))
        .and_then(Value::as_array)
        .map(|choices| {
            choices
                .iter()
                .map(|c| c.get("text").map(join_runs).unwrap_or_default())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();

    Some(CommunityPost {
        id,
        author,
        time_text,
        text,
        image,
        vote_count,
        comment_count,
        poll_options,
        attached_video_id,
    })
}

/// Recursively extracts `backstagePostRenderer` entries from an Innertube response.
pub fn parse_community_posts(root: &Value) -> Vec<CommunityPost> {
    let mut out = Vec::new();
    walk(root, &mut out);
    out
}

fn walk(v: &Value, out: &mut Vec<CommunityPost>) {
    match v {
        Value::Object(map) => {
            if let Some(post) = map.get("backstagePostRenderer").and_then(parse_post) {
                out.push(post);
                return;
            }
            for child in map.values() {
                walk(child, out);
            }
        }
        Value::Array(items) => {
            for child in items {
                walk(child, out);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_text_poll_and_video_posts() {
        let data = json!({
            "contents": [
                {
                    "backstagePostThreadRenderer": {
                        "post": {
                            "backstagePostRenderer": {
                                "postId": "Ugkx123",
                                "authorText": { "runs": [{ "text": "Demo Channel" }] },
                                "publishedTimeText": { "runs": [{ "text": "2 hours ago" }] },
                                "contentText": { "runs": [{ "text": "Next video topic?" }] },
                                "voteCount": { "simpleText": "1.2K" },
                                "backstageAttachment": {
                                    "pollRenderer": {
                                        "choices": [
                                            { "text": { "runs": [{ "text": "Rust" }] } },
                                            { "text": { "runs": [{ "text": "GPUI" }] } }
                                        ]
                                    }
                                }
                            }
                        }
                    }
                },
                {
                    "backstagePostRenderer": {
                        "postId": "Ugkx456",
                        "authorText": { "simpleText": "Demo Channel" },
                        "contentText": { "simpleText": "Check this out" },
                        "backstageAttachment": {
                            "backstageImageRenderer": {
                                "image": { "thumbnails": [{ "url": "file:///etc/passwd" }] }
                            },
                            "videoRenderer": { "videoId": "dQw4w9WgXcQ" }
                        }
                    }
                }
            ]
        });

        let posts = parse_community_posts(&data);
        assert_eq!(posts.len(), 2);
        assert_eq!(posts[0].id, "Ugkx123");
        assert_eq!(posts[0].poll_options, vec!["Rust", "GPUI"]);
        assert_eq!(posts[0].vote_count.as_deref(), Some("1.2K"));
        assert_eq!(posts[1].attached_video_id.as_deref(), Some("dQw4w9WgXcQ"));
        assert_eq!(posts[1].image, None);
    }
}
