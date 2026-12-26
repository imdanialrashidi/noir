use crate::{
    engine::{hsl, lum},
    io::Photo,
    settings::*,
};
use serde::Serialize;
#[derive(Clone, Default, Serialize)]
pub struct Stats {
    pub histograms: Vec<Vec<u32>>,
    pub mean: f32,
    pub median: f32,
    pub p05: f32,
    pub p95: f32,
    pub range: f32,
    pub clipped: [f32; 2],
    pub warm: f32,
    pub green: f32,
    pub yellow: f32,
    pub noise: f32,
    pub sharpness: f32,
    pub cast: f32,
    pub saturation: f32,
    pub auto: Values,
    pub dominant_rgb: [u8; 3],
}
pub fn analyze(p: &Photo) -> Stats {
    let mut s = Stats {
        histograms: vec![vec![0; 256]; 6],
        ..Stats::default()
    };
    let mut bins = [0u32; 512];
    let mut n = 0f32;
    let mut neutral = 0.;
    let mut balance = 0.;
    let mut tint = 0.;
    let step = ((p.width() as f32 * p.height() as f32 / 250000.).sqrt() as usize).max(1);
    for y in (0..p.height()).step_by(step) {
        for x in (0..p.width()).step_by(step) {
            let pixel = p.get_pixel(x, y);
            if pixel[3] < 0.1 {
                continue;
            }
            let [r, g, b, _] = pixel.0.map(|x| x.clamp(0., 1.));
            let v = lum([r, g, b]);
            let [h, sat, _] = hsl([r, g, b]);
            let sample = |i| {
                let [r, g, b, _] = p.get_pixel(i, y).0;
                lum([r, g, b])
            };
            let diff = if x > 0 && x + 1 < p.width() {
                let a = sample(x - 1);
                let b = sample(x + 1);
                let d = (v - (a + b) * 0.5).abs();
                if d < 0.08 && (a - b).abs() < 0.09 {
                    s.noise += d
                }
                (v - a).abs()
            } else {
                0.
            };
            for (hist, z) in s.histograms.iter_mut().zip([v, r, g, b, sat, diff]) {
                hist[(z.clamp(0., 1.) * 255.).round() as usize] += 1
            }
            bins[(r * 7.).round() as usize * 64
                + (g * 7.).round() as usize * 8
                + (b * 7.).round() as usize] += 1;
            s.sharpness += diff;
            s.mean += v;
            s.cast += r - b;
            s.saturation += sat;
            n += 1.;
            if sat > 0.15 {
                if h < 55. {
                    s.warm += 1.
                }
                if (75.0..160.).contains(&h) {
                    s.green += 1.
                }
                if (40.0..75.).contains(&h) {
                    s.yellow += 1.
                }
            }
            if sat < 0.14 && (0.18..0.86).contains(&v) {
                neutral += 1.;
                balance += r - b;
                tint += g - (r + b) * 0.5
            }
        }
    }
    if n == 0. {
        return s;
    }
    let bin = bins
        .iter()
        .enumerate()
        .max_by_key(|(_, x)| **x)
        .map_or(0, |(i, _)| i);
    s.dominant_rgb = [bin / 64, bin / 8 % 8, bin % 8].map(|i| (i * 255 / 7) as u8);
    for a in [
        &mut s.sharpness,
        &mut s.noise,
        &mut s.mean,
        &mut s.cast,
        &mut s.saturation,
        &mut s.warm,
        &mut s.green,
        &mut s.yellow,
    ] {
        *a /= n
    }
    let hist = &s.histograms[0];
    s.clipped = [hist[0] as f32 / n, hist[255] as f32 / n];
    let percentile = |f: f32| {
        let mut count = 0;
        hist.iter()
            .position(|a| {
                count += a;
                count as f32 >= n * f
            })
            .unwrap_or(255) as f32
            / 255.
    };
    s.p05 = percentile(0.05);
    s.median = percentile(0.5);
    s.p95 = percentile(0.95);
    s.range = s.p95 - s.p05;
    let confidence = (s.range * 3.).min(1.);
    let wb = (neutral / n * 4.).min(1.) * (1. - s.cast.abs() * 4.).max(0.) / neutral.max(1.);
    for (k, x) in [
        (
            "exposure",
            (0.46 - s.mean).clamp(-0.2, 0.2) * 1.6 * (s.mean * 4.).min(1.),
        ),
        ("temperature", (-balance * wb * 150.).clamp(-9., 9.)),
        ("tint", (tint * wb * 200.).clamp(-9., 9.)),
        ("contrast", ((0.72 - s.range) * 32.).clamp(-7., 14.)),
        ("highlights", -((s.p95 - 0.8) * 130.).max(0.)),
        ("shadows", ((0.18 - s.p05) * 80.).max(0.)),
        ("vibrance", ((0.35 - s.saturation) * 33.).clamp(-6., 10.)),
        (
            "sharpen",
            (18. - s.noise * 700. - s.sharpness * 90.).max(0.),
        ),
        ("luma", (s.noise * 900.).min(35.)),
        ("chroma", (s.noise * 1250.).min(45.)),
    ] {
        s.auto.insert(k.into(), x * confidence);
    }
    s
}
impl Stats {
    pub fn resolve(&self, e: &Edit) -> (Edit, Vec<String>) {
        let mut out = e.clone();
        let mut notes = vec![];
        if e.adaptive
            && let Some(p) = &mut out.preset
        {
            for (k, x) in &mut p.settings {
                let why = match k.as_str() {
                    "exposure" if self.mean < 0.32 && *x < 0. => "dark frame",
                    "contrast" if self.range > 0.8 => "wide range",
                    "grain" | "clarity" | "sharpen" if self.noise > 0.013 => "noise",
                    "green_sat" if self.green > 0.25 => "dominant greens",
                    "yellow_sat" if self.yellow > 0.09 => "yellow areas",
                    "temperature" | "light_color" if self.cast > 0.16 => "warm cast",
                    "whites" | "exposure" if self.p95 > 0.94 && *x > 0. => "bright highlights",
                    "shadow_color" if self.warm > 0.25 => "warm regions",
                    _ => continue,
                };
                let old = *x;
                *x *= 1. - p.adaptive_limit;
                if old != *x {
                    notes.push(format!("{k} {old:.2} → {x:.2} · {why}"))
                }
            }
            if p.id == "natural-enhance" {
                for (k, v) in &self.auto {
                    let a = p.settings.entry(k.clone()).or_default();
                    let old = *a;
                    *a += v * 0.4;
                    notes.push(format!("{k} {old:.2} → {a:.2} · auto 40%"));
                }
            }
        }
        for (k, x) in &self.auto {
            *out.manual.entry(k.clone()).or_default() += x * e.auto / 100.;
        }
        (out, notes)
    }
    pub fn scene<'a>(&self, tag: &'a str) -> (&'a str, String) {
        let scene = if !tag.is_empty() {
            tag
        } else if self.mean < 0.29 {
            "night"
        } else if self.green > 0.19 {
            "forest"
        } else if self.cast > 0.16 {
            "sunset"
        } else if self.saturation < 0.08 {
            "black-and-white"
        } else if self.warm > 0.18 {
            "portrait"
        } else if self.range > 0.76 {
            "outdoor"
        } else {
            "lifestyle"
        };
        let why = if !tag.is_empty() {
            "selected scene".into()
        } else {
            match scene {
                "night" => format!("{:.0}% mean light", self.mean * 100.),
                "forest" => format!("{:.0}% greens", self.green * 100.),
                "sunset" => format!("{:.0}% red over blue", (self.cast * 100.)),
                "black-and-white" => format!("{:.0}% saturation", self.saturation * 100.),
                "portrait" => format!("{:.0}% warm tones", self.warm * 100.),
                _ => format!("{:.0}% tonal span", self.range * 100.),
            }
        };
        (scene, format!("{scene} · {why}"))
    }
    pub fn recommend(&self, lib: &[Preset], tag: &str) -> Vec<String> {
        let scene = self.scene(tag).0;
        let mut sorted = lib.iter().collect::<Vec<_>>();
        sorted.sort_by_key(|p| {
            (
                !p.scenes.split_whitespace().any(|a| a == scene),
                !p.scenes.contains(if self.mean < 0.35 {
                    "night"
                } else {
                    "portrait"
                }),
            )
        });
        sorted.iter().take(3).map(|p| p.id.clone()).collect()
    }
}
