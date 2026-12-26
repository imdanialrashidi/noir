use super::*;
use engine::{encode, linear, render};
use image::Rgba;
use io::Photo;
fn chart(w: u32, h: u32) -> Photo {
    let colors = [
        [0.96, 0.77, 0.58],
        [0.69, 0.38, 0.24],
        [0.28, 0.15, 0.11],
        [0.94, 0.68, 0.09],
        [0.2, 0.49, 0.26],
        [0.15, 0.67, 0.65],
        [0.11, 0.27, 0.55],
        [0.7, 0.17, 0.45],
    ];
    Photo::from_fn(w, h, |x, y| {
        let a = x as f32 / w as f32;
        let b = y as f32 / h as f32;
        let [r, g, blue] = if b < 0.24 {
            [a; 3]
        } else if b < 0.66 {
            colors[(x * 8 / w) as usize].map(|v| v * (1.3 - b))
        } else if b < 0.89 {
            [a, b - 0.42, 1. - a]
        } else {
            let v = if x * 2 < w { 0.12 } else { 0.83 };
            [v + ((x * 217 + y * 397) % 37) as f32 / 700.; 3]
        };
        Rgba([r, g, blue, 1.])
    })
}
fn edit(k: &str, x: f32) -> Edit {
    Edit {
        manual: [(k.into(), x)].into(),
        ..Edit::default()
    }
}
#[test]
fn transfer() {
    for i in 0..=1000 {
        let a = i as f32 / 1000.;
        assert!((encode(linear(a)) - a).abs() < 2e-6)
    }
}
#[test]
fn identity_and_alpha() {
    let mut p = chart(83, 42);
    p.get_pixel_mut(1, 2)[3] = 0.22;
    let a = render(p.clone(), &Edit::default());
    for (x, y) in a.iter().zip(p.iter()) {
        assert!((x - y).abs() < 2e-6)
    }
    let mut e = edit("shadow_color", 27.);
    let base = render(p.clone(), &e);
    e.preset = Some(builtins().unwrap().remove(0));
    assert_eq!(base, render(p, &e));
    assert_eq!(base.get_pixel(1, 2)[3], 0.22)
}
#[test]
fn preset_variance() {
    let p = chart(88, 58);
    let list = builtins().unwrap();
    assert_eq!(list.len(), 21);
    let mut results: Vec<Photo> = vec![];
    for preset in list {
        let e = Edit {
            preset: Some(preset),
            intensity: 100.,
            ..Edit::default()
        };
        let a = render(p.clone(), &e);
        assert!(a.iter().all(|v| (0.0..=1.).contains(v)));
        for b in &results {
            let diff: f32 = a.iter().zip(b.iter()).map(|(x, y)| (x - y).abs()).sum();
            assert!(diff / a.len() as f32 > 0.004)
        }
        results.push(a)
    }
}
#[test]
fn exposure_contrast_and_gray() {
    let p = Photo::from_pixel(15, 13, Rgba([0.24, 0.24, 0.24, 1.]));
    let a = render(p.clone(), &edit("exposure", 1.));
    let v = a.get_pixel(0, 0);
    assert!((linear(v[0]) - 2. * linear(0.24)).abs() < 1e-5);
    assert_eq!(v[0], v[2]);
    assert!(render(p, &edit("contrast", 30.)).get_pixel(0, 0)[0] < 0.24)
}
#[test]
fn texture_and_noise() {
    let mut p = Photo::from_pixel(25, 25, Rgba([0.5; 4]));
    p.get_pixel_mut(12, 12).0 = [0.54; 4];
    let at = |k| render(p.clone(), &edit(k, 80.)).get_pixel(12, 12)[0];
    assert!(at("luma") < 0.54);
    assert!(at("sharpen") > 0.54);
    assert!(render(p, &edit("vignette", -60.)).get_pixel(0, 0)[0] < 0.5)
}
#[test]
fn seeded() {
    let p = chart(60, 40);
    let mut e = edit("grain", 55.);
    let a = render(p.clone(), &e);
    assert_eq!(a, render(p.clone(), &e));
    e.seed += 1;
    assert_ne!(a, render(p, &e))
}
#[test]
fn bounded_auto() {
    let p = chart(120, 80);
    let s = analysis::analyze(&p);
    validate(&s.auto).unwrap();
    assert_eq!(s.auto, analysis::analyze(&p).auto);
    assert_eq!(
        s.recommend(&builtins().unwrap(), "forest")[0],
        "outdoor-explorer"
    );
}
#[test]
fn crop_profiles() {
    let p = chart(120, 80);
    let c = Crop {
        turn: 1,
        ratio: 3,
        ..Crop::default()
    };
    assert_eq!(c.apply(p.clone()).dimensions(), (80, 100));
    for (name, dims) in [
        ("instagram-tall", (1080, 1440)),
        ("reel-cover", (1080, 1920)),
        ("instagram-portrait", (1080, 1350)),
        ("story", (1080, 1920)),
        ("instagram-square", (1080, 1080)),
    ] {
        let o = Output::profile(name).unwrap();
        assert_eq!((o.width, o.height), dims)
    }
    let mut o = Output {
        width: 72,
        height: 90,
        ..Output::default()
    };
    for pad in [false, true] {
        o.pad = pad;
        assert_eq!(o.frame(p.clone()).unwrap().dimensions(), (72, 90))
    }
}
#[test]
fn codecs_and_recovery() -> Result<()> {
    let dir = tempfile::tempdir()?;
    for ext in ["jpg", "png", "webp"] {
        let path = dir.path().join(format!("عکس 1.{ext}"));
        io::save(&path, chart(64, 48), 97)?;
        let (p, label) = io::open(&path)?;
        assert_eq!(p.dimensions(), (64, 48));
        assert!(label.starts_with("ICC"));
        let old = std::fs::read(&path)?;
        assert!(io::save(&path, p, 80).is_err());
        assert_eq!(old, std::fs::read(path)?)
    }
    let bad = dir.path().join("bad.bmp");
    assert!(io::save(&bad, chart(8, 8), 90).is_err());
    assert!(!bad.exists());
    assert!(io::check(32000, 32000).is_err());
    Ok(())
}
#[test]
fn sessions() -> Result<()> {
    let e = edit("contrast", 5.);
    let s: Edit = serde_json::from_str(&serde_json::to_string(&e)?)?;
    assert_eq!(s, e);
    assert!(edit("foo", 1.).validate().is_err());
    assert!(edit("contrast", f32::NAN).validate().is_err());
    Ok(())
}
#[test]
fn orientation() -> Result<()> {
    use image::ImageEncoder;
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("rot.jpg");
    let mut enc = image::codecs::jpeg::JpegEncoder::new(std::fs::File::create(&path)?);
    enc.set_exif_metadata(vec![
        73, 73, 42, 0, 8, 0, 0, 0, 1, 0, 18, 1, 3, 0, 1, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0,
    ])?;
    enc.encode_image(&image::RgbImage::new(40, 28))?;
    assert_eq!(io::open(&path)?.0.dimensions(), (28, 40));
    use image::ImageDecoder;
    for preserve in [false, true] {
        let out = dir.path().join(format!("{preserve}.jpg"));
        let options = Output {
            preserve_exif: preserve,
            ..Output::default()
        };
        export(&path, &out, &Edit::default(), &options)?;
        assert_eq!(io::open(&out)?.0.dimensions(), (28, 40));
        assert_eq!(
            image::ImageReader::open(out)?
                .into_decoder()?
                .exif_metadata()?
                .is_some(),
            preserve
        );
    }
    Ok(())
}
#[test]
#[ignore = "manual fixture generation"]
fn fixture() {
    let path = std::env::var_os("NOIR_FIXTURE").unwrap();
    io::save(std::path::Path::new(&path), chart(4000, 3000), 96).unwrap()
}

