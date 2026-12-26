use crate::{io::Photo, settings::*};
use rayon::prelude::*;
pub fn linear(x: f32) -> f32 {
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}
pub fn encode(x: f32) -> f32 {
    if x <= 0.0031308 {
        x * 12.92
    } else {
        1.055 * x.powf(1. / 2.4) - 0.055
    }
}
pub fn lum(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}
fn unit(x: f32) -> f32 {
    x.clamp(0., 1.)
}
fn smooth(x: f32) -> f32 {
    let x = unit(x);
    x * x * (3. - 2. * x)
}
pub fn hsl([r, g, b]: [f32; 3]) -> [f32; 3] {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let l = (max + min) * 0.5;
    if d < 1e-6 {
        return [0., 0., l];
    }
    let h = if max == r {
        (g - b) / d
    } else if max == g {
        2. + (b - r) / d
    } else {
        4. + (r - g) / d
    };
    [
        (h * 60.).rem_euclid(360.),
        unit(d / (1. - (2. * l - 1.).abs()).max(1e-6)),
        l,
    ]
}
fn rgb([h, s, l]: [f32; 3]) -> [f32; 3] {
    [0., 8., 4.].map(|n| {
        let k = (n + h / 30.).rem_euclid(12.);
        l - s * l.min(1. - l) * (k - 3.).min(9. - k).clamp(-1., 1.)
    })
}
fn skin(h: f32, s: f32, l: f32) -> f32 {
    smooth(1. - ((h + 152.).rem_euclid(360.) - 180.).abs() / 43.)
        * smooth(s * 6.)
        * smooth(l * 14.)
        * smooth((1. - l) * 10.)
}
// Cubic B-spline basis for three interior offsets. Endpoint envelope anchors black and white.
fn curve(x: f32, offsets: [f32; 3]) -> f32 {
    let mut delta = 0.;
    for (i, a) in offsets.into_iter().enumerate() {
        let t = (4. * x - i as f32 - 1.).abs();
        delta += a * if t < 1. {
            (4. - 6. * t * t + 3. * t * t * t) / 6.
        } else {
            (2. - t).max(0.).powi(3) / 6.
        }
    }
    x + delta * x * (1. - x) * 0.8
}
fn grain(x: u32, y: u32, seed: u32) -> f32 {
    let mut n = x.wrapping_mul(0x9e3779b9) ^ y.wrapping_mul(0x85ebca6b) ^ seed;
    n = (n ^ (n >> 16)).wrapping_mul(0x7feb352d);
    n = (n ^ (n >> 15)).wrapping_mul(0x846ca68b);
    (n ^ (n >> 16)) as f32 / u32::MAX as f32 - 0.5
}
fn gamut(c: [f32; 3]) -> [f32; 3] {
    let y = lum(c);
    let center = unit(y);
    let mut scale = 1f32;
    for a in c {
        let d = a - y;
        if d > 1e-6 {
            scale = scale.min((1. - center) / d)
        } else if d < -1e-6 {
            scale = scale.min(-center / d)
        }
    }
    c.map(|a| unit(center + (a - y) * scale))
}
// Soft portrait regions follow detected faces. With no face, favor the center.
fn subject(faces: &[crate::faces::Face], x: f32, y: f32) -> f32 {
    let ellipse = |cx: f32, cy: f32, rx: f32, ry: f32| {
        let d = ((x - cx) / rx).powi(2) + ((y - cy) / ry).powi(2);
        smooth((1. - d) * 1.65)
    };
    if faces.is_empty() {
        return ellipse(0.5, 0.5, 0.46, 0.62);
    }
    faces
        .iter()
        .map(|f| {
            let cx = (f.min[0] + f.max[0]) * 0.5;
            let cy = (f.min[1] + f.max[1]) * 0.5;
            let w = (f.max[0] - f.min[0]).max(0.01);
            let h = (f.max[1] - f.min[1]).max(0.01);
            ellipse(cx, cy, w, h * 1.25).max(ellipse(cx, cy + h * 1.65, w * 1.65, h * 1.8))
        })
        .fold(0., f32::max)
}

pub fn render(p: Photo, e: &Edit) -> Photo {
    let window = [0, 0, p.width(), p.height()];
    render_window(p, e, window)
}

