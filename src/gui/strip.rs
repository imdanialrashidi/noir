use super::*;
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Strip {
    pub tiles: HashMap<PathBuf, Option<TextureHandle>>,
    pub busy: bool,
    pub scroll: bool,
}

impl App {
    pub(super) fn batch_controls(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("{} selected", self.checked.len()));
            if ui.small_button("All").clicked() {
                self.checked = (0..self.files.len()).collect();
                self.dirty(&ctx);
            }
            if ui.small_button("None").clicked() {
                self.checked.clear();
                self.dirty(&ctx);
            }
            let enabled = !self.loading && self.photo.is_some() && !self.checked.is_empty();
            if ui
                .add_enabled(enabled, Button::new("Apply edits to selected"))
                .on_hover_text("Replace edits on checked photos, keeping their own crops")
                .clicked()
            {
                self.sync_selected(&ctx, false);
            }
            if ui
                .add_enabled(enabled, Button::new("Copy output settings"))
                .on_hover_text("Copy export settings and Studio format, keeping Studio framing")
                .clicked()
            {
                self.sync_selected(&ctx, true);
            }
            if ui
                .add_enabled(enabled && !self.exporting, Button::new("Export selected…"))
                .on_hover_text("Use each photo’s edits and current mode")
                .clicked()
            {
                self.request_export(ExportMode::Batch);
            }
        });
    }

    pub(super) fn filmstrip(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let mut next = None;
        let mut visible = Vec::new();
        ScrollArea::horizontal().id_salt("photos").show(ui, |ui| {
            ui.horizontal(|ui| {
                for i in 0..self.files.len() {
                    let path = &self.files[i];
                    let (tile, resp) = ui.allocate_exact_size(vec2(82., 60.), Sense::click());
                    if self.index == i && self.strip.scroll {
                        resp.scroll_to_me(Some(Align::Center));
                        self.strip.scroll = false;
                    }
                    if !ui.is_rect_visible(tile) {
                        continue;
                    }
                    visible.push(path.clone());
                    let name = path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned();
                    resp.widget_info(|| {
                        WidgetInfo::selected(
                            WidgetType::SelectableLabel,
                            true,
                            self.index == i,
                            &*name,
                        )
                    });
                    let p = ui.painter();
                    p.rect_filled(tile, 4., DARK);
                    match self.strip.tiles.get(path) {
                        Some(Some(t)) => {
                            let size = t.size_vec2();
                            let r = Rect::from_center_size(
                                tile.center(),
                                size * ((tile.size() - vec2(6., 6.)) / size).min_elem(),
                            );
                            p.image(
                                t.id(),
                                r,
                                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                                Color32::WHITE,
                            );
                        }
                        value => {
                            p.text(
                                tile.center(),
                                Align2::CENTER_CENTER,
                                if value.is_some() {
                                    "Unavailable".to_string()
                                } else {
                                    (i + 1).to_string()
                                },
                                FontId::proportional(11.),
                                Color32::LIGHT_GRAY,
                            );
                            if value.is_none() && next.is_none() {
                                next = Some(path.clone());
                            }
                        }
                    }
                    if self.index == i || resp.hovered() || resp.has_focus() {
                        p.rect_stroke(
                            tile,
                            4.,
                            Stroke::new(
                                2_f32,
                                if self.index == i {
                                    ACCENT
                                } else {
                                    Color32::GRAY
                                },
                            ),
                            StrokeKind::Inside,
                        );
                    }
                    if self.has_edits(i) {
                        let marker = tile.right_top() + vec2(-10., 10.);
                        p.circle_filled(marker, 6., DARK);
                        p.circle_filled(marker, 4., ACCENT);
                    }
                    let mut checked = self.checked.contains(&i);
                    let check =
                        Rect::from_min_size(tile.left_bottom() + vec2(3., -21.), vec2(18., 18.));
                    let toggle = ui
                        .new_child(UiBuilder::new().id_salt(("batch", i)).max_rect(check))
                        .put(check, Checkbox::without_text(&mut checked))
                        .on_hover_text("Include in batch");
                    if toggle.changed() {
                        if checked {
                            self.checked.insert(i);
                        } else {
                            self.checked.remove(&i);
                        }
                        self.dirty(&ctx);
                    }
                    if resp
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text(name)
                        .clicked()
                        && !toggle.clicked()
                        && i != self.index
                    {
                        self.switch(&ctx, i);
                    }
                }
            });
        });
        if self.strip.tiles.len() > 96 {
            self.strip.tiles.retain(|p, _| visible.contains(p));
        }
        if !self.strip.busy
            && !self.loading
            && let Some(path) = next
        {
            self.strip.busy = true;
            self.job(ui.ctx(), move |_| {
                let tile = io::open(&path)
                    .ok()
                    .map(|(p, _)| texture(&ctx, io::small(&p, 128)));
                Event::Tile(path, tile)
            });
        }
    }
}
