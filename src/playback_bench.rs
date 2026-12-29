use crate::player::{controller, view::PlayerView};
use crate::{i18n, perf, player, store, ui};
use anyhow::{Context as _, ensure};
use gpui_kit::*;
use std::{cell::Cell, rc::Rc, time::Duration};

thread_local! {
    static PAINT_COUNT: Cell<u64> = const { Cell::new(0) };
    static PAINTED: Cell<Option<ImageId>> = const { Cell::new(None) };
}

pub(crate) fn painted(id: ImageId) {
    if PAINTED.replace(Some(id)) != Some(id) {
        PAINT_COUNT.set(PAINT_COUNT.get() + 1);
    }
}

async fn wait_for(cx: &mut AsyncApp, what: &str, mut ready: impl FnMut(&App) -> bool) -> anyhow::Result<()> {
    for _ in 0..100 {
        if cx.update(|cx| ready(cx)) {
            return Ok(());
        }
        cx.background_executor().timer(Duration::from_millis(50)).await;
    }
    anyhow::bail!("timed out waiting for {what}, GPUI painted {} images", PAINT_COUNT.get());
}

#[::core::prelude::v1::test]
#[ignore = "opens a Linux GPUI window and plays STREAMTUBE_BENCH_FILE"]
fn local_playback() -> anyhow::Result<()> {
    let path = std::env::var("STREAMTUBE_BENCH_FILE").expect("set STREAMTUBE_BENCH_FILE");
    assert!(std::path::Path::new(&path).is_file());
    assert!(std::env::var_os("STREAMTUBE_DATA_DIR").is_none());
    let video = std::env::var("STREAMTUBE_GPU_VIDEO").context("set STREAMTUBE_GPU_VIDEO to 0, 1 or fallback")?;
    let request_gpu = match video.as_str() {
        "0" => false,
        "1" | "fallback" => true,
        _ => anyhow::bail!("invalid STREAMTUBE_GPU_VIDEO: {video:?}, expected 0, 1 or fallback"),
    };
    let gpu = video == "1" && gpui_kit::guess_compositor() == "Wayland";
    perf::init();
    let sampling = std::env::var("STREAMTUBE_BENCH_SAMPLING").as_deref() == Ok("1");
    store::init();
    store::update_settings(|s| {
        s.gpu_video = request_gpu;
        s.full_resolution = true;
        s.ambient_mode = sampling;
        s.aspect_mode = if sampling && perf::on() { "auto" } else { "original" }.into();
        s.hwdec =
            std::env::var("STREAMTUBE_BENCH_HWDEC").unwrap_or_else(|_| if gpu { "auto" } else { "auto-copy" }.into());
    });
    let completed = Rc::new(Cell::new(None));
    let finished = completed.clone();
    crate::application().run(move |cx| {
        crate::init_app(cx);
        cx.set_global(ui::app::UiState::default());
        let player = controller::player(cx);
        let opts = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(960.), px(540.)), cx))),
            titlebar: Some(TitlebarOptions { title: Some("Stream Tube playback test".into()), ..Default::default() }),
            inactive_frame_interval: None,
            low_power_frame_interval: None,
            ..Default::default()
        };
        let (window, _) = gpui_kit::open_window(opts, cx, |window, cx| {
            ui::apply_theme(Some(window), cx);
            cx.new(|cx| PlayerView::new(player.clone(), false, cx))
        })
        .unwrap();
        if video == "fallback" {
            assert!(gpui_wgpu::video_device().is_some(), "fallback check requires hardware OpenGL on Wayland");
        }
        let mpv = player.update(cx, |p, cx| p.ensure_mpv(cx)).expect("create libmpv");
        let options = if gpu && sampling && !perf::on() { "pause=yes" } else { "pause=no" };
        cx.spawn(async move |cx| {
            player.update(cx, |p, _| p.load_source(&mpv, &path, options)).unwrap();
            let outcome = if sampling && !perf::on() {
                check_frame_samples(cx, &player, &mpv, &path, gpu).await
            } else {
                check_playback(cx, &player, &mpv, gpu).await
            };
            drop(mpv);
            let stopped = window.update(cx, |_, _, cx| {
                player.update(cx, |p, cx| {
                    p.release_tab_engine(cx);
                    ensure!(!p.has_frame(), "player still holds a frame after releasing the engine");
                    Ok(())
                })
            });
            finished.set(Some(outcome.and_then(|()| stopped?)));
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
    completed.take().context("window closed before the check finished")?
}

async fn check_frame_samples(
    cx: &mut AsyncApp,
    player: &Entity<controller::Player>,
    mpv: &player::mpv::Mpv,
    path: &str,
    gpu: bool,
) -> anyhow::Result<()> {
    for (scene, time, vertical_trim, dominant) in [
        ("red before auto crop", 0.0..3.0, 0.0..=0.0, 0),
        ("letterboxed red", 0.0..3.0, 0.11..=0.14, 0),
        ("full-frame blue", 3.0..8.0, 0.0..=0.0, 2),
    ] {
        let paints = PAINT_COUNT.get();
        let mut last = None;
        wait_for(cx, scene, |cx| {
            let p = player.read(cx);
            let Some(frame) = p.frame.as_ref() else { return false };
            if !time.contains(&p.time) || PAINT_COUNT.get() <= paints {
                return false;
            }
            let rgb = p.ambient.map(|c| [c.r, c.g, c.b]);
            let (x, y) = p.auto_crop.trim;
            let texture = frame.as_bytes(0).is_none();
            last = Some((p.time, rgb, (x, y), texture));
            texture == gpu
                && x == 0.0
                && vertical_trim.contains(&y)
                && rgb.is_some_and(|rgb| {
                    rgb[dominant] > 0.65 && rgb.iter().enumerate().all(|(i, &v)| i == dominant || v < 0.2)
                })
        })
        .await
        .with_context(|| {
            format!("{scene}, expected texture={gpu} and vertical trim {vertical_trim:?}, last sample (time, RGB, trim, texture): {last:?}")
        })?;
        eprintln!("[sampling] {scene} (time, RGB, trim, texture): {last:?}");
        if store::settings_snapshot().aspect_mode != "auto" {
            if gpu {
                player.update(cx, |p, cx| {
                    ensure!(p.paused && p.time < 0.1, "expected paused first picture, got paused={} time={}", p.paused, p.time);
                    p.set_paused(false, cx);
                    Ok::<_, anyhow::Error>(())
                })?;
            }
            cx.update(|cx| player::view::set_aspect_mode("auto", cx));
        }
    }
    if gpu {
        mpv.command(&["stop"])?;
        wait_for(cx, "mpv idle", |_| mpv.get_string("idle-active").as_deref() == Some("yes")).await?;
        cx.update(|cx| player::view::set_aspect_mode("original", cx));
        let paints = PAINT_COUNT.get();
        player.update(cx, |p, _| p.load_source(mpv, path, "pause=yes"))?;
        wait_for(cx, "red glow on first paused picture after reload", |cx| {
            let p = player.read(cx);
            p.paused
                && p.time < 0.1
                && PAINT_COUNT.get() > paints
                && p.frame.as_ref().is_some_and(|frame| PAINTED.get() == Some(frame.id))
                && p.ambient.is_some_and(|c| c.r > 0.65 && c.g < 0.2 && c.b < 0.2)
        })
        .await?;
    }
    Ok(())
}

async fn check_playback(
    cx: &mut AsyncApp,
    player: &Entity<controller::Player>,
    mpv: &player::mpv::Mpv,
    gpu: bool,
) -> anyhow::Result<()> {
    if perf::on() {
        cx.background_executor().timer(Duration::from_secs(6)).await;
        let before = PAINT_COUNT.get();
        cx.background_executor().timer(Duration::from_secs(1)).await;
        ensure!(PAINT_COUNT.get() > before, "GPUI stopped painting. Keep the player visible");
    } else {
        wait_for(cx, "first pictures", |cx| player.read(cx).time > 0.4 && PAINTED.get().is_some()).await?;
        player.update(cx, |p, cx| p.set_paused(true, cx));
        let mut previous = None;
        wait_for(cx, "pause", |cx| {
            let frame = player.read(cx).frame.as_ref().map(|frame| frame.id);
            std::mem::replace(&mut previous, frame) == frame
                && mpv.get_string("pause").as_deref() == Some("yes")
                && frame.is_some()
                && PAINTED.get() == frame
        })
        .await?;
        let width = mpv.get_f64("dwidth").context("missing display width")?;
        let height = mpv.get_f64("dheight").context("missing display height")?;
        let direct_vaapi = gpu && width != height && mpv.get_string("hwdec-current").as_deref() == Some("vaapi");
        let oriented = |cx: &App, w: f64, h: f64| {
            mpv.get_f64("dwidth") == Some(w)
                && player.read(cx).frame.as_ref().is_some_and(|frame| {
                    let size = frame.size(0);
                    w == h || size.width.cmp(&size.height) == w.total_cmp(&h)
                })
        };
        let check_still = |cx: &App, w: f64, h: f64| {
            let p = player.read(cx);
            p.paused
                && mpv.get_string("seeking").as_deref() == Some("no")
                && mpv.get_f64("time-pos").is_some_and(|t| (t - 3.0).abs() < 0.1)
                && PAINTED.get() == p.frame.as_ref().map(|frame| frame.id)
                && oriented(cx, w, h)
        };
        let before_seek = mpv.presented_frames();
        let first = PAINTED.get();
        player.update(cx, |p, _| p.seek_to(3.0));
        wait_for(cx, "paused seek", |cx| {
            mpv.presented_frames() > before_seek && PAINTED.get() != first && check_still(cx, width, height)
        })
        .await?;
        let screenshot = store::data_dir().join("paused.png");
        mpv.command(&["screenshot-to-file", &screenshot.to_string_lossy(), "video"])?;
        let dimensions = cx
            .background_executor()
            .spawn(async move {
                let png =
                    controller::finished_png(&screenshot, Duration::from_secs(5)).context("missing screenshot")?;
                std::fs::remove_file(screenshot)?;
                Ok::<_, anyhow::Error>(
                    ::image::ImageReader::new(std::io::Cursor::new(png)).with_guessed_format()?.into_dimensions()?,
                )
            })
            .await?;
        ensure!(dimensions == (width as u32, height as u32), "unexpected screenshot size {dimensions:?}");
        if width != height {
            for (rotation, w, h) in [(90, height, width), (0, width, height)] {
                let previous = PAINTED.get();
                player.update(cx, |p, _| p.set_rotation(rotation));
                wait_for(cx, "paint after rotation", |cx| PAINTED.get() != previous && check_still(cx, w, h)).await?;
            }
        }
        let paints = PAINT_COUNT.get();
        let pictures = mpv.presented_frames();
        player.update(cx, |p, cx| p.set_paused(false, cx));
        wait_for(cx, "resumed playback", |cx| {
            player.read(cx).time > 3.4 && mpv.presented_frames() >= pictures + 3 && PAINT_COUNT.get() >= paints + 3
        })
        .await?;
        if direct_vaapi {
            let decoder = mpv.get_string("hwdec-current");
            ensure!(decoder.as_deref() == Some("vaapi"), "expected vaapi on resume, got {decoder:?}");
            for (rotation, w, h, expected) in [(90, height, width, "vaapi-copy"), (0, width, height, "vaapi")] {
                let start = cx.update(|cx| player.read(cx).time);
                let paints = PAINT_COUNT.get();
                player.update(cx, |p, _| p.set_rotation(rotation));
                wait_for(cx, "rotation during playback", |cx| {
                    player.read(cx).time > start
                        && PAINT_COUNT.get() >= paints + 3
                        && mpv.get_string("hwdec-current").as_deref() == Some(expected)
                        && oriented(cx, w, h)
                })
                .await
                .with_context(|| {
                    let actual = mpv.get_string("hwdec-current");
                    format!("playing at {rotation}°, expected {w}x{h} with {expected}, got hwdec={actual:?}")
                })?;
            }
        }
    }
    cx.update(|cx| {
        let p = player.read(cx);
        let frame = p.frame.as_ref().context("no frame")?;
        let size = frame.size(0);
        let frames = mpv.presented_frames();
        let paints = PAINT_COUNT.get();
        let decoder = mpv.get_string("hwdec-current").unwrap_or_default();
        let texture = frame.as_bytes(0).is_none();
        if perf::on() {
            ensure!(!decoder.is_empty() && decoder != "no", "hardware decoding unavailable");
            let dropped = mpv.get_f64("frame-drop-count").map_or("unknown".to_owned(), |d| d.to_string());
            eprintln!("[bench] texture={texture} hwdec={decoder} size={size:?} pictures={frames} paints={paints} dropped={dropped} time={:.2}", p.time);
        } else {
            eprintln!("[playback] texture={texture} hwdec={decoder} size={size:?}");
        }
        ensure!(paints > 1, "GPUI painted only {paints} images. Keep the player visible");
        ensure!(texture == gpu, "expected GPU video={gpu}, got texture={texture}");
        let renderer = i18n::t(if gpu { "OpenGL (GPU)" } else { "Software (CPU)" });
        ensure!(
            p.stats().iter().any(|(label, value)| *label == "Video renderer" && value == renderer),
            "Stats for nerds should report {renderer}"
        );
        ensure!(frames > 1 && p.time > 3.1, "playback stalled");
        Ok(())
    })
}
