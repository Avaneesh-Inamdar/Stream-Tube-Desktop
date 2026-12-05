//! Клиент self-hosted vot-bridge (docker-compose, см. vot-bridge/ в корне):
//! тонкий HTTP-сервис поверх vot-cli, который отдаёт готовый аудиофайл
//! перевода. Вызовы блокирующие намеренно — плеер выполняет их через
//! `blocking` в фоновом пуле, как и остальные сервисы в `api/`.

use anyhow::{anyhow, Context, Result};
use serde::Deserialize;
use std::time::{Duration, Instant};

const POLL_INTERVAL: Duration = Duration::from_secs(1);
/// Мост сам прибивает зависший vot-cli; это страховка на случай
/// зависшего или перезапущенного моста.
const JOB_TIMEOUT: Duration = Duration::from_secs(300);

fn agent() -> &'static ureq::Agent {
    static AGENT: std::sync::OnceLock<ureq::Agent> = std::sync::OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(30)))
            .build()
            .new_agent()
    })
}

#[derive(Deserialize)]
struct Job {
    #[serde(default)]
    id: String,
    status: String,
    #[serde(default)]
    audio_url: Option<String>,
    #[serde(default)]
    error: Option<String>,
}

fn bridge_base() -> Result<(String, Option<String>)> {
    let s = crate::store::settings_snapshot();
    let base = s.vot_bridge_url.trim().trim_end_matches('/').to_owned();
    if base.is_empty() {
        return Err(anyhow!("voice-over translation server is not configured"));
    }
    let token = s.vot_token.trim().to_owned();
    Ok((base, (!token.is_empty()).then_some(token)))
}

/// Просит мост перевести `video_id` на `reslang` и опрашивает задачу до
/// готовности. Возвращает абсолютный URL аудиофайла — его плеер подставляет
/// в EDL-источник mpv вместо оригинальной дорожки.
pub fn translate(video_id: &str, reslang: &str) -> Result<String> {
    let (base, token) = bridge_base()?;
    let payload = serde_json::json!({
        "url": format!("https://www.youtube.com/watch?v={video_id}"),
        "reslang": reslang,
    });
    let mut rb = agent().post(&format!("{base}/v1/translate"));
    if let Some(t) = &token {
        rb = rb.header("Authorization", &format!("Bearer {t}"));
    }
    let job: Job = rb
        .send_json(&payload)
        .with_context(|| "translation request to vot-bridge failed")?
        .body_mut()
        .read_json()
        .context("vot-bridge returned invalid JSON")?;

    let deadline = Instant::now() + JOB_TIMEOUT;
    loop {
        if Instant::now() >= deadline {
            return Err(anyhow!("translation timed out after {}s", JOB_TIMEOUT.as_secs()));
        }
        std::thread::sleep(POLL_INTERVAL);
        let mut rb = agent().get(&format!("{base}/v1/translate/{}", job.id));
        if let Some(t) = &token {
            rb = rb.header("Authorization", &format!("Bearer {t}"));
        }
        let st: Job = rb
            .call()
            .context("lost connection to vot-bridge")?
            .body_mut()
            .read_json()
            .context("vot-bridge returned invalid JSON")?;
        match st.status.as_str() {
            "done" => {
                let url = st.audio_url.ok_or_else(|| anyhow!("bridge returned no audio url"))?;
                return Ok(format!("{base}{url}"));
            }
            "failed" => {
                return Err(anyhow!(
                    "{}",
                    st.error.unwrap_or_else(|| "translation failed".into())
                ))
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fails_without_configured_bridge() {
        crate::store::update_settings(|s| s.vot_bridge_url = String::new());
        assert!(translate("dQw4w9WgXcQ", "ru").is_err());
    }
}
