use anyhow::Result;
use std::{fs, process::Command};
#[test]
fn offline_workflow() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    fs::create_dir(root.join("in"))?;
    let photo = "in/نمونه 1.png";
    image::RgbImage::from_fn(64, 48, |x, y| {
        image::Rgb([(x * 4) as u8, (y * 5) as u8, 85])
    })
    .save(root.join(photo))?;
    let original = fs::read(root.join(photo))?;
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_noir"))
            .env_remove("DISPLAY")
            .env_remove("WAYLAND_DISPLAY")
            .env("XDG_CONFIG_HOME", root)
            .current_dir(root)
            .args(args)
            .output()
            .unwrap()
    };
    for args in [
        vec!["info", photo],
        vec!["analyze", photo, "--json"],
        vec!["auto", photo, "--output", "auto.webp"],
        vec![
            "apply",
            photo,
            "--preset",
            "dark-masculine",
            "--output",
            "dark.png",
        ],
        vec![
            "compare",
            photo,
            "--preset",
            "american-90s",
            "--output",
            "pair.jpg",
        ],
        vec![
            "preset",
            "export",
            "noir-signature",
            "--output",
            "style.json",
        ],
        vec!["preset", "validate", "style.json"],
        vec![
            "batch",
            "in",
            "--adaptive",
            "--preset",
            "golden-hour",
            "--output-dir",
            "out",
        ],
        vec![
            "contact-sheet",
            photo,
            "--presets",
            "indie-rock",
            "--columns",
            "2",
            "--output",
            "sheet.jpg",
        ],
    ] {
        let r = run(&args);
        assert!(
            r.status.success(),
            "{args:?} {}",
            String::from_utf8_lossy(&r.stderr)
        );
    }
    assert_eq!(
        image::image_dimensions(root.join("out/نمونه 1-noir.jpg"))?,
        (64, 48)
    );
    assert_eq!(image::image_dimensions(root.join("pair.jpg"))?, (128, 48));
    let mut p: serde_json::Value = serde_json::from_slice(&fs::read(root.join("style.json"))?)?;
    p["id"] = "mine".into();
    fs::write(root.join("mine.json"), serde_json::to_vec(&p)?)?;
    assert!(run(&["preset", "import", "mine.json"]).status.success());
    assert!(!run(&["apply", photo, "--output", photo]).status.success());
    assert_eq!(original, fs::read(root.join(photo))?);
    fs::write(root.join("in/broken.png"), b"broken")?;
    assert!(
        !run(&["batch", "in", "--preset", "mine", "--output-dir", "out2"])
            .status
            .success()
    );
    assert!(root.join("out2/نمونه 1-noir.jpg").exists());
    Ok(())
}
