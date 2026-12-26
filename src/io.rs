use anyhow::{Context, Result, bail, ensure};
use image::{DynamicImage, ImageDecoder, ImageEncoder, ImageReader};
use lcms2::{Flags, Intent, PixelFormat, Profile, ThreadContext, Transform};
use rayon::prelude::*;
use std::{fs, io::Write, path::Path};
pub type Photo = image::Rgba32FImage;
pub fn check(w: u32, h: u32) -> Result<()> {
    ensure!(
        w > 0 && h > 0 && w <= 32000 && h <= 32000 && u64::from(w) * u64::from(h) <= 50_000_000,
        "Dimensions {w} × {h} outside 50 MP / 32000 px limit"
    );
    Ok(())
}
pub fn open(path: &Path) -> Result<(Photo, String)> {
    let mut d = ImageReader::open(path)?
        .with_guessed_format()?
        .into_decoder()?;
    let (w, h) = d.dimensions();
    check(w, h)?;
    let orientation = d.orientation()?;
    let icc = d.icc_profile()?;
    let mut img = DynamicImage::from_decoder(d)?;
    img.apply_orientation(orientation);
    let mut p = img.into_rgba32f();
    let mut label = "Untagged · assumed sRGB".to_string();
    if let Some(bytes) = icc {
        convert(&mut p, &bytes, true)?;
        label = "ICC to sRGB".into();
    }
    for v in p.as_mut() {
        ensure!(v.is_finite(), "Invalid sample");
        *v = v.clamp(0., 1.);
    }
    Ok((p, label))
}
fn convert(p: &mut Photo, bytes: &[u8], to_srgb: bool) -> Result<()> {
    let ctx = ThreadContext::new();
    let profile = Profile::new_icc_context(&ctx, bytes).context("Invalid ICC profile")?;
    let srgb = Profile::new_srgb_context(&ctx);
    let (src, dst) = if to_srgb {
        (&profile, &srgb)
    } else {
        (&srgb, &profile)
    };
    // A cache-free transform can safely process independent blocks concurrently.
    let t: Transform<[f32; 3], [f32; 3], ThreadContext, _> = Transform::new_flags_context(
        &ctx,
        src,
        PixelFormat::RGB_FLT,
        dst,
        PixelFormat::RGB_FLT,
        Intent::Perceptual,
        Flags::NO_CACHE,
    )
    .context("Unsupported ICC profile, convert to RGB first")?;
    p.as_mut()
        .as_chunks_mut::<4>()
        .0
        .par_chunks_mut(8192)
        .for_each_init(Vec::new, |rgb, block| {
            rgb.clear();
            rgb.extend(block.iter().map(|q| [q[0], q[1], q[2]]));
            t.transform_in_place(rgb);
            for (q, c) in block.iter_mut().zip(rgb) {
                q[..3].copy_from_slice(c);
            }
        });
    Ok(())
}
pub fn atomic(path: &Path, write: impl FnOnce(&mut fs::File) -> Result<()>) -> Result<()> {
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))?;
    write(tmp.as_file_mut())?;
    tmp.as_file_mut().sync_all()?;
    tmp.persist_noclobber(path)
        .with_context(|| format!("Cannot create {} (choose an unused name)", path.display()))?;
    Ok(())
}
pub fn json(path: &Path, v: &impl serde::Serialize) -> Result<()> {
    atomic(path, |f| Ok(f.write_all(&serde_json::to_vec_pretty(v)?)?))
}
pub fn save(path: &Path, p: Photo, quality: u8) -> Result<()> {
    save_metadata(path, p, quality, None, None)
}
pub fn save_metadata(
    path: &Path,
    p: Photo,
    quality: u8,
    exif: Option<Vec<u8>>,
    profile: Option<&Path>,
) -> Result<()> {
    atomic(path, |f| {
        let mut p = p;
        let icc = if let Some(file) = profile {
            ensure!(file.metadata()?.len() <= 8_000_000, "ICC too large");
            let bytes = fs::read(file)?;
            convert(&mut p, &bytes, false)?;
            bytes
        } else {
            Profile::new_srgb().icc()?
        };
        let im = DynamicImage::ImageRgba32F(p);
        match path
            .extension()
            .and_then(|v| v.to_str())
            .unwrap_or_default()
            .to_lowercase()
            .as_str()
        {
            "jpg" | "jpeg" => {
                // JPEG entropy coding emits many tiny writes. Flush before atomic sync.
                let mut writer = std::io::BufWriter::with_capacity(64 * 1024, f);
                let mut enc =
                    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut writer, quality);
                enc.set_icc_profile(icc)?;
                if let Some(data) = exif {
                    enc.set_exif_metadata(data)?;
                }
                enc.encode_image(&jpeg_rgb(im))?;
                writer.flush()?;
            }
            "png" => {
                use image::codecs::png::{CompressionType, FilterType, PngEncoder};
                let mut enc =
                    PngEncoder::new_with_quality(f, CompressionType::Fast, FilterType::Sub);
                enc.set_icc_profile(icc)?;
                if let Some(data) = exif {
                    enc.set_exif_metadata(data)?;
                }
                DynamicImage::ImageRgba16(im.into_rgba16()).write_with_encoder(enc)?;
            }
            "webp" => {
                let mut enc = image::codecs::webp::WebPEncoder::new_lossless(f);
                enc.set_icc_profile(icc)?;
                if let Some(data) = exif {
                    enc.set_exif_metadata(data)?;
                }
                DynamicImage::ImageRgba8(im.into_rgba8()).write_with_encoder(enc)?;
            }
            _ => bail!("Choose .jpg, .png or .webp"),
        }
        Ok(())
    })
}
pub fn small(p: &Photo, max: u32) -> Photo {
    let (w, h) = p.dimensions();
    let s = (max as f32 / w.max(h) as f32).min(1.);
    crate::resample::resize(
        p,
        [0, 0, w, h],
        ((w as f32 * s).round() as u32).max(1),
        ((h as f32 * s).round() as u32).max(1),
        crate::resample::Filter::Triangle,
    )
}

fn jpeg_rgb(im: DynamicImage) -> image::RgbImage {
    let mut buf = im.into_rgba8();
    for q in buf.pixels_mut() {
        let a = q[3] as u16;
        for v in &mut q.0[..3] {
            *v = (((*v as u16) * a + 127) / 255) as u8;
        }
    }
    DynamicImage::ImageRgba8(buf).into_rgb8()
}

/// Approximate a social JPEG re-encode on the display copy only.
pub fn compression_preview(p: Photo) -> Result<Photo> {
    let rgb = jpeg_rgb(DynamicImage::ImageRgba32F(p));
    let mut bytes = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 78).encode_image(&rgb)?;
    Ok(image::load_from_memory_with_format(&bytes, image::ImageFormat::Jpeg)?.into_rgba32f())
}
