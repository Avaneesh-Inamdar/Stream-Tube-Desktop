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

/// Просит перевод `video_id` на `reslang` и ждёт готовности. Бэкенд по
/// настройкам: HTTP-мост (poll) или локальный vot-cli (spawn + wait).
/// Возвращает URL/путь аудиофайла — плеер подставляет его в EDL-источник mpv.
pub fn translate(video_id: &str, reslang: &str) -> Result<String> {
    let s = crate::store::settings_snapshot();
    if s.vot_backend.as_str() == "local" {
        translate_local(video_id, reslang)
    } else {
        translate_bridge(video_id, reslang)
    }
}

// ------------------------------------------------------------- bridge

/// Просит мост перевести `video_id` на `reslang` и опрашивает задачу до
/// готовности. Возвращает абсолютный URL аудиофайла — его плеер подставляет
/// в EDL-источник mpv вместо оригинальной дорожки.
fn translate_bridge(video_id: &str, reslang: &str) -> Result<String> {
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

// ------------------------------------------------------------- local

/// Локальный бэкенд: запускает vot-cli на этой машине (vot_cli_path в
/// настройках, как ytdlp_path). Кеш — <data_dir>/vot/<videoId>.<reslang>.mp3.
/// Блокирующий вызов с жёстким таймаутом; JSON vot-cli мал, читается из пайпа
/// целиком после завершения процесса (переполнение пайпа исключено).
fn translate_local(video_id: &str, reslang: &str) -> Result<String> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    use std::time::Instant;

    let s = crate::store::settings_snapshot();
    let cli = s.vot_cli_path.trim();
    if cli.is_empty() {
        return Err(anyhow!("vot-cli path is not configured (vot_cli_path)"));
    }
    let dir = crate::store::data_dir().join("vot");
    std::fs::create_dir_all(&dir)
        .with_context(|| format!("cannot create cache dir {}", dir.display()))?;
    let target = dir.join(format!("{video_id}.{reslang}.mp3"));
    if target.is_file() {
        return Ok(target.to_string_lossy().replace('\\', "/"));
    }

    let url = format!("https://www.youtube.com/watch?v={video_id}");
    let outdir = format!("--outdir={}", dir.to_string_lossy());
    let reslang_flag = format!("--reslang={reslang}");
    let mut cmd = Command::new(cli);
    cmd.args(["--json", "--no-title", "--no-visual", &reslang_flag, &outdir, &url])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // консольный exe иначе всплывает пустым окном (весь вывод уходит в пайпы)
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd
        .spawn()
        .with_context(|| format!("failed to spawn vot-cli: {cli}"))?;

    let deadline = Instant::now() + JOB_TIMEOUT;
    let status = loop {
        match child.try_wait()? {
            Some(st) => break st,
            None if Instant::now() >= deadline => {
                let _ = child.kill();
                return Err(anyhow!("vot-cli timed out after {}s", JOB_TIMEOUT.as_secs()));
            }
            None => std::thread::sleep(Duration::from_millis(200)),
        }
    };

    let mut stdout = String::new();
    if let Some(mut p) = child.stdout.take() {
        let _ = p.read_to_string(&mut stdout);
    }
    let mut stderr = String::new();
    if let Some(mut p) = child.stderr.take() {
        let _ = p.read_to_string(&mut stderr);
    }
    if !status.success() {
        let tail: String = stderr.trim().chars().rev().take(300).collect();
        let tail: String = tail.chars().rev().collect();
        return Err(anyhow!(
            "vot-cli exited with {}: {}",
            status.code().unwrap_or(-1),
            tail
        ));
    }

    const BRACE_A: char = '{';
    const BRACE_B: char = '}';
    let (a, b) = (stdout.find(BRACE_A), stdout.rfind(BRACE_B));
    let json_txt = a
        .zip(b)
        .filter(|(a, b)| b > a)
        .map(|(a, b)| &stdout[a..=b])
        .context("vot-cli produced no JSON output")?;
    let parsed: serde_json::Value =
        serde_json::from_str(json_txt).context("vot-cli returned invalid JSON")?;
    let r = parsed
        .get("results")
        .and_then(|v| v.get(0))
        .context("vot-cli returned no results")?;
    // anyhow::context требует 'static у сообщения — забираем owned
    let err_msg = r
        .get("error")
        .and_then(|e| e.as_str())
        .unwrap_or("no output file")
        .to_owned();
    let produced = r
        .get("outputPath")
        .or_else(|| r.get("output_path"))
        .and_then(|v| v.as_str())
        .context(err_msg)?
        .to_owned();

    // Стабильное имя кеша <videoId>.<reslang>.<ext> — мгновенные cache hits
    let ext = std::path::Path::new(&produced)
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_else(|| ".mp3".into());
    let final_path = dir.join(format!("{video_id}.{reslang}{ext}"));
    if final_path != std::path::Path::new(&produced) {
        std::fs::rename(&produced, &final_path)
            .or_else(|_| std::fs::copy(&produced, &final_path).map(|_| ()))
            .with_context(|| format!("cannot move {} into cache", produced))?;
    }
    Ok(final_path.to_string_lossy().replace('\\', "/"))
}
