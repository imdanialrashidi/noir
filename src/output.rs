use crate::{analysis::*, engine, io::*, settings::*};
use anyhow::{Result, bail, ensure};
use image::imageops as ops;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
pub const RATIOS: &[&str] = &[
    "Free", "Original", "1:1", "4:5", "3:4", "2:3", "9:16", "16:9",
];
pub const PROFILES: &[&str] = &[
    "maximum-quality",
    "instagram-tall",
    "instagram-portrait",
    "instagram-square",
    "story",
    "reel-cover",
    "profile-photo",
    "archive",
    "custom",
];
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Crop {
    pub ratio: usize,
    pub turn: u8,
    pub flip_x: bool,
    pub flip_y: bool,
    pub angle: f32,
    pub inset: [f32; 4],
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Output {
    pub framing: Framing,
    pub profile: String,
    pub width: u32,
    pub height: u32,
    pub long: u32,
    pub pad: bool,
    pub preserve_exif: bool,
    pub icc: Option<PathBuf>,
    pub quality: u8,
    pub sharp: f32,
    pub format: String,
    pub template: String,
}
impl Default for Output {
    fn default() -> Self {
        Self {
            framing: Framing::default(),
            profile: PROFILES[0].into(),
            width: 0,
            height: 0,
            long: 0,
            pad: false,
            preserve_exif: false,
            icc: None,
            quality: 96,
            sharp: 0.,
            format: "jpg".into(),
            template: "{name}-noir".into(),
        }
    }
}
impl Output {
    pub fn profile(name: &str) -> Result<Self> {
        let mut a = Self {
            profile: name.into(),
            ..Default::default()
        };
        match name {
            "instagram-portrait" | "instagram-tall" => {
                a.width = 1080;
                a.height = if name == "instagram-tall" { 1440 } else { 1350 };
                a.sharp = 12.
            }
            "instagram-square" | "profile-photo" => {
                a.width = 1080;
                a.height = 1080
            }
            "story" | "reel-cover" => {
                a.width = 1080;
                a.height = 1920
            }
            "archive" => a.format = "png".into(),
            "maximum-quality" | "custom" => {}
            _ => bail!("Unknown profile. Choose {}", PROFILES.join(", ")),
        }
        Ok(a)
    }
    pub fn name(&self, path: &Path, i: usize) -> Result<String> {
        ensure!(
            !self.template.contains('/') && ["jpg", "png", "webp"].contains(&self.format.as_str()),
            "Invalid template or format"
        );
        Ok(format!(
            "{}.{}",
            self.template
                .replace("{n}", &format!("{:03}", i + 1))
                .replace(
                    "{name}",
                    &path.file_stem().unwrap_or_default().to_string_lossy()
                ),
            self.format
        ))
    }
    pub fn validate(&self) -> Result<()> {
        ensure!(
            (1..=100).contains(&self.quality)
                && (1.0..=5.).contains(&self.framing.zoom)
                && self.framing.position.iter().all(|v| (0.0..=1.).contains(v))
                && (0.0..=100.).contains(&self.sharp)
                && self.long <= 32000,
            "Invalid export settings"
        );
        if self.width != 0 || self.height != 0 {
            check(self.width, self.height)?;
        }
        Ok(())
    }
    pub fn frame(&self, p: Photo) -> Result<Photo> {
        self.validate()?;
        if self.width == 0 {
            return Ok(if self.long > 0 && self.long < p.width().max(p.height()) {
                let s = self.long as f32 / p.width().max(p.height()) as f32;
                resize(
                    &p,
                    (p.width() as f32 * s).round().max(1.) as u32,
                    (p.height() as f32 * s).round().max(1.) as u32,
                )
            } else {
                p
            });
        }
        self.fixed_frame(&p)
    }

    fn fixed_frame(&self, p: &Photo) -> Result<Photo> {
        let (w, h) = (self.width, self.height);
        ensure!(w > 0 && h > 0, "A fixed frame needs both dimensions");
        if self.pad {
            let s = (w as f32 / p.width() as f32).min(h as f32 / p.height() as f32);
            let t = resize(
                p,
                (p.width() as f32 * s).round().max(1.) as u32,
                (p.height() as f32 * s).round().max(1.) as u32,
            );
            let mut out = Photo::from_pixel(w, h, image::Rgba([0., 0., 0., 1.]));
            ops::replace(
                &mut out,
                &t,
                ((w - t.width()) / 2).into(),
                ((h - t.height()) / 2).into(),
            );
            Ok(out)
        } else {
            let [x, y, a, b] = self.framing.window(p.dimensions(), (w, h));
            Ok(crate::resample::resize(
                p,
                [x, y, a, b],
                w,
                h,
                crate::resample::Filter::Lanczos3,
            ))
        }
    }
}
/// Position is a fraction of the available travel on each axis.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Framing {
    pub position: [f32; 2],
    pub zoom: f32,
}
impl Default for Framing {
    fn default() -> Self {
        Self {
            position: [0.5; 2],
            zoom: 1.,
        }
    }
}
impl Framing {
    pub fn window(self, (w, h): (u32, u32), (tw, th): (u32, u32)) -> [u32; 4] {
        let s = (w as f64 / tw as f64).min(h as f64 / th as f64) / self.zoom as f64;
        let a = ((tw as f64 * s).round() as u32).clamp(1, w);
        let b = ((th as f64 * s).round() as u32).clamp(1, h);
        [
            ((w - a) as f32 * self.position[0]) as u32,
            ((h - b) as f32 * self.position[1]) as u32,
            a,
            b,
        ]
    }
}
fn resize(p: &Photo, w: u32, h: u32) -> Photo {
    crate::resample::resize(
        p,
        [0, 0, p.width(), p.height()],
        w,
        h,
        crate::resample::Filter::Lanczos3,
    )
}
fn center(p: Photo, r: f32) -> Photo {
    let (w, h) = p.dimensions();
    let a = w.min((h as f32 * r).round().max(1.) as u32);
    let b = h.min((w as f32 / r).round().max(1.) as u32);
    if (w, h) == (a, b) {
        p
    } else {
        ops::crop_imm(&p, (w - a) / 2, (h - b) / 2, a, b).to_image()
    }
}
impl Crop {
    pub fn apply(&self, mut p: Photo) -> Photo {
        p = match self.turn % 4 {
            1 => ops::rotate90(&p),
            2 => ops::rotate180(&p),
            3 => ops::rotate270(&p),
            _ => p,
        };
        if self.flip_x {
            ops::flip_horizontal_in_place(&mut p)
        }
        if self.flip_y {
            ops::flip_vertical_in_place(&mut p)
        }
        let (w, h) = p.dimensions();
        let ratio = w as f32 / h as f32;
        if self.angle != 0. {
            let (s, c) = self.angle.to_radians().sin_cos();
            let factor = c + s.abs() * ratio.max(1. / ratio);
            let (a, b) = ((w - 1) as f32 / 2., (h - 1) as f32 / 2.);
            p = Photo::from_fn(w, h, |x, y| {
                let dx = (x as f32 - a) / factor;
                let dy = (y as f32 - b) / factor;
                ops::interpolate_bilinear(
                    &p,
                    (a + c * dx + s * dy).clamp(0., 2. * a),
                    (b - s * dx + c * dy).clamp(0., 2. * b),
                )
                .unwrap_or(*p.get_pixel(x, y))
            })
        }
        if self.inset != [0.; 4] {
            let [l, t, r, b] = self.inset.map(|x| x.clamp(0., 49.) / 100.);
            let x = (l * w as f32) as u32;
            let y = (t * h as f32) as u32;
            p = ops::crop_imm(
                &p,
                x,
                y,
                w - x - (r * w as f32) as u32,
                h - y - (b * h as f32) as u32,
            )
            .to_image();
        }
        match self.ratio {
            1 => center(p, ratio),
            2 => center(p, 1.),
            3 => center(p, 0.8),
            4 => center(p, 0.75),
            5 => center(p, 2. / 3.),
            6 => center(p, 9. / 16.),
            7 => center(p, 16. / 9.),
            _ => p,
        }
    }
}
pub fn export_pair(input: &Path, dir: &Path, e: &Edit, pair: &[Output; 2]) -> Result<String> {
    e.validate()?;
    let paths = [
        dir.join(pair[0].name(input, 0)?),
        dir.join(pair[1].name(input, 0)?),
    ];
    ensure!(paths[0] != paths[1], "Choose different output names");
    for (o, path) in pair.iter().zip(&paths) {
        o.validate()?;
        ensure!(!path.exists(), "Already exists: {}", path.display());
    }
    let p = open(input)?.0;
    let edit = analyze(&p).resolve(e).0;
    let rendered = engine::render(e.crop.apply(p), &edit);
    for (o, path) in pair.iter().zip(&paths) {
        let frame = o.fixed_frame(&rendered)?;
        save(path, finish(frame, o), o.quality)?;
    }
    Ok(format!("Post and story saved in {}", dir.display()))
}
fn finish(mut result: Photo, o: &Output) -> Photo {
    if o.sharp > 0. {
        let mut sharp = Edit::default();
        sharp.manual.insert("sharpen".into(), o.sharp);
        result = engine::render(result, &sharp)
    }
    result
}
pub fn export(input: &Path, path: &Path, e: &Edit, o: &Output) -> Result<()> {
    o.validate()?;
    ensure!(
        o.profile != "archive"
            || path
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("png")),
        "Archive requires PNG"
    );
    ensure!(!path.exists(), "Already exists: {}", path.display());
    export_loaded(input, path, e, o, open(input)?.0)
}