#[test]
fn framing_does_not_bleed_hidden_colors() -> Result<()> {
    let source = Photo::from_fn(4, 2, |x, _| {
        if x % 2 == 0 {
            Rgba([1., 0., 0., 1.])
        } else {
            Rgba([0., 0., 1., 0.])
        }
    });
    for (width, height, long, pad) in [(1, 1, 0, false), (1, 1, 0, true), (0, 0, 1, false)] {
        let out = Output {
            width,
            height,
            long,
            pad,
            ..Default::default()
        };
        let framed = out.frame(source.clone())?;
        let pixel = framed.get_pixel(0, 0);
        assert!(
            pixel[0] > 0.999 && pixel[2] < 0.001 && (pixel[3] - 0.5).abs() < 0.001,
            "{pixel:?}"
        );
    }
    Ok(())
}

#[test]
fn parallel_filters_match_reference() {
    use crate::resample::{Filter, resize};
    use image::imageops::{self, FilterType};
    let p = chart(113, 81);
    for [x, y, w, h] in [
        [0, 0, 113, 81],
        [7, 5, 106, 76],
        [112, 0, 1, 81],
        [8, 80, 30, 1],
    ] {
        let view = imageops::crop_imm(&p, x, y, w, h);
        for (dw, dh) in [(1, 1), (24, 38), (120, 97), (w, h)] {
            for (method, reference) in [
                (Filter::Triangle, FilterType::Triangle),
                (Filter::Lanczos3, FilterType::Lanczos3),
            ] {
                let actual = resize(&p, [x, y, w, h], dw, dh, method);
                let expected = imageops::resize(&*view, dw, dh, reference);
                assert!(
                    actual
                        .iter()
                        .zip(expected.iter())
                        .all(|(a, b)| (a - b).abs() < 0.000002)
                );
            }
        }
    }
}

