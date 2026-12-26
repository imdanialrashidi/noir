//! PICO v3 frontal face cascade (Nenad Markus, MIT, see assets/PICO-LICENSE).
use crate::io::{Photo, small};

const MODEL: &[u8; 239632] = include_bytes!("../assets/facefinder");

#[derive(Clone, Copy, Debug)]
pub struct Face {
    pub min: [f32; 2],
    pub max: [f32; 2],
}

fn score(gray: &[u8], stride: usize, x: i32, y: i32, size: i32) -> f32 {
    let pixel = |r: u8, c: u8| {
        let row = y + ((r as i8 as i32 * size) >> 8);
        let col = x + ((c as i8 as i32 * size) >> 8);
        gray[row as usize * stride + col as usize]
    };
    let mut total = 0.;
    let mut threshold = 0.;
    // Each depth-six tree stores 63 pixel pairs, 64 leaf scores and a rejection threshold.
    for tree in MODEL[16..].as_chunks::<512>().0 {
        let mut node = 1;
        for _ in 0..6 {
            let i = (node - 1) * 4;
            let right = pixel(tree[i], tree[i + 1]) <= pixel(tree[i + 2], tree[i + 3]);
            node = node * 2 + usize::from(right);
        }
        let value = |i: usize| f32::from_le_bytes(tree[i..i + 4].try_into().unwrap());
        total += value((node - 1) * 4);
        threshold = value(508);
        if total <= threshold {
            return 0.;
        }
    }
    total - threshold
}

pub fn detect(photo: &Photo) -> Vec<Face> {
    let p = small(photo, 416);
    let (w, h) = (p.width() as i32, p.height() as i32);
    let gray: Vec<_> = p
        .pixels()
        .map(|q| ((76. * q[0] + 150. * q[1] + 29. * q[2]) * q[3]) as u8)
        .collect();
    let mut hits = Vec::new();
    let mut size = 24;
    while size <= w.min(h) {
        let step = (size / 12).max(2) as usize;
        let half = (size + 1) / 2;
        for y in (half..=h - half).step_by(step) {
            for x in (half..=w - half).step_by(step) {
                let q = score(&gray, w as usize, x, y, size);
                if q > 0. {
                    hits.push((x as f32, y as f32, size as f32, q));
                }
            }
        }
        size += size / 8;
    }
    // Combine overlapping detections at nearby scales before accepting a face.
    hits.sort_unstable_by(|a, b| a.3.total_cmp(&b.3));
    let mut faces = Vec::new();
    while let Some((x, y, s, mut confidence)) = hits.pop() {
        let mut count = 1;
        hits.retain(|&(u, v, t, q)| {
            let overlap = (s + t) * 0.5;
            let intersection = (overlap - (x - u).abs()).clamp(0., s.min(t))
                * (overlap - (y - v).abs()).clamp(0., s.min(t));
            if intersection > 0.3 * (s * s + t * t - intersection) {
                count += 1;
                confidence += q;
                false
            } else {
                true
            }
        });
        if count >= 3 && confidence >= 20. {
            let r = s * 0.57;
            faces.push(Face {
                min: [((x - r) / w as f32).max(0.), ((y - r) / h as f32).max(0.)],
                max: [((x + r) / w as f32).min(1.), ((y + r) / h as f32).min(1.)],
            });
        }
    }
    faces
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn blank() {
        assert!(detect(&Photo::new(100, 120)).is_empty());
    }
    #[test]
    #[ignore = "set NOIR_FACE_FIXTURE to a frontal portrait"]
    fn portrait() {
        let path = std::env::var("NOIR_FACE_FIXTURE").unwrap();
        let faces = detect(&crate::io::open(path.as_ref()).unwrap().0);
        eprintln!("{faces:?}");
        assert!(!faces.is_empty());
    }
}