// Keep original coordinates and neighborhoods for grain, vignette and local detail.
pub fn render_window(mut p: Photo, e: &Edit, [left, top, rw, rh]: [u32; 4]) -> Photo {
    let v = e.values();
    if v.values().all(|x| *x == 0.) {
        return p;
    }
    let get = |k: &str| v.get(k).copied().unwrap_or_default() / 100.;
    let ev = (get("exposure") * 100.).exp2();
    let t = get("temperature");
    let tint = get("tint");
    let wb = [1. + 0.34 * t, 1. - 0.24 * tint, 1. - 0.34 * t];
    let contrast = get("contrast");
    let brightness = get("brightness");
    let shadows = get("shadows");
    let highlights = get("highlights");
    let blacks = get("blacks");
    let whites = get("whites");
    let black_point = get("black_point");
    let white_point = get("white_point");
    let gamma = get("gamma");
    let saturation = get("saturation");
    let vibrance = get("vibrance");
    let texture = get("texture");
    let clarity = get("clarity");
    let dehaze = get("dehaze");
    let sharpen = get("sharpen");
    let masking = get("masking");
    let luma = get("luma");
    let chroma = get("chroma");
    let dark_noise = get("dark_noise");
    let edge = get("edge");
    let detail = get("detail");
    let vignette = get("vignette");
    let feather = get("feather");
    let bloom = get("bloom");
    let halation = get("halation");
    let fade = get("fade");
    let mono = get("mono");
    let size = get("size");
    let roughness = get("roughness");
    let protect = get("skin");
    let film = get("film");
    let amount = get("grain") + film * 0.16;
    let pop = get("subject_pop");
    let skin_tone = get("cinematic_skin");
    let hdr = get("adaptive_hdr");
    let depth = get("depth_blur");
    let smart = get("smart_sharpen");
    let subjects = (pop + depth > 0.).then(|| crate::faces::detect(&p));
    let sharpen_only = sharpen > 0. && v.iter().all(|(k, x)| k == "sharpen" || *x == 0.);
    let curves = ["master", "red", "green", "blue"]
        .map(|k| ["low", "mid", "high"].map(|s| get(&format!("{k}_{s}"))));
    let mix = [
        "red", "orange", "yellow", "green", "aqua", "blue", "purple", "magenta",
    ]
    .map(|k| ["hue", "sat", "lum"].map(|s| get(&format!("{k}_{s}"))));
    let grades = ["shadow", "mid", "light"].map(|k| {
        let [angle, color, level, balance, blend] =
            ["angle", "color", "level", "balance", "blend"].map(|s| get(&format!("{k}_{s}")));
        let hue = rgb([angle * 100., 1., 0.5]);
        (
            hue.map(|a| ((a - lum(hue)) * color * 0.32 + level * 0.16) * (1. + blend)),
            balance,
        )
    });
    let (w, h) = p.dimensions();
    let width = w as usize;
    let scale = (w.max(h) as f32 / 3200.).clamp(0.15, 3.);
    let radius = (scale * 1.3).round().max(1.) as usize;
    let local = texture != 0. || sharpen + smart + luma + chroma + dark_noise > 0.;
    let src = local.then(|| p.clone());
    let soft = (clarity != 0. || bloom + halation + hdr > 0.).then(|| crate::io::small(&p, 180));
    let background = (depth > 0.).then(|| {
        let coarse = crate::io::small(&p, 160);
        image::imageops::blur(&coarse, 0.6 + depth * 2.6)
    });
    let seed = e.seed;
    p.as_mut()
        .par_chunks_exact_mut(4)
        .enumerate()
        .for_each(|(i, q)| {
            let x = i % width;
            let y = i / width;
            if x < left as usize
                || x >= (left + rw) as usize
                || y < top as usize
                || y >= (top + rh) as usize
            {
                return;
            }
            let mut c = [q[0], q[1], q[2]];
            let orig = lum(c);
            let [hue, sat, l] = hsl(c);
            let warm = skin(hue, sat, l);
            let guard = (protect + (1. - protect) * skin_tone * 0.8) * warm;
            let dx = (x as f32 + 0.5) / w as f32 - 0.5;
            let dy = (y as f32 + 0.5) / h as f32 - 0.5;
            let focus = subjects
                .as_ref()
                .map_or(0., |f| subject(f, dx + 0.5, dy + 0.5));
            let blur = depth * (1. - focus);
            let mut fine = 0.;
            if let Some(buf) = &src {
                let mut sum = [0.; 3];
                let mut weights = 0.;
                for dy in [-1, 0, 1] {
                    for dx in [-1, 0, 1] {
                        let xx = (x as i32 + dx * radius as i32).clamp(0, w as i32 - 1);
                        let yy = (y as i32 + dy * radius as i32).clamp(0, h as i32 - 1);
                        let a = buf.get_pixel(xx as u32, yy as u32);
                        let diff = lum([a[0], a[1], a[2]]) - orig;
                        let weight = a[3] / (1. + diff * diff * (180. + 160. * edge));
                        weights += weight;
                        for j in 0..3 {
                            sum[j] += a[j] * weight
                        }
                    }
                }
                if weights > 0. {
                    let avg = sum.map(|a| a / weights);
                    let d = orig - lum(avg);
                    let mask =
                        smooth((d.abs() - 0.004 - 0.004 * masking) * 55.) * smooth(orig * 5.);
                    fine = d.clamp(-0.06, 0.06)
                        * ((sharpen * 2. + texture) * mask - texture.min(0.) * (mask - 1.))
                        - d * unit(luma + dark_noise * (1. - orig).powi(3))
                            * (1. - mask * (0.6 + 0.4 * detail));
                    if smart > 0. {
                        let edge_mask = mask * (1. - smooth((d.abs() - 0.055) * 14.));
                        fine += smart * edge_mask * d.clamp(-0.035, 0.035) * (1. - 0.8 * warm);
                    }
                    for j in 0..3 {
                        c[j] += chroma * (avg[j] - c[j] + d);
                    }
                }
            }
            if sharpen_only {
                let bounded = c.map(unit);
                let base = lum(bounded);
                let target = base + fine * smooth((1. - base) * 6.);
                q[..3].copy_from_slice(&gamut(bounded.map(|a| target + (a - base))));
                return;
            }
            let mut glow = 0.;
            let mut local_tone = 0.;
            if let Some(buf) = &soft {
                let a = image::imageops::interpolate_bilinear(
                    buf,
                    ((x as f32 + 0.5) * buf.width() as f32 / w as f32 - 0.5)
                        .clamp(0., (buf.width() - 1) as f32),
                    ((y as f32 + 0.5) * buf.height() as f32 / h as f32 - 0.5)
                        .clamp(0., (buf.height() - 1) as f32),
                )
                .unwrap_or(image::Rgba([orig; 4]));
                let avg = lum([a[0], a[1], a[2]]);
                local_tone = hdr * ((0.5 - avg) * 1.25 + (orig - avg).clamp(-0.1, 0.1) * 0.9);
                fine += clarity * (orig - avg).clamp(-0.1, 0.1) * 0.7;
                glow = smooth((avg - 0.58) * 2.5) * (1. - orig) * 0.32;
            }
            if let Some(bg) = &background {
                let bx = ((dx + 0.5) * bg.width() as f32 - 0.5).clamp(0., (bg.width() - 1) as f32);
                let by =
                    ((dy + 0.5) * bg.height() as f32 - 0.5).clamp(0., (bg.height() - 1) as f32);
                if let Some(sample) = image::imageops::interpolate_bilinear(bg, bx, by) {
                    for j in 0..3 {
                        c[j] += (sample[j] - c[j]) * blur * sample[3];
                    }
                    fine *= 1. - blur;
                }
            }
            let gain = ev * (1. + vignette * 0.85 * smooth((dx * dx + dy * dy) * (2.1 - feather)));
            for j in 0..3 {
                let a = linear(unit(c[j])) * gain * (1. + (wb[j] - 1.) * (1. - guard * 0.55));
                let boost = gain * (1. + (wb[j] - 1.) * (1. - guard * 0.55));
                let knee = 1. - 0.26 * unit(boost - 1.).sqrt();
                let a = if knee < 1. && a > knee {
                    1. - (1. - knee).powi(2) / ((a - knee) + (1. - knee))
                } else {
                    a
                };
                c[j] = encode(a)
            }
            let y0 = lum(c);
            let m = unit(y0);
            let bell = m * (1. - m);
            let mut target = m + bell
                * ((contrast * 1.6 + dehaze) * (m - 0.5)
                    + brightness * 0.75
                    + shadows * (1. - m).powi(3)
                    + highlights * m.powi(3)
                    + whites * m.powi(6)
                    + blacks * (1. - m).powi(6));
            target += bell
                * (local_tone
                    + pop * ((focus - 0.5) * 0.76 + (m - 0.5) * (focus - 0.4) * 0.7)
                    + skin_tone * warm * 0.17
                    + film * (m - 0.5) * 0.45);
            if gamma != 0. {
                target = unit(target).powf((-gamma).exp2())
            }
            target = curve(unit(target), curves[0])
                + black_point * 0.12 * (1. - m)
                + white_point * 0.12 * m
                + fade * 0.21 * (1. - m).powi(2);
            target += fine * (1. - guard * 0.75) * smooth((1. - m) * 6.);
            c = gamut(c.map(|a| target + (a - y0)));
            let [h0, s0, l0] = hsl(c);
            let stops = [0., 30., 60., 120., 180., 240., 280., 320., 360.];
            let index = stops[1..].partition_point(|a| *a < h0).min(7);
            let f = smooth((h0 - stops[index]) / (stops[index + 1] - stops[index]));
            let mix_at = |j: usize| mix[index][j] * (1. - f) + mix[(index + 1) % 8][j] * f;
            let strength = 1. - guard * 0.78;
            let adj = saturation + vibrance * (1. - s0) + mix_at(1);
            c = rgb([
                h0 + mix_at(0) * 45. * strength,
                unit(s0 * (1. + adj * strength)),
                unit(l0 + mix_at(2) * l0 * (1. - l0) * smooth(s0 * 6.)),
            ]);
            for (idx, (color, balance)) in grades.iter().enumerate() {
                let z = unit(m + balance * 0.25);
                let mask = [(1. - z).powi(2), 4. * z * (1. - z), z * z][idx]
                    * strength
                    * (0.28 + 2.88 * bell);
                for j in 0..3 {
                    c[j] += color[j] * mask
                }
            }
            if skin_tone > 0. || film > 0. {
                for j in 0..3 {
                    c[j] += skin_tone * warm * bell * ([0.08, 0.025, -0.05][j] - (c[j] - m) * 0.32);
                    // Warm shoulder and cool toe with a lifted black floor.
                    c[j] += film
                        * ((1. - m).powi(3) * [0.025, 0.034, 0.055][j]
                            - m.powi(3) * [0.012, 0.025, 0.057][j]);
                }
            }
            let cell = ((1.7 + size * 1.5) * scale).round().max(1.) as u32;
            let r = 0.5 + roughness * 0.45;
            let noise = amount
                * (grain(x as u32 / cell, y as u32 / cell, seed) * (1. - r)
                    + grain(x as u32, y as u32, seed ^ 7919) * r)
                * (0.025 + 0.39 * bell);
            for j in 0..3 {
                c[j] = curve(unit(c[j]), curves[j + 1])
                    + glow * (bloom + halation * [1., 0.28, 0.08][j])
                    + noise;
            }
            let gray = if mono > 0. {
                encode(lum(c.map(|a| linear(unit(a)))))
            } else {
                0.
            };
            q[..3].copy_from_slice(&gamut(c.map(|a| a * (1. - mono) + gray * mono)))
        });
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hue_wrap_and_roundtrip() {
        for h in [0., 1., 45., 130., 190., 250., 320., 359.99] {
            let c = rgb([h, 0.63, 0.45]);
            let a = hsl(c);
            assert!((a[0] - h).abs() < 0.001);
            assert!((a[1] - 0.63).abs() < 1e-5)
        }
        assert!((skin(359.99, 0.5, 0.5) - skin(0., 0.5, 0.5)).abs() < 0.001);
        assert!(skin(30., 0.5, 0.25) > 0.9);
        assert_eq!(skin(210., 0.5, 0.25), 0.)
    }
    #[test]
    fn spline() {
        for i in 0..=100 {
            let x = i as f32 / 100.;
            assert_eq!(curve(x, [0.; 3]), x);
            assert!(curve(x, [0.1; 3]) >= x)
        }
    }
}
