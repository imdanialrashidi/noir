//! Separable filtering with one intermediate scanline per worker.
use crate::io::Photo;
use rayon::prelude::*;

#[derive(Clone, Copy)]
pub enum Filter {
    Triangle,
    Lanczos3,
}

struct Taps {
    start: usize,
    weights: Vec<f32>,
}

fn sinc(x: f32) -> f32 {
    let a = x * std::f32::consts::PI;
    if x == 0. { 1. } else { a.sin() / a }
}

fn table(src: u32, dst: u32, filter: Filter) -> Vec<Taps> {
    let ratio = src as f32 / dst as f32;
    let scale = ratio.max(1.);
    let radius = scale
        * match filter {
            Filter::Triangle => 1.,
            Filter::Lanczos3 => 3.,
        };
    (0..dst)
        .map(|i| {
            let center = (i as f32 + 0.5) * ratio;
            let start = (center - radius).floor() as usize;
            let end = ((center + radius).ceil() as usize).min(src as usize);
            let mut weights = (start..end)
                .map(|j| {
                    let d = (j as f32 - (center - 0.5)) / scale;
                    match filter {
                        Filter::Triangle => (1. - d.abs()).max(0.),
                        Filter::Lanczos3 if d.abs() < 3. => sinc(d) * sinc(d / 3.),
                        _ => 0.,
                    }
                })
                .collect::<Vec<_>>();
            let sum: f32 = weights.iter().sum();
            for w in &mut weights {
                *w /= sum;
            }
            Taps { start, weights }
        })
        .collect()
}

pub fn resize(p: &Photo, [x, y, w, h]: [u32; 4], dw: u32, dh: u32, filter: Filter) -> Photo {
    if (w, h) == (dw, dh) {
        return image::imageops::crop_imm(p, x, y, w, h).to_image();
    }
    let xs = table(w, dw, filter);
    let ys = table(h, dh, filter);
    let stride = p.width() as usize;
    let rows = &p.as_raw().as_chunks::<4>().0[y as usize * stride + x as usize..];
    let alpha = rows
        .par_chunks(stride)
        .take(h as usize)
        .any(|r| r[..w as usize].iter().any(|q| q[3] != 1.));
    let mut out = Photo::new(dw, dh);
    out.as_mut()
        .par_chunks_exact_mut(dw as usize * 4)
        .zip(ys.par_iter())
        .for_each_init(
            || vec![[0.; 4]; w as usize],
            |line, (dst, vertical)| {
                line.fill([0.; 4]);
                for (i, &weight) in vertical.weights.iter().enumerate() {
                    let offset = (vertical.start + i) * stride;
                    let src = &rows[offset..offset + line.len()];
                    if alpha {
                        for (t, q) in line.iter_mut().zip(src) {
                            let a = q[3] * weight;
                            for c in 0..3 {
                                t[c] += q[c] * a;
                            }
                            t[3] += a;
                        }
                    } else {
                        for (t, q) in line.iter_mut().zip(src) {
                            for c in 0..4 {
                                t[c] += q[c] * weight;
                            }
                        }
                    }
                }
                for (q, taps) in dst.as_chunks_mut::<4>().0.iter_mut().zip(&xs) {
                    let mut sum = [0.; 4];
                    for (s, &weight) in line[taps.start..].iter().zip(&taps.weights) {
                        for c in 0..4 {
                            sum[c] += s[c] * weight;
                        }
                    }
                    if alpha {
                        let a = sum[3];
                        for c in &mut sum[..3] {
                            *c = if a > 0. { *c / a } else { 0. };
                        }
                    }
                    *q = sum.map(|v| v.clamp(0., 1.));
                }
            },
        );
    out
}
