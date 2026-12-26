use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
pub type Values = BTreeMap<String, f32>;
pub const GROUPS: &[(&str, &str)] = &[
    (
        "Light",
        "exposure contrast brightness highlights shadows whites blacks gamma black_point white_point",
    ),
    (
        "Portrait and film",
        "subject_pop cinematic_skin adaptive_hdr depth_blur smart_sharpen film",
    ),
    ("Color", "temperature tint saturation vibrance"),
    (
        "Tone curve",
        "master_low master_mid master_high red_low red_mid red_high green_low green_mid green_high blue_low blue_mid blue_high",
    ),
    (
        "Color mixer",
        "red_hue red_sat red_lum orange_hue orange_sat orange_lum yellow_hue yellow_sat yellow_lum green_hue green_sat green_lum aqua_hue aqua_sat aqua_lum blue_hue blue_sat blue_lum purple_hue purple_sat purple_lum magenta_hue magenta_sat magenta_lum",
    ),
    (
        "Color grading",
        "shadow_angle shadow_color shadow_level shadow_balance shadow_blend mid_angle mid_color mid_level mid_balance mid_blend light_angle light_color light_level light_balance light_blend",
    ),
    ("Detail", "texture clarity dehaze sharpen masking"),
    ("Noise reduction", "luma chroma dark_noise edge detail"),
    ("Skin protection", "skin"),
    (
        "Film effects",
        "grain size roughness vignette feather bloom halation fade mono",
    ),
];
pub fn bounds(k: &str) -> std::ops::RangeInclusive<f32> {
    match k {
        "exposure" => -4.0..=4.0,
        k if k.ends_with("_angle") => 0.0..=360.0,
        "grain" | "mono" | "skin" | "luma" | "chroma" | "dark_noise" | "fade" | "bloom"
        | "halation" | "sharpen" | "subject_pop" | "cinematic_skin" | "adaptive_hdr"
        | "depth_blur" | "smart_sharpen" | "film" => 0.0..=100.0,
        _ => -100.0..=100.0,
    }
}
pub fn manual_bounds(k: &str) -> std::ops::RangeInclusive<f32> {
    let end = *bounds(k).end();
    -end..=end
}
pub fn validate(v: &Values) -> Result<()> {
    for (k, x) in v {
        ensure!(
            GROUPS
                .iter()
                .any(|(_, names)| names.split_whitespace().any(|s| s == k))
                && bounds(k).contains(x),
            "Invalid setting {k} = {x}"
        );
    }
    Ok(())
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Preset {
    pub version: u32,
    pub id: String,
    pub name: String,
    pub category: String,
    pub description: String,
    pub scenes: String,
    pub intensity: f32,
    pub adaptive_limit: f32,
    pub settings: Values,
}
impl Preset {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.version == 1
                && !self.id.is_empty()
                && self.id.len() < 100
                && self
                    .id
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'-')
                && !self.name.trim().is_empty()
                && (0.0..=150.).contains(&self.intensity)
                && (0.0..=1.).contains(&self.adaptive_limit),
            "Invalid preset header"
        );
        validate(&self.settings)
    }
}
pub fn builtins() -> Result<Vec<Preset>> {
    let list: Vec<Preset> = serde_json::from_str(include_str!("../presets/library.json"))?;
    for p in &list {
        p.validate()?;
    }
    Ok(list)
}
#[derive(Clone, Default, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Edit {
    pub crop: crate::output::Crop,
    pub preset: Option<Preset>,
    pub intensity: f32,
    pub manual: Values,
    pub auto: f32,
    pub adaptive: bool,
    pub seed: u32,
}
impl Edit {
    pub fn values(&self) -> Values {
        let mut v = Values::new();
        if let Some(p) = &self.preset
            && self.intensity > 0.
        {
            for (k, x) in &p.settings {
                v.insert(
                    k.clone(),
                    if k.ends_with("_angle") {
                        *x
                    } else {
                        x * self.intensity / 100.
                    },
                );
            }
        }
        for (k, x) in &self.manual {
            *v.entry(k.clone()).or_default() += x;
        }
        for (k, x) in &mut v {
            let b = bounds(k);
            *x = x.clamp(*b.start(), *b.end())
        }
        v
    }
}
pub fn config() -> std::path::PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config")
        })
        .join("noir")
}
pub fn read<T: serde::de::DeserializeOwned>(p: &std::path::Path) -> Result<T> {
    ensure!(p.metadata()?.len() < 2_000_000, "Settings file too large");
    Ok(serde_json::from_slice(&std::fs::read(p)?)?)
}
pub fn library() -> Result<Vec<Preset>> {
    let mut list = builtins()?;
    let dir = config().join("presets");
    if dir.exists() {
        for entry in std::fs::read_dir(dir)? {
            let path = entry?.path();
            if path.extension().is_some_and(|s| s == "json") {
                match load_preset(&path) {
                    Ok(p) if !list.iter().any(|a| a.id == p.id) => list.push(p),
                    _ => eprintln!("Ignoring invalid or duplicate preset {}", path.display()),
                }
            }
        }
    }
    Ok(list)
}
pub fn load_preset(path: &std::path::Path) -> Result<Preset> {
    let p: Preset = read(path)?;
    p.validate()?;
    Ok(p)
}
pub fn install(p: &Preset) -> Result<()> {
    p.validate()?;
    ensure!(
        !library()?.iter().any(|a| a.id == p.id),
        "ID already installed"
    );
    let dir = config().join("presets");
    std::fs::create_dir_all(&dir)?;
    crate::io::json(&dir.join(format!("{}.json", p.id)), p)
}
impl Edit {
    pub fn validate(&self) -> Result<()> {
        for (k, x) in &self.manual {
            ensure!(manual_bounds(k).contains(x), "Invalid offset {k}");
        }
        validate(
            &self
                .manual
                .iter()
                .map(|(k, x)| (k.clone(), x.abs()))
                .collect(),
        )?;
        if let Some(p) = &self.preset {
            p.validate()?
        }
        ensure!(
            (0.0..=150.).contains(&self.intensity)
                && (0.0..=100.).contains(&self.auto)
                && self.crop.ratio < crate::output::RATIOS.len()
                && (-15.0..=15.).contains(&self.crop.angle)
                && self.crop.inset.iter().all(|v| (0.0..=49.).contains(v)),
            "Invalid edit settings"
        );
        Ok(())
    }
}
