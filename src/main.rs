mod analysis;
mod engine;
mod faces;
mod gui;
mod io;
mod output;
mod resample;
mod settings;
use anyhow::{Context, Result, ensure};
use clap::{Args, Parser, Subcommand};
use output::*;
use serde_json::json;
use settings::*;
use std::path::PathBuf;
#[derive(Parser)]
#[command(version, about = "NOIR · local photographic development")]
struct Cli {
    #[arg(long, global = true, help = "Print machine-readable results")]
    json: bool,
    #[command(subcommand)]
    command: Option<Cmd>,
}
#[derive(Subcommand)]
enum Cmd {
    /// Launch the native editor
    Gui { files: Vec<PathBuf> },
    /// Show installed looks
    ListPresets,
    /// Inspect oriented dimensions and profile
    Info { input: PathBuf },
    /// Measure tone, color and detail
    Analyze {
        input: PathBuf,
        #[arg(long, default_value = "")]
        scene: String,
    },
    /// Develop one photo
    Apply(Develop),
    /// Develop with automatic corrections
    Auto(Develop),
    /// Develop for a specific output profile
    Export(Develop),
    /// Process a directory sequentially
    Batch {
        input: PathBuf,
        #[arg(long)]
        output_dir: PathBuf,
        #[command(flatten)]
        options: Options,
    },
    /// Original plus labeled styles
    ContactSheet {
        #[command(flatten)]
        develop: Develop,
        #[arg(long, default_value = "all")]
        presets: String,
        #[arg(long, default_value_t = 4)]
        columns: u32,
    },
    /// Side-by-side before and after
    Compare(Develop),
    /// Manage JSON presets
    Preset {
        #[command(subcommand)]
        action: Action,
    },
}
#[derive(Subcommand)]
enum Action {
    Validate {
        file: PathBuf,
    },
    Import {
        file: PathBuf,
    },
    Export {
        id: String,
        #[arg(long)]
        output: PathBuf,
    },
}
#[derive(Args)]
struct Develop {
    input: PathBuf,
    #[arg(short, long)]
    output: PathBuf,
    #[command(flatten)]
    options: Options,
}
#[derive(Args)]
struct Options {
    #[arg(long)]
    preset: Option<String>,
    #[arg(long)]
    session: Option<PathBuf>,
    #[arg(long)]
    intensity: Option<f32>,
    #[arg(long)]
    adaptive: bool,
    #[arg(long, allow_hyphen_values = true)]
    exposure: Option<f32>,
    #[arg(long)]
    seed: Option<u32>,
    #[arg(
        long,
        help = "maximum-quality, instagram-tall, instagram-portrait, instagram-square, profile-photo, story, reel-cover, archive, custom"
    )]
    profile: Option<String>,
    #[arg(long,value_parser=["center","pad"])]
    crop: Option<String>,
    #[arg(long)]
    quality: Option<u8>,
    #[arg(long)]
    width: Option<u32>,
    #[arg(long)]
    height: Option<u32>,
    #[arg(long)]
    long_edge: Option<u32>,
    #[arg(long)]
    template: Option<String>,
    #[arg(long,value_parser=["jpg","png","webp"])]
    format: Option<String>,
    #[arg(
        long,
        help = "Copy original EXIF including GPS and embedded thumbnails"
    )]
    preserve_exif: bool,
    #[arg(long, help = "Convert output to this RGB ICC profile")]
    icc: Option<PathBuf>,
    #[arg(
        long,
        help = "Manual parameter, e.g. contrast=10",
        value_name = "KEY=VALUE"
    )]
    set: Vec<String>,
}
fn find(lib: &[Preset], id: &str) -> Result<Preset> {
    lib.iter()
        .find(|p| p.id == id)
        .cloned()
        .with_context(|| format!("Unknown preset {id}"))
}
impl Options {
    fn resolve(self, lib: &[Preset]) -> Result<(Edit, Output)> {
        let (mut e, mut o): (Edit, Output) = if let Some(path) = self.session {
            read(&path)?
        } else {
            (
                Edit {
                    intensity: 100.,
                    ..Edit::default()
                },
                Output::default(),
            )
        };
        if let Some(id) = self.preset {
            let p = find(lib, &id)?;
            e.intensity = p.intensity;
            e.preset = Some(p)
        }
        if let Some(x) = self.intensity {
            e.intensity = x
        }
        if self.adaptive {
            e.adaptive = true
        }
        if let Some(v) = self.seed {
            e.seed = v
        }
        if let Some(x) = self.exposure {
            e.manual.insert("exposure".into(), x);
        }
        for pair in self.set {
            let (k, v) = pair.split_once('=').context("Expected key=value")?;
            e.manual.insert(k.into(), v.parse()?);
        }
        if let Some(profile) = self.profile {
            o = Output::profile(&profile)?
        }
        if let Some(x) = self.crop {
            o.pad = x == "pad"
        }
        if let Some(x) = self.quality {
            o.quality = x
        }
        if let Some(x) = self.width {
            o.width = x
        }
        if let Some(x) = self.height {
            o.height = x
        }
        if let Some(x) = self.long_edge {
            o.long = x
        }
        if let Some(x) = self.template {
            o.template = x
        }
        if self.icc.is_some() {
            o.icc = self.icc
        }
        if self.preserve_exif {
            o.preserve_exif = true;
        }
        if let Some(x) = self.format {
            o.format = x
        }
        e.validate()?;
        o.validate()?;
        Ok((e, o))
    }
}
fn main() -> Result<()> {
    let cli = Cli::parse();
    let lib = library()?;
    let cmd = cli.command.unwrap_or(Cmd::Gui { files: vec![] });
    let auto = matches!(cmd, Cmd::Auto(_));
    let compare = matches!(cmd, Cmd::Compare(_));
    let report = match cmd {
        Cmd::Gui { files } => return gui::run(lib, files),
        Cmd::ListPresets => {
            if !cli.json {
                for p in lib {
                    println!("{:25} {} — {}", p.id, p.name, p.description)
                }
                return Ok(());
            }
            json!(lib)
        }
        Cmd::Info { input } => {
            let (p, label) = io::open(&input)?;
            json!({"width":p.width(),"height":p.height(),"profile":label})
        }
        Cmd::Analyze { input, scene } => {
            let s = analysis::analyze(&io::open(&input)?.0);
            let rec = s.recommend(&lib, &scene);
            let mut data = json!(s);
            if !cli.json
                && let Some(map) = data.as_object_mut()
            {
                map.remove("histograms");
            }
            json!({"analysis":data,"recommended":rec,"reason":s.scene(&scene).1})
        }
        Cmd::Preset { action } => {
            let p = match action {
                Action::Validate { file } => load_preset(&file)?,
                Action::Import { file } => {
                    let p = load_preset(&file)?;
                    install(&p)?;
                    p
                }
                Action::Export { id, output } => {
                    let p = find(&lib, &id)?;
                    io::json(&output, &p)?;
                    p
                }
            };
            json!({"preset":p.id})
        }
        Cmd::Batch {
            input,
            output_dir,
            options,
        } => {
            let files = folder(&input)?;
            let (e, o) = options.resolve(&lib)?;
            std::fs::create_dir_all(&output_dir)?;
            let mut failed = vec![];
            for (i, f) in files.iter().enumerate() {
                eprintln!("[{}/{}] {}", i + 1, files.len(), f.display());
                if let Err(err) = export(f, &output_dir.join(o.name(f, i)?), &e, &o) {
                    failed.push(format!("{}: {err:#}", f.display()));
                }
            }
            let data = json!({"saved":files.len()-failed.len(),"errors":failed});
            if !failed.is_empty() {
                println!("{data}");
                anyhow::bail!("{} files failed", failed.len())
            }
            data
        }
        Cmd::ContactSheet {
            develop: d,
            presets,
            columns,
        } => {
            let (e, o) = d.options.resolve(&lib)?;
            let styles = if presets == "all" {
                builtins()?
            } else {
                presets
                    .split(',')
                    .map(|s| find(&lib, s))
                    .collect::<Result<Vec<_>>>()?
            };
            io::save(
                &d.output,
                sheet(io::open(&d.input)?.0, &styles, &e, columns)?,
                o.quality,
            )?;
            json!({"output":d.output})
        }
        Cmd::Apply(d) | Cmd::Export(d) | Cmd::Auto(d) | Cmd::Compare(d) => {
            let (mut e, o) = d.options.resolve(&lib)?;
            if auto {
                e.auto = 100.
            }
            if compare {
                let p = io::open(&d.input)?.0;
                let stats = analysis::analyze(&p);
                let a = io::small(&e.crop.apply(p), 2048);
                let b = engine::render(a.clone(), &stats.resolve(&e).0);
                let mut pair = io::Photo::new(a.width() * 2, a.height());
                image::imageops::replace(&mut pair, &a, 0, 0);
                image::imageops::replace(&mut pair, &b, a.width().into(), 0);
                io::save(&d.output, pair, o.quality)?
            } else {
                ensure!(
                    o.profile != "archive"
                        || d.output
                            .extension()
                            .is_some_and(|x| x.eq_ignore_ascii_case("png")),
                    "Use .png for archive"
                );
                export(&d.input, &d.output, &e, &o)?
            }
            json!({"output":d.output})
        }
    };
    if cli.json {
        println!("{report}")
    } else {
        println!("{}", serde_json::to_string_pretty(&report)?)
    }
    Ok(())
}
#[cfg(test)]
mod tests;
