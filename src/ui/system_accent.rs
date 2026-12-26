//! Windows' accent colour (Settings → Personalization → Colors) as the app's accent.
//! It keeps its hue; a very dark or very light one is brought to a lightness that still
//! reads on both themes and under white text.
use gpui_kit::*;
use std::sync::atomic::{AtomicU32, Ordering};
use windows::Foundation::TypedEventHandler;
use windows::UI::ViewManagement::{UIColorType, UISettings};

/// The last colour read, ready to draw with; the default red until then.
static ACCENT: AtomicU32 = AtomicU32::new(0xff0033);

/// The OKLCH lightness an accent may have: about the range of the built-in ones.
const LIGHTNESS: std::ops::RangeInclusive<f32> = 0.55..=0.72;

struct Watcher {
    /// the event registration lives as long as this does
    _settings: UISettings,
    _task: Task<()>,
}
impl Global for Watcher {}

pub fn current() -> u32 {
    ACCENT.load(Ordering::Relaxed)
}

fn read(settings: &UISettings) -> Option<u32> {
    let c = settings.GetColorValue(UIColorType::Accent).ok()?;
    Some(readable((c.R as u32) << 16 | (c.G as u32) << 8 | c.B as u32))
}

/// Reads the colour, then follows it: a change in Windows shows in the app right away.
pub fn init(cx: &mut App) {
    let Ok(settings) = UISettings::new() else { return };
    if let Some(c) = read(&settings) {
        ACCENT.store(c, Ordering::Relaxed);
    }
    let (tx, mut rx) = futures::channel::mpsc::unbounded::<()>();
    // called on one of Windows' own threads
    let _ = settings.ColorValuesChanged(&TypedEventHandler::new(move |_, _| {
        let _ = tx.unbounded_send(());
        Ok(())
    }));
    let task = cx.spawn(async move |cx| {
        use futures::StreamExt;
        while rx.next().await.is_some() {
            cx.update(|cx| {
                let Some(c) = cx.try_global::<Watcher>().and_then(|w| read(&w._settings)) else { return };
                if ACCENT.swap(c, Ordering::Relaxed) != c && crate::store::settings_snapshot().accent_system {
                    super::apply_accent(cx);
                }
            });
        }
    });
    cx.set_global(Watcher { _settings: settings, _task: task });
}

/// `rgb` with its lightness brought into `LIGHTNESS`, the hue kept.
fn readable(rgb: u32) -> u32 {
    let (l, a, b) = to_oklab(rgb);
    if LIGHTNESS.contains(&l) {
        return rgb;
    }
    let l = l.clamp(*LIGHTNESS.start(), *LIGHTNESS.end());
    // less colourful until the screen can show it
    let mut k = 1.0;
    loop {
        let lin = to_linear(l, a * k, b * k);
        if k < 0.02 || lin.iter().all(|v| (-0.0005..=1.0005).contains(v)) {
            return lin.iter().fold(0, |out, v| out << 8 | (encode(*v) * 255.).round() as u32);
        }
        k *= 0.95;
    }
}

fn encode(v: f32) -> f32 {
    let v = v.clamp(0., 1.);
    if v <= 0.003_130_8 { 12.92 * v } else { 1.055 * v.powf(1. / 2.4) - 0.055 }
}

fn to_oklab(rgb: u32) -> (f32, f32, f32) {
    let [r, g, b] = [16, 8, 0].map(|s| {
        let v = (rgb >> s & 0xff) as f32 / 255.;
        if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    });
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    (
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_04 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    )
}

fn to_linear(l: f32, a: f32, b: f32) -> [f32; 3] {
    let l_ = (l + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let m_ = (l - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let s_ = (l - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    [
        4.076_741_7 * l_ - 3.307_711_6 * m_ + 0.230_969_94 * s_,
        -1.268_438 * l_ + 2.609_757_4 * m_ - 0.341_319_38 * s_,
        -0.004_196_086_3 * l_ - 0.703_418_6 * m_ + 1.707_614_7 * s_,
    ]
}

#[cfg(test)]
mod tests {
    use super::{readable, to_oklab};

    #[test]
    fn accents_keep_their_hue_and_stay_readable() {
        // fine as it is
        assert_eq!(readable(0xe81123), 0xe81123);
        for rgb in [0x000000, 0xffffff, 0x00083d, 0x448200, 0x0063b1, 0xffb900, 0x4c4a48] {
            let (l, a, b) = to_oklab(readable(rgb));
            assert!((0.54..=0.73).contains(&l), "{rgb:06x}: lightness {l}");
            let (_, a0, b0) = to_oklab(rgb);
            if a0.hypot(b0) > 0.03 {
                let turn = (b.atan2(a) - b0.atan2(a0)).to_degrees().rem_euclid(360.);
                assert!(turn.min(360. - turn) < 4., "{rgb:06x}: hue moved {turn}°");
            }
        }
    }
}