#[test]
fn portrait_controls_are_independent_and_bounded() -> Result<()> {
    let mut p = chart(148, 95);
    p.get_pixel_mut(17, 5)[3] = 0.3;
    for key in [
        "subject_pop",
        "cinematic_skin",
        "adaptive_hdr",
        "film",
        "depth_blur",
        "smart_sharpen",
    ] {
        let e = edit(key, 100.);
        e.validate()?;
        assert!(edit(key, 101.).validate().is_err());
        let result = render(p.clone(), &e);
        assert!(result.iter().all(|v| (0.0..=1.).contains(v)), "{key}");
        assert_eq!(result.get_pixel(17, 5)[3], 0.3);
        assert!(
            p.iter()
                .zip(result.iter())
                .any(|(a, b)| (a - b).abs() > 0.001),
            "{key}"
        );
    }
    let simulated = io::compression_preview(p.clone())?;
    assert_eq!(simulated.dimensions(), p.dimensions());
    assert!(
        p.iter()
            .zip(simulated.iter())
            .any(|(a, b)| (a - b).abs() > 0.01)
    );
    Ok(())
}

#[test]
fn windowed_export_matches_full_render() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let input = dir.path().join("source.png");
    io::save(&input, chart(235, 168), 96)?;
    let source = io::open(&input)?.0;
    for preset in builtins()?.into_iter().skip(18) {
        let path = dir.path().join(format!("{}.png", preset.id));
        let mut e = Edit {
            preset: Some(preset),
            intensity: 95.,
            adaptive: true,
            auto: 32.,
            ..Default::default()
        };
        e.manual.insert("depth_blur".into(), 55.);
        e.crop.turn = 1;
        let mut o = Output::profile("instagram-tall")?;
        o.width = 56;
        o.height = 75;
        o.sharp = 0.;
        o.framing.zoom = 1.6;
        o.framing.position = [1., 0.];
        export(&input, &path, &e, &o)?;
        let saved = image::open(&path)?;
        assert_eq!(saved.color(), image::ColorType::Rgba16);
        let reference = o.frame(render(
            e.crop.apply(source.clone()),
            &analysis::analyze(&source).resolve(&e).0,
        ))?;
        assert!(
            saved
                .into_rgba32f()
                .iter()
                .zip(reference.iter())
                .all(|(a, b)| (a - b).abs() < 0.00002)
        );
    }
    Ok(())
}

#[test]
fn fast_sharpen_matches_full_color_pipeline() {
    // A hue angle without a grade color keeps the full grading path neutral.
    let p = chart(127, 81);
    for strength in [12., 100.] {
        let mut e = edit("sharpen", strength);
        let fast = render(p.clone(), &e);
        e.manual.insert("shadow_angle".into(), 45.);
        let reference = render(p.clone(), &e);
        let max = fast
            .iter()
            .zip(reference.iter())
            .map(|(a, b)| (a - b).abs())
            .fold(0., f32::max);
        assert!(max < 1. / 65535., "max error {max}");
    }
}
