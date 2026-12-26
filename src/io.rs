use anyhow::{Context, Result, bail, ensure};
use image::{DynamicImage, ImageDecoder, ImageEncoder, ImageReader, imageops as ops};
use lcms2::{Intent, PixelFormat, Profile, Transform};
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
        let src = Profile::new_icc(&bytes).context("Invalid ICC profile")?;
        convert(&mut p, &src, &Profile::new_srgb())?;
        label = "ICC to sRGB".into();
    }
    for v in p.as_mut() {
        ensure!(v.is_finite(), "Invalid sample");
        *v = v.clamp(0., 1.);
    }
    Ok((p, label))
}
fn convert(p: &mut Photo, src: &Profile, dst: &Profile) -> Result<()> {
    let pw = p.width();
    let t: Transform<[f32; 3], [f32; 3]> = Transform::new(
        src,
        PixelFormat::RGB_FLT,
        dst,
        PixelFormat::RGB_FLT,
        Intent::Perceptual,
    )
    .context("Unsupported ICC profile, convert to RGB first")?;
    let mut rgb = vec![[0_f32; 3]; pw as usize];
    for row in p.as_mut().chunks_exact_mut(pw as usize * 4) {
        for (c, q) in rgb.iter_mut().zip(row.as_chunks::<4>().0) {
            c.copy_from_slice(&q[..3]);
        }
        t.transform_in_place(&mut rgb);
        for (q, c) in row.as_chunks_mut::<4>().0.iter_mut().zip(&rgb) {
            q[..3].copy_from_slice(c)
        }
    }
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
            let dst = Profile::new_icc(&bytes)?;
            convert(&mut p, &Profile::new_srgb(), &dst)?;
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
                let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(f, quality);
                enc.set_icc_profile(icc)?;
                if let Some(data) = exif {
                    enc.set_exif_metadata(data)?;
                }
                let mut buf = im.into_rgba8();
                for q in buf.pixels_mut() {
                    let a = q[3] as u16;
                    for v in &mut q.0[..3] {
                        *v = (((*v as u16) * a + 127) / 255) as u8;
                    }
                }
                enc.encode_image(&DynamicImage::ImageRgba8(buf).into_rgb8())?;
            }
            "png" => {
                let mut enc = image::codecs::png::PngEncoder::new(f);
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
    ops::resize(
        p,
        ((w as f32 * s).round() as u32).max(1),
        ((h as f32 * s).round() as u32).max(1),
        ops::FilterType::Triangle,
    )
}
