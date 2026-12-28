//! Parser and timestamp cursor for YouTube Live Chat Replay on finished streams.
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplayMessage {
    pub offset_ms: u64,
    pub author: String,
    pub text: String,
    pub is_owner: bool,
    pub is_member: bool,
}

fn runs_text(v: &Value) -> String {
    if let Some(s) = v.get("simpleText").and_then(Value::as_str) {
        return s.to_string();
    }
    v.get("runs")
        .and_then(Value::as_array)
        .map(|runs| {
            runs.iter()
                .filter_map(|r| {
                    r.get("text")
                        .and_then(Value::as_str)
                        .or_else(|| r.pointer("/emoji/shortcuts/0").and_then(Value::as_str))
                })
                .collect::<String>()
        })
        .unwrap_or_default()
}

/// Extracts replay chat messages and the next continuation token from a
/// `live_chat/get_live_chat_replay` Innertube response.
pub fn parse_replay_actions(root: &Value) -> (Vec<ReplayMessage>, Option<String>) {
    let cont = root.pointer("/continuationContents/liveChatContinuation");
    let continuation = cont
        .and_then(|c| c.get("continuations"))
        .and_then(Value::as_array)
        .and_then(|arr| {
            arr.iter().find_map(|c| {
                c.pointer("/liveChatReplayContinuationData/continuation")
                    .or_else(|| c.pointer("/playerSeekContinuationData/continuation"))
                    .and_then(Value::as_str)
                    .map(str::to_string)
            })
        });

    let mut messages = Vec::new();
    if let Some(actions) = cont.and_then(|c| c.get("actions")).and_then(Value::as_array) {
        for action in actions {
            let Some(replay) = action.get("replayChatItemAction") else {
                continue;
            };
            let offset_ms = replay
                .get("videoOffsetTimeMsec")
                .and_then(|v| v.as_str().and_then(|s| s.parse::<u64>().ok()).or_else(|| v.as_u64()))
                .unwrap_or(0);
            let Some(inner) = replay.get("actions").and_then(Value::as_array) else {
                continue;
            };
            for sub in inner {
                let Some(msg) = sub.pointer("/addChatItemAction/item/liveChatTextMessageRenderer")
                else {
                    continue;
                };
                let author = msg.get("authorName").map(runs_text).unwrap_or_default();
                let text = msg.get("message").map(runs_text).unwrap_or_default();
                if text.is_empty() {
                    continue;
                }
                let badges = msg.get("authorBadges").and_then(Value::as_array);
                let is_owner = badges.is_some_and(|b| {
                    b.iter().any(|x| {
                        x.pointer("/liveChatAuthorBadgeRenderer/icon/iconType")
                            .and_then(Value::as_str)
                            == Some("OWNER")
                    })
                });
                let is_member = badges.is_some_and(|b| {
                    b.iter().any(|x| {
                        x.pointer("/liveChatAuthorBadgeRenderer/customThumbnail").is_some()
                    })
                });
                messages.push(ReplayMessage {
                    offset_ms,
                    author,
                    text,
                    is_owner,
                    is_member,
                });
            }
        }
    }
    messages.sort_by_key(|m| m.offset_ms);
    (messages, continuation)
}

/// Returns up to `limit` replay messages up to `position_ms` (most recent window).
pub fn visible_replay_messages(
    messages: &[ReplayMessage],
    position_ms: u64,
    limit: usize,
) -> &[ReplayMessage] {
    if limit == 0 || messages.is_empty() {
        return &[];
    }
    let end = messages.partition_point(|m| m.offset_ms <= position_ms);
    let start = end.saturating_sub(limit);
    &messages[start..end]
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_and_syncs_replay_messages_to_playback_time() {
        let payload = json!({
            "continuationContents": {
                "liveChatContinuation": {
                    "continuations": [{
                        "liveChatReplayContinuationData": { "continuation": "next-token" }
                    }],
                    "actions": [
                        {
                            "replayChatItemAction": {
                                "videoOffsetTimeMsec": "12000",
                                "actions": [{
                                    "addChatItemAction": {
                                        "item": {
                                            "liveChatTextMessageRenderer": {
                                                "authorName": { "simpleText": "Owner" },
                                                "message": { "runs": [{ "text": "Welcome!" }] },
                                                "authorBadges": [{ "liveChatAuthorBadgeRenderer": { "icon": { "iconType": "OWNER" } } }]
                                            }
                                        }
                                    }
                                }]
                            }
                        },
                        {
                            "replayChatItemAction": {
                                "videoOffsetTimeMsec": "4000",
                                "actions": [{
                                    "addChatItemAction": {
                                        "item": {
                                            "liveChatTextMessageRenderer": {
                                                "authorName": { "simpleText": "Viewer" },
                                                "message": { "runs": [{ "text": "First" }] }
                                            }
                                        }
                                    }
                                }]
                            }
                        }
                    ]
                }
            }
        });

        let (msgs, next) = parse_replay_actions(&payload);
        assert_eq!(next.as_deref(), Some("next-token"));
        assert_eq!(msgs.len(), 2);
        assert_eq!(msgs[0].author, "Viewer");
        assert!(msgs[1].is_owner);

        assert_eq!(visible_replay_messages(&msgs, 3_999, 10).len(), 0);
        assert_eq!(visible_replay_messages(&msgs, 5_000, 10).len(), 1);
        assert_eq!(visible_replay_messages(&msgs, 15_000, 1)[0].author, "Owner");
    }
}