pub fn export_loaded(input: &Path, path: &Path, e: &Edit, o: &Output, p: Photo) -> Result<()> {
    o.validate()?;
    e.validate()?;
    ensure!(!path.exists(), "Already exists: {}", path.display());
    let resolved = if e.adaptive || e.auto > 0. {
        analyze(&p).resolve(e).0
    } else {
        e.clone()
    };
    let cropped = e.crop.apply(p);
    let window = if o.width > 0 && !o.pad {
        o.framing.window(cropped.dimensions(), (o.width, o.height))
    } else {
        [0, 0, cropped.width(), cropped.height()]
    };
    let result = finish(
        o.frame(engine::render_window(cropped, &resolved, window))?,
        o,
    );
    let exif = if o.preserve_exif {
        use image::ImageDecoder;
        let mut data = image::ImageReader::open(input)?
            .with_guessed_format()?
            .into_decoder()?
            .exif_metadata()?;
        if let Some(bytes) = data.as_mut() {
            let _ = image::metadata::Orientation::remove_from_exif_chunk(bytes);
        }
        data
    } else {
        None
    };
    save_metadata(path, result, o.quality, exif, o.icc.as_deref())
}
pub fn is_photo_file(p: &Path) -> bool {
    p.is_file()
        && p.extension().is_some_and(|s| {
            ["png", "jpeg", "jpg", "tif", "tiff", "webp"]
                .contains(&s.to_string_lossy().to_lowercase().as_str())
        })
}
pub fn folder(path: &Path) -> Result<Vec<PathBuf>> {
    let mut files = vec![];
    for entry in std::fs::read_dir(path)? {
        let p = entry?.path();
        if is_photo_file(&p) {
            files.push(p)
        }
    }
    files.sort();
    ensure!(!files.is_empty(), "No supported images");
    Ok(files)
}
pub fn sheet(p: Photo, styles: &[Preset], e: &Edit, columns: u32) -> Result<Photo> {
    use font8x8::UnicodeFonts;
    ensure!(
        (1..=12).contains(&columns) && styles.len() <= 120,
        "Use 1–12 columns and at most 120 presets"
    );
    let rows = (styles.len() as u32 + 1).div_ceil(columns);
    let w = 384 * columns;
    let h = 304 * rows;
    check(w, h)?;
    let mut canvas = Photo::from_pixel(w, h, image::Rgba([0.11, 0.11, 0.11, 1.]));
    let stats = analyze(&p);
    let thumb = small(&e.crop.apply(p), 360);
    let thumb = small(
        &thumb,
        if thumb.height() > 250 {
            thumb.width().max(thumb.height()) * 250 / thumb.height()
        } else {
            360
        },
    );
    for i in 0..=styles.len() {
        let x = i as u32 % columns * 384;
        let y = i as u32 / columns * 304;
        let (name, img) = if i == 0 {
            ("Original", thumb.clone())
        } else {
            let mut edit = e.clone();
            edit.preset = Some(styles[i - 1].clone());
            (
                styles[i - 1].name.as_str(),
                engine::render(thumb.clone(), &stats.resolve(&edit).0),
            )
        };
        ops::replace(
            &mut canvas,
            &img,
            (x + (384 - img.width()) / 2).into(),
            (y + 8 + (250 - img.height()) / 2).into(),
        );
        for (j, ch) in name.chars().take(22).enumerate() {
            if let Some(glyph) = font8x8::BASIC_FONTS.get(ch) {
                for (row, bits) in glyph.iter().enumerate() {
                    for col in 0..8 {
                        if bits & (1 << col) != 0 {
                            for dx in 0..2 {
                                for dy in 0..2 {
                                    canvas.put_pixel(
                                        x + 14 + j as u32 * 16 + col * 2 + dx,
                                        y + 271 + row as u32 * 2 + dy,
                                        image::Rgba([0.89, 0.87, 0.83, 1.]),
                                    )
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    Ok(canvas)
}
