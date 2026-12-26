mod guide;
mod project;
mod strip;
mod studio;
use crate::{analysis::*, engine, faces, io, output::*, settings::*};
use anyhow::{Context as _, Result};
use eframe::egui::*;
use rfd::FileDialog;
use std::{
    collections::BTreeSet,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
use studio::Studio;
const ACCENT: Color32 = Color32::from_rgb(227, 177, 124);
const DARK: Color32 = Color32::from_rgb(21, 22, 24);
#[derive(Default)]
struct App {
    autosave: project::Autosave,
    strip: strip::Strip,
    studio: Studio,
    in_studio: bool,
    faces: Vec<faces::Face>,
    face_crop: Option<Crop>,
    hide_looks: bool,
    lib: Vec<Preset>,
    files: Vec<PathBuf>,
    pending_drop: Vec<PathBuf>,
    index: usize,
    edit: Edit,
    output: Output,
    undo: Vec<Edit>,
    redo: Vec<Edit>,
    copied: Option<Edit>,
    drag: Option<Edit>,
    photo: Option<Arc<io::Photo>>,
    thumb_base: Arc<io::Photo>,
    stats: Stats,
    info: String,
    before: Option<TextureHandle>,
    after: Option<TextureHandle>,
    thumbs: Vec<TextureHandle>,
    status: String,
    search: String,
    category: String,
    tag: String,
    favorites: BTreeSet<String>,
    custom: String,
    split: bool,
    pos: f32,
    zoom: f32,
    inspect: bool,
    pan: Vec2,
    grid: bool,
    clip: bool,
    crop: bool,
    columns: u32,
    generation: u64,
    preview_generation: Option<u64>,
    pending_export: Option<ExportMode>,
    compression: bool,
    requested: Option<Instant>,
    busy: bool,
    loading: bool,
    rx: Option<mpsc::Receiver<Event>>,
    tx: Option<mpsc::Sender<Event>>,
    cancel: Arc<AtomicBool>,
    exporting: bool,
    batch: bool,
    errors: Vec<String>,
    checked: BTreeSet<usize>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ExportMode {
    Single,
    Batch,
    Sheet,
    Pair,
}
enum Event {
    Loaded(u64, Result<Loaded>),
    Failed(u64, String),
    Preview(u64, TextureHandle, TextureHandle, Option<Vec<faces::Face>>),
    Tile(PathBuf, Option<TextureHandle>),
    Thumb(u64, TextureHandle),
    Progress(String),
    Error(String),
    Done(Result<String>),
}
type Loaded = (Arc<io::Photo>, Arc<io::Photo>, Stats, String);
pub fn run(lib: Vec<Preset>, files: Vec<PathBuf>) -> Result<()> {
    eframe::run_native(
        "NOIR",
        eframe::NativeOptions {
            // winit 0.30 delivers file drops on X11, including XWayland.
            #[cfg(target_os = "linux")]
            event_loop_builder: Some(Box::new(|builder| {
                use winit::platform::x11::EventLoopBuilderExtX11;
                if std::env::var_os("DISPLAY").is_some_and(|s| !s.is_empty())
                    && std::env::var_os("NOIR_NATIVE_WAYLAND").is_none()
                {
                    builder.with_x11();
                }
            })),
            viewport: ViewportBuilder::default()
                .with_app_id("noir")
                .with_icon(eframe::icon_data::from_png_bytes(include_bytes!(
                    "../packaging/noir.png"
                ))?)
                .with_inner_size([1280., 760.])
                .with_min_inner_size([850., 530.]),
            ..Default::default()
        },
        Box::new(|cc| {
            let mut v = Visuals::dark();
            guide::install_font(&cc.egui_ctx);
            v.panel_fill = Color32::from_rgb(32, 33, 36);
            v.selection.bg_fill = Color32::from_rgb(110, 77, 51);
            v.selection.stroke.color = ACCENT;
            v.widgets.inactive.bg_fill = Color32::from_gray(55);
            v.slider_trailing_fill = true;
            cc.egui_ctx.set_visuals(v);
            cc.egui_ctx.style_mut(|s| {
                s.spacing.item_spacing = vec2(8., 7.);
                s.spacing.button_padding = vec2(8., 6.);
                s.interaction.tooltip_delay = 0.32;
                s.spacing.slider_width = 130.;
                s.text_styles
                    .insert(TextStyle::Small, FontId::proportional(12.));
                s.text_styles
                    .insert(TextStyle::Body, FontId::proportional(14.));
                s.visuals.widgets.noninteractive.fg_stroke.color = Color32::from_gray(207);
            });
            let (tx, rx) = mpsc::channel();
            let favorites = read(&config().join("favorites.json")).unwrap_or_default();
            let mut app = App {
                checked: (0..files.len()).collect(),
                files: files
                    .into_iter()
                    .map(|p| std::path::absolute(&p).unwrap_or(p))
                    .collect(),
                lib,
                tx: Some(tx),
                rx: Some(rx),
                columns: 4,
                pos: 0.5,
                favorites,
                ..Default::default()
            };
            if let Err(e) = app.restore_project(&config()) {
                app.autosave.error = Some(format!("Cannot restore project · {e}"));
            }
            app.load(&cc.egui_ctx, app.index);
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| anyhow::anyhow!("{e}"))
}
fn texture(ctx: &Context, p: io::Photo) -> TextureHandle {
    let (w, h) = p.dimensions();
    let buf = image::DynamicImage::ImageRgba32F(p).into_rgba8();
    ctx.load_texture(
        "photo",
        ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &buf),
        TextureOptions::LINEAR,
    )
}
fn combo(ui: &mut Ui, id: &str, current: &mut String, choices: &[&str]) -> bool {
    let old = current.clone();
    ComboBox::from_id_salt(id)
        .selected_text(if old.is_empty() { "All" } else { &old })
        .show_ui(ui, |ui| {
            for &name in choices {
                ui.selectable_value(
                    current,
                    name.into(),
                    if name.is_empty() { "All" } else { name },
                );
            }
        });
    old != *current
}
fn slider(ui: &mut Ui, k: &str, x: &mut f32, b: std::ops::RangeInclusive<f32>) {
    ui.horizontal(|ui| {
        ui.spacing_mut().slider_width = (ui.available_width() - 142.).max(60.);
        ui.add_sized([85., 20.], Label::new(k.replace('_', " ")).truncate())
            .on_hover_text(k);
        let r = ui.add(Slider::new(x, b).max_decimals(if k == "exposure" { 2 } else { 1 }));
        if r.double_clicked() {
            *x = 0.
        }
    });
}
impl App {
    fn job(&self, ctx: &Context, f: impl FnOnce(&mpsc::Sender<Event>) -> Event + Send + 'static) {
        let Some(tx) = self.tx.clone() else { return };
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let event = f(&tx);
            let _ = tx.send(event);
            ctx.request_repaint();
        });
    }
    fn switch(&mut self, ctx: &Context, index: usize) {
        if self.loading || index >= self.files.len() {
            return;
        }
        self.remember();
        self.load(ctx, index);
    }
    fn load(&mut self, ctx: &Context, index: usize) {
        let Some(path) = self.files.get(index).cloned() else {
            return;
        };
        if self.loading {
            return;
        }
        self.inspect = false;
        self.pending_export = None;
        self.index = index;
        self.generation += 1;
        let id = self.generation;
        self.loading = true;
        self.photo = None;
        self.drag = None;
        self.requested = None;
        self.stats = Stats::default();
        self.before = None;
        self.after = None;
        self.thumbs.clear();
        self.undo.clear();
        self.redo.clear();
        self.recall();
        self.dirty(ctx);
        self.faces.clear();
        self.face_crop = None;
        self.strip.scroll = true;
        self.zoom = 0.;
        self.pan = Vec2::ZERO;
        self.info.clear();
        self.status = "Opening…".into();
        self.job(ctx, move |_| {
            Event::Loaded(
                id,
                (|| {
                    let (p, label) = io::open(&path)?;
                    let info = format!("{} × {}    ·    {label}", p.width(), p.height());
                    let stats = analyze(&p);
                    let preview = io::small(&p, 1280);
                    let thumb = io::small(&preview, 96);
                    Ok((Arc::new(preview), Arc::new(thumb), stats, info))
                })(),
            )
        })
    }
    fn invalidate(&mut self) {
        if self.loading {
            return;
        }
        self.generation += 1;
        self.requested = Some(Instant::now());
    }
    fn poll(&mut self, ctx: &Context) {
        while let Some(event) = self.rx.as_ref().and_then(|r| r.try_recv().ok()) {
            match event {
                Event::Loaded(id, result) => {
                    self.loading = false;
                    if id == self.generation {
                        match result {
                            Ok((p, thumb, s, info)) => {
                                self.strip.tiles.insert(
                                    self.files[self.index].clone(),
                                    Some(texture(ctx, (*thumb).clone())),
                                );
                                self.thumb_base = thumb;
                                self.photo = Some(p);
                                self.stats = s;
                                self.info = info;
                                self.invalidate()
                            }
                            Err(e) => self.status = format!("{e:#}"),
                        }
                    }
                }
                Event::Failed(id, msg) => {
                    self.busy = false;
                    if id == self.generation {
                        self.pending_export = None;
                        self.status = msg;
                        if self.inspect {
                            self.inspect = false;
                            self.invalidate();
                        }
                        self.zoom = 0.;
                    }
                }
                Event::Tile(path, t) => {
                    self.strip.busy = false;
                    self.strip.tiles.insert(path, t);
                }
                Event::Preview(id, a, b, faces) => {
                    self.busy = false;
                    if self.generation == id {
                        self.preview_generation = Some(id);
                        self.before = Some(a);
                        self.after = Some(b);
                        if let Some(faces) = faces {
                            self.faces = faces;
                            self.face_crop = Some(self.edit.crop.clone());
                        }
                        if !self.exporting && self.status == "Opening…" {
                            self.status.clear()
                        }
                    }
                }
                Event::Thumb(id, t) => {
                    self.busy = false;
                    if self.generation == id {
                        self.thumbs.push(t)
                    }
                }
                Event::Progress(s) => self.status = s,
                Event::Error(s) => self.errors.push(s),
                Event::Done(r) => {
                    self.exporting = false;
                    self.status = r.unwrap_or_else(|e| format!("{e:#}"))
                }
            }
        }
        if self.exporting {
            ctx.request_repaint_after(Duration::from_millis(150))
        }
        if self.busy {
            return;
        }
        let Some(p) = self.photo.clone() else { return };
        let id = self.generation;
        let cc = ctx.clone();
        if let Some(at) = self.requested {
            if at.elapsed().as_millis() < 42 {
                ctx.request_repaint_after(Duration::from_millis(42));
                return;
            }
            self.requested = None;
            self.busy = true;
            let edit = self.stats.resolve(&self.edit).0;
            let detect = self.face_crop.as_ref() != Some(&edit.crop);
            let clip = self.clip;
            let compression = self.compression;
            let inspect = self.inspect;
            let path = self.files[self.index].clone();
            let limit = ctx.input(|i| i.max_texture_side) as u32;
            self.job(ctx, move |_| {
                let src = if inspect {
                    match io::open(&path) {
                        Ok((full, _)) => full,
                        Err(err) => return Event::Failed(id, err.to_string()),
                    }
                } else {
                    (*p).clone()
                };
                let a = edit.crop.apply(src);
                let faces = detect.then(|| faces::detect(&a));
                if a.width().max(a.height()) > limit {
                    return Event::Failed(id, format!("Crop below {limit} px for 100% inspection"));
                }
                let mut b = engine::render(a.clone(), &edit);
                if compression {
                    b = match io::compression_preview(b) {
                        Ok(sim) => sim,
                        Err(err) => return Event::Failed(id, err.to_string()),
                    };
                }
                if clip {
                    for q in b.pixels_mut() {
                        if q.0[..3].iter().any(|a| *a > 0.998) {
                            q.0[..3].copy_from_slice(&[1., 0., 0.])
                        } else if q.0[..3].iter().all(|a| *a < 0.004) {
                            q[2] = 1.
                        }
                    }
                }
                Event::Preview(id, texture(&cc, a), texture(&cc, b), faces)
            })
        } else if let Some(style) = self.lib.get(self.thumbs.len()) {
            let p = self.thumb_base.clone();
            let e = self
                .stats
                .resolve(&Edit {
                    preset: Some(style.clone()),
                    intensity: style.intensity,
                    adaptive: self.edit.adaptive,
                    ..Edit::default()
                })
                .0;
            self.busy = true;
            self.job(ctx, move |_| {
                Event::Thumb(id, texture(&cc, engine::render((*p).clone(), &e)))
            })
        }
    }
    fn export_ready(&self) -> bool {
        !self.exporting
            && !self.loading
            && self.photo.is_some()
            && self.preview_generation == Some(self.generation)
            && self.face_crop.as_ref() == Some(&self.edit.crop)
    }
    // Collect requests during the UI pass. Sliders and text fields later in
    // this same pass must commit before we snapshot any recipe.
    fn request_export(&mut self, mode: ExportMode) {
        if !self.exporting && self.photo.is_some() {
            self.pending_export = Some(mode);
        }
    }

    fn start_export(&mut self, ctx: &Context, mode: ExportMode) -> Result<()> {
        let input = self.files[self.index].clone();
        let e = self.edit.clone();
        let pair = self.studio.pair(self.preview_dims(), &self.faces);
        let o = if self.in_studio && mode == ExportMode::Single {
            self.studio.current(self.preview_dims(), &self.faces)
        } else {
            self.output.clone()
        };
        let studio = self.in_studio;
        if mode == ExportMode::Single {
            o.validate()?;
        }
        let columns = self.columns;
        let files = if mode == ExportMode::Batch {
            self.selected_recipes()
        } else {
            Vec::new()
        };
        anyhow::ensure!(
            mode != ExportMode::Batch || !files.is_empty(),
            "Select photos to export"
        );
        let dialog = FileDialog::new();
        let Some(dest) = (match mode {
            ExportMode::Batch | ExportMode::Pair => dialog.pick_folder(),
            ExportMode::Sheet => dialog.set_file_name("comparison.jpg").save_file(),
            _ => dialog
                .set_file_name(o.name(&input, self.index)?)
                .save_file(),
        }) else {
            return Ok(());
        };
        self.errors.clear();
        self.cancel = Arc::default();
        let stop = self.cancel.clone();
        self.exporting = true;
        self.batch = mode == ExportMode::Batch;
        self.status = "Exporting…".into();
        self.job(ctx, move |tx| {
            Event::Done((|| {
                if mode == ExportMode::Pair {
                    return export_pair(&input, &dest, &e, &pair);
                }
                if mode == ExportMode::Batch {
                    let mut done = 0;
                    for (i, (file, recipe)) in files.iter().enumerate() {
                        if stop.load(Ordering::Relaxed) {
                            break;
                        }
                        let _ = tx.send(Event::Progress(format!(
                            "{}/{}  {}",
                            i + 1,
                            files.len(),
                            file.display()
                        )));
                        match recipe.save(file, &dest, i, studio) {
                            Ok(()) => done += 1,
                            Err(err) => {
                                let _ =
                                    tx.send(Event::Error(format!("{} · {err:#}", file.display())));
                            }
                        }
                    }
                    return Ok(format!("Saved {done} of {}", files.len()));
                }
                if mode == ExportMode::Sheet {
                    let mut edit = e;
                    if edit.preset.is_none() {
                        edit.intensity = 100.
                    }
                    io::save(
                        &dest,
                        sheet(io::open(&input)?.0, &builtins()?, &edit, columns)?,
                        o.quality,
                    )?
                } else {
                    export(&input, &dest, &e, &o)?
                }
                Ok(format!("Saved {}", dest.display()))
            })())
        });
        Ok(())
    }
    fn open_files(&mut self, ctx: &Context, from_folder: bool) -> Result<()> {
        let dialog = FileDialog::new();
        let files = if from_folder {
            dialog.pick_folder().map(|p| folder(&p)).transpose()?
        } else {
            dialog.pick_files()
        };
        if let Some(files) = files {
            self.open_selection(ctx, files);
        }
        Ok(())
    }
    fn open_selection(&mut self, ctx: &Context, files: Vec<PathBuf>) {
        if files.is_empty() {
            return;
        }
        self.remember();
        self.files = files;
        self.strip.tiles.clear();
        self.checked = (0..self.files.len()).collect();
        self.load(ctx, 0);
    }
    fn handle_drop(&mut self, ctx: &Context) {
        let dropped = ctx.input_mut(|i| std::mem::take(&mut i.raw.dropped_files));
        if !dropped.is_empty() {
            for path in dropped.into_iter().filter_map(|file| file.path) {
                if path.is_dir() {
                    match folder(&path) {
                        Ok(files) => self.pending_drop.extend(files),
                        Err(err) => self.status = err.to_string(),
                    }
                } else if is_photo_file(&path) {
                    self.pending_drop.push(path);
                } else {
                    self.status = "Drop JPEG, PNG, WebP or TIFF files".into();
                }
            }
        }
        if !self.loading && !self.pending_drop.is_empty() {
            self.remember();
            let mut indices = self
                .files
                .iter()
                .cloned()
                .enumerate()
                .map(|(i, p)| (p, i))
                .collect::<std::collections::HashMap<_, _>>();
            let mut first = None;
            for path in self.pending_drop.drain(..) {
                let index = *indices.entry(path.clone()).or_insert_with(|| {
                    self.files.push(path);
                    self.files.len() - 1
                });
                self.checked.insert(index);
                first.get_or_insert(index);
            }
            if let Some(i) = first {
                self.load(ctx, i);
            }
        }
        if ctx.input(|i| !i.raw.hovered_files.is_empty()) {
            let painter = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::new("photo_drop")));
            let rect = ctx.screen_rect();
            painter.rect_filled(rect, 0., Color32::from_black_alpha(185));
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                "Drop photos or folders to add",
                FontId::proportional(26.),
                ACCENT,
            );
        }
    }
    fn toolbar(&mut self, ctx: &Context, ui: &mut Ui) -> Result<()> {
        let key = |k| !ctx.wants_keyboard_input() && ctx.input(|i| i.key_pressed(k));
        let ctrl = |k| key(k) && ctx.input(|i| i.modifiers.command);
        let shift = ctx.input(|i| i.modifiers.shift);
        ui.horizontal(|ui| -> Result<()> {
            ui.label(RichText::new("NOIR").size(21.).strong().color(ACCENT));
            ui.separator();
            if ui
                .add_enabled(!self.loading, Button::new("Open…"))
                .clicked()
                || (!self.loading && ctrl(Key::O))
            {
                self.open_files(ctx, false)?;
            }
            if ui
                .add_enabled(!self.loading, Button::new("Folder"))
                .clicked()
            {
                self.open_files(ctx, true)?;
            }
            if !self.loading {
                if key(Key::ArrowLeft) && self.index > 0 {
                    self.switch(ctx, self.index - 1)
                }
                if key(Key::ArrowRight) {
                    self.switch(ctx, self.index + 1)
                }
            }
            ui.separator();
            if ui.selectable_label(!self.hide_looks, "Looks").clicked() {
                self.hide_looks = !self.hide_looks;
            }
            if (ui
                .add_enabled(!self.undo.is_empty(), Button::new("Undo"))
                .clicked()
                || ctrl(Key::Z) && !shift)
                && let Some(e) = self.undo.pop()
            {
                self.redo.push(std::mem::replace(&mut self.edit, e));
                self.invalidate()
            }
            if (ui
                .add_enabled(!self.redo.is_empty(), Button::new("Redo"))
                .clicked()
                || ctrl(Key::Z) && shift)
                && let Some(e) = self.redo.pop()
            {
                self.undo.push(std::mem::replace(&mut self.edit, e));
                self.invalidate()
            }
            ui.toggle_value(&mut self.split, "Compare");
            if !self.in_studio && (ui.button("Fit").clicked() || key(Key::F)) {
                if self.inspect {
                    self.inspect = false;
                    self.invalidate()
                }
                self.zoom = 0.;
                self.pan = Vec2::ZERO
            }
            if !self.in_studio
                && (ui
                    .button("100%")
                    .on_hover_text("Full resolution · Fit returns to fast preview")
                    .clicked()
                    || key(Key::Num1))
                && self.photo.is_some()
            {
                self.inspect = true;
                self.invalidate();
                self.zoom = 1. / ctx.pixels_per_point()
            }
            if key(Key::R) {
                self.in_studio = false;
                self.crop = !self.crop
            }
            if key(Key::Escape) {
                self.crop = false;
                self.split = false;
                if self.pending_export.take().is_some() {
                    self.status.clear();
                }
                self.cancel.store(true, Ordering::Relaxed)
            }
            ui.menu_button("Settings", |ui| {
                ui.checkbox(&mut self.grid, "Composition grid");
                if ui
                    .checkbox(&mut self.compression, "Instagram compression preview")
                    .changed()
                {
                    self.invalidate();
                }
                if ui.checkbox(&mut self.clip, "Clipping overlay").changed() {
                    self.invalidate()
                }
                ui.add(Slider::new(&mut self.columns, 1..=12).text("Sheet columns"));
                if ui.button("Contact sheet…").clicked() {
                    self.request_export(ExportMode::Sheet);
                }
                if ui.button("Batch selected…").clicked() {
                    self.request_export(ExportMode::Batch);
                }
            });
            if self.exporting && self.batch && ui.button("Stop batch").clicked() {
                self.cancel.store(true, Ordering::Relaxed)
            }
            ui.add_space((ui.available_width() - 96.).max(0.));
            if ui
                .add_enabled(
                    !self.exporting && self.photo.is_some(),
                    Button::new(RichText::new("Export…").color(DARK).strong())
                        .fill(ACCENT)
                        .min_size(vec2(96., 28.)),
                )
                .clicked()
                || ctrl(Key::E)
            {
                self.request_export(ExportMode::Single)
            }
            Ok(())
        })
        .inner
    }
    fn presets(&mut self, ui: &mut Ui) -> Result<()> {
        ui.heading("Looks");
        ui.add(
            TextEdit::singleline(&mut self.search)
                .hint_text("Search name or scene")
                .desired_width(f32::INFINITY),
        );
        let mut cats = vec!["", "Favorites"];
        for p in &self.lib {
            if !cats.contains(&p.category.as_str()) {
                cats.push(&p.category)
            }
        }
        ui.horizontal(|ui| {
            ui.add_sized([55., 20.], Label::new("Category"));
            combo(ui, "category", &mut self.category, &cats);
        });
        ui.horizontal(|ui| {
            ui.add_sized([55., 20.], Label::new("Scene"));
            combo(
                ui,
                "tag",
                &mut self.tag,
                &[
                    "",
                    "portrait",
                    "outdoor",
                    "mountain",
                    "forest",
                    "night",
                    "flash",
                    "street",
                    "indoor",
                    "window-light",
                    "sunset",
                    "fitness",
                    "lifestyle",
                    "architecture",
                    "black-and-white",
                ],
            );
        });
        let rec = self.stats.recommend(&self.lib, &self.tag);
        if self.photo.is_some() {
            ui.small(format!("Suggested for {}", self.stats.scene(&self.tag).1));
        }
        let mut order = (0..self.lib.len()).collect::<Vec<_>>();
        order.sort_by_key(|i| rec.iter().position(|v| v == &self.lib[*i].id).unwrap_or(4));
        let query = self.search.to_lowercase();
        let mut matches = 0;
        for i in order {
            let p = &self.lib[i];
            let fav = self.favorites.contains(&p.id);
            if !(self.category.is_empty()
                || self.category == p.category
                || self.category == "Favorites" && fav)
                || !(p.name.to_lowercase().contains(&query) || p.scenes.contains(&query))
            {
                continue;
            }
            matches += 1;
            ui.horizontal(|ui| -> Result<()> {
                let active = self.edit.preset.as_ref().is_some_and(|s| s.id == p.id);
                let (r, resp) =
                    ui.allocate_exact_size(vec2(ui.available_width() - 40., 52.), Sense::click());
                resp.widget_info(|| {
                    WidgetInfo::selected(WidgetType::SelectableLabel, true, active, &p.name)
                });
                let bg = if active {
                    Color32::from_rgb(73, 55, 42)
                } else if resp.hovered() || resp.has_focus() {
                    Color32::from_gray(50)
                } else {
                    Color32::TRANSPARENT
                };
                ui.painter().rect_filled(r, 5., bg);
                let thumb = Rect::from_min_size(r.min + vec2(4., 4.), vec2(44., 44.));
                ui.painter().rect_filled(thumb, 3., DARK);
                if let Some(tex) = self.thumbs.get(i) {
                    let size = tex.size_vec2();
                    let half = Vec2::splat(size.min_elem() * 0.5) / size;
                    let center = pos2(0.5, 0.5);
                    ui.painter().image(
                        tex.id(),
                        thumb,
                        Rect::from_min_max(center - half, center + half),
                        Color32::WHITE,
                    );
                }
                let paint = ui.painter_at(r);
                let suggested = self.photo.is_some() && rec.contains(&p.id);
                paint.text(
                    r.min + vec2(56., 16.),
                    Align2::LEFT_CENTER,
                    &p.name,
                    FontId::proportional(13.),
                    if active { ACCENT } else { Color32::WHITE },
                );
                paint.text(
                    r.min + vec2(56., 35.),
                    Align2::LEFT_CENTER,
                    if suggested { "Suggested" } else { &p.category },
                    FontId::proportional(11.5),
                    if suggested {
                        ACCENT
                    } else {
                        Color32::from_gray(164)
                    },
                );
                if resp
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_ui(|ui| {
                        ui.set_width(265.);
                        ui.strong(&p.name);
                        guide::show(ui, p);
                    })
                    .clicked()
                {
                    self.edit.preset = Some(p.clone());
                    self.edit.intensity = p.intensity;
                }
                if ui
                    .add_sized(
                        [26., 26.],
                        Button::new(if fav { "★" } else { "☆" }).frame(false),
                    )
                    .on_hover_text("Toggle favorite")
                    .clicked()
                {
                    if fav {
                        self.favorites.remove(&p.id);
                    } else {
                        self.favorites.insert(p.id.clone());
                    }
                    std::fs::create_dir_all(config())?;
                    let mut f = tempfile::NamedTempFile::new_in(config())?;
                    serde_json::to_writer(&mut f, &self.favorites)?;
                    f.persist(config().join("favorites.json"))?;
                }
                Ok(())
            })
            .inner?;
        }
        if matches == 0 {
            ui.label("No looks match. Try another category or search.");
        }
        ui.separator();
        ui.add(TextEdit::singleline(&mut self.custom).hint_text("New preset name"));
        let save = ui.button("Save current look").clicked();
        let duplicate = ui.button("Duplicate selected").clicked();
        if save || duplicate {
            let id = format!(
                "local-{}",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)?
                    .as_millis()
            );
            let mut p = if duplicate {
                self.edit
                    .preset
                    .clone()
                    .context("Select a preset or enter a name")?
            } else {
                Preset {
                    version: 1,
                    id: String::new(),
                    name: self.custom.clone(),
                    category: String::new(),
                    description: "Saved adjustments".into(),
                    scenes: String::new(),
                    adaptive_limit: 0.5,
                    intensity: 100.,
                    settings: self.stats.resolve(&self.edit).0.values(),
                }
            };
            if duplicate {
                p.name.push_str(" copy")
            }
            p.id = id;
            p.category = "Custom".into();
            install(&p)?;
            self.lib.push(p);
            self.custom.clear();
        }
        if ui.button("Import JSON…").clicked()
            && let Some(path) = FileDialog::new().pick_file()
        {
            let p = load_preset(&path)?;
            install(&p)?;
            self.lib.push(p)
        }
        if ui.button("Export preset…").clicked()
            && let Some(p) = &self.edit.preset
            && let Some(path) = FileDialog::new()
                .set_file_name(format!("{}.json", p.id))
                .save_file()
        {
            io::json(&path, p)?
        }
        Ok(())
    }
    fn controls(&mut self, ui: &mut Ui) -> Result<()> {
        let ctx = ui.ctx().clone();
        let ctrl = |k| {
            !ctx.wants_keyboard_input() && ctx.input(|i| i.modifiers.command && i.key_pressed(k))
        };
        ui.horizontal(|ui| {
            ui.heading("Adjustments");
            if ui.button("Reset").clicked() {
                self.edit = Edit::default()
            }
        });
        let (save, restore, copy, paste) = ui
            .horizontal_wrapped(|ui| {
                (
                    ui.button("Save edits").clicked(),
                    ui.button("Restore").clicked(),
                    ui.button("Copy").clicked(),
                    ui.button("Paste").clicked(),
                )
            })
            .inner;
        if (save || ctrl(Key::S))
            && let Some(path) = FileDialog::new().set_file_name("session.json").save_file()
        {
            io::json(&path, &(&self.edit, &self.output))?
        }
        if restore && let Some(path) = FileDialog::new().pick_file() {
            let (e, o): (Edit, Output) = read(&path)?;
            e.validate()?;
            o.validate()?;
            self.edit = e;
            self.output = o
        }
        if copy
            || ctrl(Key::C)
            || (!ctx.wants_keyboard_input()
                && ctx.input(|i| {
                    i.events
                        .iter()
                        .any(|e| matches!(e, eframe::egui::Event::Copy))
                }))
        {
            self.copied = Some(self.edit.clone())
        }
        if (paste
            || ctrl(Key::V)
            || (!ctx.wants_keyboard_input()
                && ctx.input(|i| {
                    i.events
                        .iter()
                        .any(|e| matches!(e, eframe::egui::Event::Paste(_)))
                })))
            && let Some(e) = &self.copied
        {
            self.edit = e.clone()
        }
        ui.separator();
        ui.collapsing("Auto enhance", |ui| {
            if ui.button("Enhance all").clicked() {
                self.edit.auto = 100.
            }
            slider(ui, "Strength", &mut self.edit.auto, 0.0..=100.);
            for (k, x) in &self.stats.auto {
                if ui
                    .button(format!("{}  {:+.2}", k, x))
                    .on_hover_text("Set manual correction")
                    .clicked()
                {
                    self.edit
                        .manual
                        .insert(k.clone(), x * (1. - self.edit.auto / 100.));
                }
            }
        });
        if let Some(p) = &self.edit.preset {
            ui.colored_label(ACCENT, &p.name);
            guide::show(ui, p);
            let amount = p.intensity;
            slider(ui, "Intensity", &mut self.edit.intensity, 0.0..=150.);
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.edit.adaptive, "Adaptive");
                if ui.small_button("Reset look").clicked() {
                    self.edit.intensity = amount
                }
                if ui.small_button("Clear").clicked() {
                    self.edit.preset = None
                }
            });
            for note in self.stats.resolve(&self.edit).1 {
                ui.small(note);
            }
        }
        for &(title, keys) in GROUPS {
            ui.separator();
            CollapsingHeader::new(RichText::new(title).strong())
                .default_open(title == "Light")
                .show(ui, |ui| {
                    if ui.small_button("Reset group").clicked() {
                        for k in keys.split_whitespace() {
                            self.edit.manual.remove(k);
                        }
                    }
                    for k in keys.split_whitespace() {
                        let mut x = self.edit.manual.get(k).copied().unwrap_or_default();
                        slider(ui, k, &mut x, manual_bounds(k));
                        if x == 0. {
                            self.edit.manual.remove(k);
                        } else {
                            self.edit.manual.insert(k.into(), x);
                        }
                    }
                    if title == "Film effects" {
                        ui.add(DragValue::new(&mut self.edit.seed).prefix("Seed "));
                    }
                });
        }
        ui.separator();
        ui.toggle_value(&mut self.crop, "Crop and transform");
        if self.crop {
            let c = &mut self.edit.crop;
            ui.horizontal_wrapped(|ui| {
                if ui.button("Rotate 90°").clicked() {
                    c.turn = (c.turn + 1) % 4
                }
                ui.toggle_value(&mut c.flip_x, "Flip H");
                ui.toggle_value(&mut c.flip_y, "Flip V");
                if ui.button("Reset crop").clicked() {
                    *c = Crop::default()
                }
            });
            ui.horizontal_wrapped(|ui| {
                for (i, &name) in RATIOS.iter().enumerate() {
                    ui.selectable_value(&mut c.ratio, i, name);
                }
            });
            slider(ui, "Straighten", &mut c.angle, -15.0..=15.);
            for (k, x) in ["Left", "Top", "Right", "Bottom"]
                .into_iter()
                .zip(&mut c.inset)
            {
                slider(ui, k, x, 0.0..=49.)
            }
        }
        ui.collapsing("Export settings", |ui| {
            let o = &mut self.output;
            if combo(ui, "profile", &mut o.profile, PROFILES)
                && let Ok(a) = Output::profile(&o.profile)
            {
                *o = a
            }
            ui.horizontal_wrapped(|ui| {
                if ui.button("Output ICC…").clicked()
                    && let Some(path) = FileDialog::new()
                        .add_filter("RGB profile", &["icc", "icm"])
                        .pick_file()
                {
                    o.icc = Some(path)
                }
                if ui.selectable_label(o.icc.is_none(), "sRGB").clicked() {
                    o.icc = None
                }
            });
            if let Some(p) = &o.icc {
                ui.label(p.display().to_string());
            }
            ui.checkbox(&mut o.preserve_exif, "Keep EXIF including GPS");
            if o.profile != "archive" {
                combo(ui, "format", &mut o.format, &["jpg", "png", "webp"]);
            } else {
                ui.label("16-bit PNG");
            }
            if o.profile == "custom" {
                for (k, v) in [
                    ("Width", &mut o.width),
                    ("Height", &mut o.height),
                    ("Long edge", &mut o.long),
                ] {
                    ui.add(DragValue::new(v).prefix(format!("{k} ")).range(0..=32000));
                }
                ui.small("Set both dimensions to zero for long edge.");
            }
            ui.checkbox(&mut o.pad, "Fit with black padding");
            if o.format == "jpg" {
                ui.add(Slider::new(&mut o.quality, 1..=100).text("JPEG quality"));
            }
            slider(ui, "Sharpen", &mut o.sharp, 0.0..=100.);
            ui.label("Filename · {name} and {n}");
            ui.text_edit_singleline(&mut o.template);
        });
        Ok(())
    }
    fn viewport(&mut self, ui: &mut Ui) {
        if self.files.is_empty() {
            ui.add_space((ui.available_height() / 2. - 82.).max(0.));
            ui.vertical_centered(|ui| {
                ui.heading("Drag photos here or choose files");
                ui.label("JPEG, PNG, WebP or TIFF");
                ui.add_space(12.);
                if ui
                    .add(
                        Button::new(RichText::new("Choose photos…").color(DARK).strong())
                            .fill(ACCENT)
                            .min_size(vec2(150., 34.)),
                    )
                    .clicked()
                    && let Err(e) = self.open_files(ui.ctx(), false)
                {
                    self.status = e.to_string();
                }
                if ui
                    .add_sized([150., 30.], Button::new("Open folder…"))
                    .clicked()
                    && let Err(e) = self.open_files(ui.ctx(), true)
                {
                    self.status = e.to_string();
                }
                ui.add_space(10.);
                ui.small("Hover over a look for a preset guide.");
            });
            return;
        }
        let area = ui.max_rect();
        let painter = ui.painter_at(area);
        let Some(t) = &self.after else {
            painter.text(
                area.center(),
                Align2::CENTER_CENTER,
                if self.loading {
                    "Opening…"
                } else {
                    if self.photo.is_some() {
                        "Rendering preview…"
                    } else {
                        "Cannot open image. Select another photo."
                    }
                },
                FontId::proportional(17.),
                Color32::LIGHT_GRAY,
            );
            return;
        };
        if self.in_studio
            || (!self.crop && !self.inspect && self.output.width > 0 && self.output.height > 0)
        {
            self.framed_view(ui, area);
            return;
        }
        let resp = ui.allocate_rect(area, Sense::drag());
        let fit = (area.size() / t.size_vec2()).min_elem();
        let mut scale = if self.zoom == 0. { fit } else { self.zoom };
        let key = |k| !ui.ctx().wants_keyboard_input() && ui.input(|i| i.key_pressed(k));
        let wheel = if resp.hovered() {
            ui.input(|i| i.smooth_scroll_delta.y)
        } else {
            0.
        };
        let factor = if key(Key::Plus) || key(Key::Equals) {
            1.2
        } else if key(Key::Minus) {
            0.83
        } else {
            (wheel * 0.003).exp()
        };
        if factor != 1. {
            scale = (scale * factor).clamp(0.03, 12.);
            self.zoom = scale
        }
        if resp.dragged() {
            if self.split {
                if let Some(p) = resp.interact_pointer_pos() {
                    self.pos = ((p.x - area.left()) / area.width()).clamp(0., 1.);
                }
            } else {
                self.pan += resp.drag_delta()
            }
        }
        let rect = Rect::from_center_size(area.center() + self.pan, t.size_vec2() * scale);
        let uv = Rect::from_min_max(Pos2::ZERO, pos2(1., 1.));
        painter.image(t.id(), rect, uv, Color32::WHITE);
        let hold = !ui.ctx().wants_keyboard_input() && ui.input(|i| i.key_down(Key::Space));
        if (self.split || hold)
            && let Some(a) = &self.before
        {
            let mut clip = area;
            if !hold {
                clip.max.x += area.width() * (self.pos - 1.);
                painter.vline(clip.right(), area.y_range(), Stroke::new(2.0_f32, ACCENT));
            }
            painter
                .with_clip_rect(clip)
                .image(a.id(), rect, uv, Color32::WHITE);
        }
        if self.grid || self.crop {
            studio::grid(&painter, rect);
        }
        if self.output.profile == "profile-photo" {
            painter.circle_stroke(
                rect.center(),
                rect.size().min_elem() / 2.,
                Stroke::new(1.0_f32, ACCENT),
            );
        }
        painter.text(
            area.left_bottom(),
            Align2::LEFT_BOTTOM,
            format!("{:.0}% preview", scale * 100. * ui.ctx().pixels_per_point()),
            FontId::monospace(11.),
            Color32::LIGHT_GRAY,
        );
    }
}
impl eframe::App for App {
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Err(e) = self.flush(&config()) {
            eprintln!("Cannot save project: {e:#}");
        }
    }
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        let previous = (
            self.edit.clone(),
            self.output.clone(),
            self.studio.clone(),
            self.in_studio,
        );
        self.poll(ctx);
        self.handle_drop(ctx);
        TopBottomPanel::top("bar")
            .frame(Frame::side_top_panel(&ctx.style()).inner_margin(Margin::symmetric(12, 9)))
            .show(ctx, |ui| {
                if let Err(e) = self.toolbar(ctx, ui) {
                    self.status = format!("{e:#}")
                }
            });
        TopBottomPanel::bottom("status").show(ctx, |ui| {
            if !self.files.is_empty() {
                ui.add_space(5.);
                if self.files.len() > 1 {
                    self.batch_controls(ui);
                }
                self.filmstrip(ui);
            }
            ui.horizontal_wrapped(|ui| {
                if let Some(p) = self.files.get(self.index) {
                    ui.label(format!("{} / {}", self.index + 1, self.files.len()));
                    ui.add_sized(
                        [160., 18.],
                        Label::new(p.file_name().unwrap_or_default().to_string_lossy()).truncate(),
                    )
                    .on_hover_text(p.display().to_string());
                }
                ui.weak(&self.info);
                if self.compression {
                    ui.colored_label(ACCENT, "Simulated JPEG · preview only");
                }
                if self.busy || self.loading || self.exporting {
                    ui.spinner();
                }
                ui.colored_label(ACCENT, &self.status);
                if let Some(msg) = &self.autosave.error {
                    ui.colored_label(Color32::LIGHT_RED, msg);
                } else if !self.files.is_empty() {
                    ui.small(if self.autosave.pending.is_some() {
                        "Saving…"
                    } else {
                        "Autosaved"
                    });
                }
            });
            if !self.errors.is_empty() {
                ui.collapsing("Batch errors", |ui| {
                    ScrollArea::vertical().max_height(90.).show(ui, |ui| {
                        for msg in &self.errors {
                            ui.label(msg);
                        }
                    });
                });
            }
        });
        let old = self.edit.clone();
        if !self.hide_looks {
            SidePanel::left("presets")
                .default_width(269.)
                .width_range(252.0..=330.)
                .show(ctx, |ui| {
                    ScrollArea::vertical().show(ui, |ui| {
                        if let Err(e) = self.presets(ui) {
                            self.status = format!("{e:#}")
                        }
                    });
                });
        }
        if !self.files.is_empty() {
            SidePanel::right("edit")
                .default_width(318.)
                .width_range(300.0..=410.)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut self.in_studio, false, "Develop");
                        ui.selectable_value(&mut self.in_studio, true, "Instagram Studio");
                    });
                    ui.separator();
                    if self.in_studio && self.inspect {
                        self.inspect = false;
                        self.zoom = 0.;
                        self.invalidate();
                    }
                    ScrollArea::vertical()
                        .id_salt(self.in_studio)
                        .show(ui, |ui| {
                            let result = if self.in_studio {
                                self.studio_controls(ui)
                            } else {
                                self.controls(ui)
                            };
                            if let Err(e) = result {
                                self.status = format!("{e:#}")
                            }
                        });
                });
        }
        if old.adaptive != self.edit.adaptive {
            self.thumbs.clear()
        }
        if old != self.edit {
            self.drag.get_or_insert(old);
            self.redo.clear();
            if !self.loading {
                self.invalidate();
                ctx.request_repaint()
            }
        }
        if !ctx.input(|i| i.pointer.primary_down())
            && let Some(old) = self.drag.take()
        {
            if self.undo.len() >= 200 {
                self.undo.remove(0);
            }
            self.undo.push(old);
        }
        CentralPanel::default()
            .frame(Frame::central_panel(&ctx.style()).fill(DARK))
            .show(ctx, |ui| self.viewport(ui));
        if previous.0 != self.edit
            || previous.1 != self.output
            || previous.2 != self.studio
            || previous.3 != self.in_studio
        {
            self.dirty(ctx);
        }
        if let Some(mode) = self.pending_export {
            if self.export_ready() {
                self.pending_export = None;
                self.status.clear();
                if let Err(err) = self.start_export(ctx, mode) {
                    self.status = err.to_string();
                }
            } else if self.requested.is_some() || self.busy {
                self.status = "Finishing preview…".into();
            } else {
                self.pending_export = None;
                self.status = "Preview unavailable. Choose Fit and retry.".into();
            }
        }
        self.save_if_due(ctx);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preview_worker_and_export() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("input.png");
        let source = io::Photo::from_fn(160, 90, |x, y| {
            image::Rgba([x as f32 / 160., y as f32 / 90., 0.4, 1.])
        });
        io::save(&file, source, 95)?;
        let ctx = Context::default();
        let (tx, rx) = mpsc::channel();
        let mut app = App {
            tx: Some(tx),
            rx: Some(rx),
            lib: builtins()?,
            ..Default::default()
        };
        ctx.input_mut(|i| {
            i.raw.dropped_files.push(DroppedFile {
                path: Some(file.clone()),
                ..Default::default()
            })
        });
        app.handle_drop(&ctx);
        assert_eq!(app.files.as_slice(), std::slice::from_ref(&file));
        assert!(app.checked.contains(&0));
        let wait = |app: &mut App| {
            let start = Instant::now();
            while app.after.is_none() || app.busy || app.requested.is_some() {
                app.poll(&ctx);
                assert!(start.elapsed() < Duration::from_secs(10), "{}", app.status);
                std::thread::sleep(Duration::from_millis(4));
            }
        };
        wait(&mut app);
        assert_eq!(app.thumbs.len(), 21);
        app.edit = Edit {
            preset: Some(app.lib[0].clone()),
            intensity: 73.,
            adaptive: true,
            ..Edit::default()
        };
        app.invalidate();
        app.edit.crop.ratio = 2;
        app.invalidate();
        assert!(!app.export_ready());
        app.request_export(ExportMode::Single);
        assert_eq!(app.pending_export.take(), Some(ExportMode::Single));
        wait(&mut app);
        assert!(app.export_ready());
        assert_eq!(app.after.as_ref().unwrap().size(), [90, 90]);
        let dest = dir.path().join("test.png");
        export(&file, &dest, &app.edit, &app.output)?;
        let result = io::open(&dest)?.0;
        let preview = engine::render(
            app.edit.crop.apply((**app.photo.as_ref().unwrap()).clone()),
            &app.stats.resolve(&app.edit).0,
        );
        assert!(
            preview
                .iter()
                .zip(result.iter())
                .all(|(a, b)| (a - b).abs() < 0.001)
        );
        Ok(())
    }

    #[test]
    fn drops_append_and_queue_while_loading() -> Result<()> {
        let dir = tempfile::tempdir()?;
        for name in ["a.png", "b.png", "c.png"] {
            image::RgbImage::new(8, 8).save(dir.path().join(name))?;
        }
        let ctx = Context::default();
        let mut app = App::default();
        let drop_path = |app: &mut App, p: PathBuf| {
            ctx.input_mut(|i| {
                i.raw.dropped_files.push(DroppedFile {
                    path: Some(p),
                    ..Default::default()
                })
            });
            app.handle_drop(&ctx);
        };
        drop_path(&mut app, dir.path().join("a.png"));
        assert!(app.loading);
        app.edit.auto = 40.;
        drop_path(&mut app, dir.path().join("b.png"));
        drop_path(&mut app, dir.path().to_owned());
        assert_eq!(app.files.len(), 1);
        app.loading = false;
        app.handle_drop(&ctx);
        assert_eq!(app.files.len(), 3);
        assert_eq!(app.index, 1);
        assert_eq!(app.checked.len(), 3);
        app.index = 0;
        app.recall();
        assert_eq!(app.edit.auto, 40.);
        Ok(())
    }
}
