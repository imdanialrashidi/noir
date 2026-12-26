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
    assert_eq!(list.len(), 18);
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
