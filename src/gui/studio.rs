use super::*;
use crate::faces::Face;
use serde::{Deserialize, Serialize};

const PROFILES: [(&str, &str); 5] = [
    ("instagram-tall", "Tall post     3:4"),
    ("instagram-portrait", "Portrait      4:5"),
    ("instagram-square", "Square       1:1"),
    ("story", "Story           9:16"),
    ("reel-cover", "Reel cover  9:16"),
];

#[derive(Default, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct LayoutChoice {
    manual: Option<Framing>,
    fit: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Studio {
    selected: usize,
    post: usize,
    layouts: [LayoutChoice; 5],
    phone: bool,
    safe: bool,
    quality: u8,
    #[serde(default)]
    png: bool,
}

impl Default for Studio {
    fn default() -> Self {
        Self {
            selected: 0,
            post: 0,
            layouts: Default::default(),
            phone: true,
            safe: true,
            quality: 96,
            png: true,
        }
    }
}

impl Studio {
    pub(super) fn copy_format(&mut self, other: &Self) {
        self.selected = other.selected;
        self.post = other.post;
        self.png = other.png;
        self.quality = other.quality;
    }
    pub(super) fn validate(&self) -> Result<()> {
        anyhow::ensure!(
            self.selected < 5 && self.post < 3 && (1..=100).contains(&self.quality),
            "Invalid studio profile"
        );
        for i in 0..5 {
            self.output(i, (1, 1), &[]).validate()?;
        }
        Ok(())
    }

    fn output(&self, i: usize, dims: (u32, u32), faces: &[Face]) -> Output {
        let mut out = Output::profile(PROFILES[i].0).unwrap();
        out.template = format!("{{name}}-{}", out.profile);
        out.quality = self.quality;
        if self.png {
            out.format = "png".into();
        }
        let layout = self.layouts[i];
        out.pad = layout.fit;
        if let Some(frame) = layout.manual {
            out.framing = frame;
        } else if !faces.is_empty() {
            let [_, _, a, b] = out.framing.window(dims, (out.width, out.height));
            for (axis, (length, span)) in [(dims.0, a), (dims.1, b)].into_iter().enumerate() {
                if span == length {
                    continue;
                }
                let left = (faces.iter().map(|f| f.min[axis]).fold(1., f32::min) * length as f32)
                    .floor() as u32;
                let right = (faces.iter().map(|f| f.max[axis]).fold(0., f32::max) * length as f32)
                    .ceil() as u32;
                let travel = length - span;
                let min = right.saturating_sub(span);
                let max = left.min(travel);
                if min > max {
                    out.pad = true;
                } else {
                    let start = (travel / 2).clamp(min, max);
                    out.framing.position[axis] = ((start as f32 + 0.25) / travel as f32).min(1.);
                }
            }
        }
        out
    }

    pub(super) fn current(&self, dims: (u32, u32), faces: &[Face]) -> Output {
        self.output(self.selected, dims, faces)
    }

    pub(super) fn pair(&self, dims: (u32, u32), faces: &[Face]) -> [Output; 2] {
        [
            self.output(self.post, dims, faces),
            self.output(3, dims, faces),
        ]
    }
}

impl App {
    pub(super) fn preview_dims(&self) -> (u32, u32) {
        self.after
            .as_ref()
            .map(|t| (t.size()[0] as u32, t.size()[1] as u32))
            .unwrap_or((1, 1))
    }

    pub(super) fn studio_controls(&mut self, ui: &mut Ui) -> Result<()> {
        let dims = self.preview_dims();
        let ready = !self.exporting && self.photo.is_some();
        let studio = &mut self.studio;
        ui.heading("Format");
        ui.add_space(3.);
        let width = ui.available_width();
        for (i, &(profile, label)) in PROFILES.iter().enumerate() {
            let o = Output::profile(profile)?;
            let (r, response) = ui.allocate_exact_size(vec2(width, 34.), Sense::click());
            let response = response.on_hover_cursor(CursorIcon::PointingHand);
            if response.clicked() {
                studio.selected = i;
                if i < 3 {
                    studio.post = i
                }
            }
            let active = studio.selected == i;
            let color = if active { ACCENT } else { Color32::LIGHT_GRAY };
            if active || response.hovered() || response.has_focus() {
                ui.painter().rect_filled(
                    r,
                    5.,
                    if active {
                        Color32::from_rgb(73, 55, 42)
                    } else {
                        Color32::from_gray(52)
                    },
                );
            }
            let icon = Rect::from_center_size(
                r.left_center() + vec2(17., 0.),
                vec2(18. * o.width as f32 / o.height as f32, 18.),
            );
            ui.painter()
                .rect_stroke(icon, 2., Stroke::new(1.4_f32, color), StrokeKind::Inside);
            ui.painter().text(
                r.left_center() + vec2(36., 0.),
                Align2::LEFT_CENTER,
                label,
                FontId::proportional(14.),
                color,
            );
            ui.painter().text(
                r.right_center() - vec2(8., 0.),
                Align2::RIGHT_CENTER,
                format!("{} × {}", o.width, o.height),
                FontId::proportional(12.),
                color,
            );
            response.widget_info(|| {
                WidgetInfo::selected(WidgetType::SelectableLabel, true, active, label)
            });
        }
        ui.separator();
        let out = studio.current(dims, &self.faces);
        let layout = &mut studio.layouts[studio.selected];
        ui.strong("Framing");
        ui.horizontal(|ui| {
            if ui
                .selectable_label(!layout.fit && layout.manual.is_none(), "Auto")
                .on_hover_text("Keep detected faces inside the frame")
                .clicked()
            {
                *layout = LayoutChoice::default()
            }
            if ui
                .selectable_label(!layout.fit && layout.manual.is_some(), "Fill")
                .on_hover_text("Center and crop to fill")
                .clicked()
            {
                *layout = LayoutChoice {
                    manual: Some(Framing::default()),
                    fit: false,
                }
            }
            if ui
                .selectable_label(layout.fit, "Fit")
                .on_hover_text("Keep the full photo with black borders")
                .clicked()
            {
                layout.fit = true;
            }
        });
        let mut frame = out.framing;
        if ui
            .add_enabled(
                !out.pad,
                Slider::new(&mut frame.zoom, 1.0..=5.)
                    .text("Zoom")
                    .fixed_decimals(2),
            )
            .changed()
        {
            layout.manual = Some(frame)
        }
        if out.pad && !layout.fit {
            ui.small("Auto fit keeps all detected faces in view.");
        } else if !out.pad {
            ui.small("Drag the photo to reframe. Scroll to zoom.");
        }
        if self.after.is_some() {
            let uv = source_uv(dims, &out);
            let clipped = !out.pad
                && self
                    .faces
                    .iter()
                    .any(|f| !uv.contains(f.min.into()) || !uv.contains(f.max.into()));
            if clipped {
                ui.colored_label(ACCENT, "Face near crop edge · choose Auto or Fit");
            } else if self.faces.is_empty() {
                ui.small("No faces detected. Check the crop.");
            } else {
                ui.small(format!("Faces in frame · {}", self.faces.len()));
            }
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.checkbox(&mut studio.phone, "Phone preview");
            ui.checkbox(&mut studio.safe, "Safe area")
                .on_hover_text("Approximate text and subject margins. Guides stay out of exports.");
        });
        ui.horizontal(|ui| {
            ui.selectable_value(&mut studio.png, true, "PNG · 16-bit");
            ui.selectable_value(&mut studio.png, false, "JPEG");
        });
        if !studio.png {
            ui.add(Slider::new(&mut studio.quality, 1..=100).text("JPEG quality"));
        }
        let post = ["3:4", "4:5", "1:1"][studio.post];
        let format = if studio.png { "PNG" } else { "JPEG" };
        ui.small(format!("Post {post}  +  Story 9:16   ·   {format} / sRGB"));
        if ui
            .checkbox(&mut self.compression, "Instagram compression preview")
            .on_hover_text("Approximate JPEG at quality 78 on preview pixels only. Never saved.")
            .changed()
        {
            self.invalidate();
        }
        if ui
            .add_enabled(
                ready,
                Button::new("Export post + story…").min_size(vec2(width, 34.)),
            )
            .clicked()
        {
            self.request_export(ExportMode::Pair)
        }
        Ok(())
    }

    pub(super) fn framed_view(&mut self, ui: &mut Ui, area: Rect) {
        let dims = self.preview_dims();
        let studio = &mut self.studio;
        let phone = self.in_studio && studio.phone;
        let mut out = if self.in_studio {
            studio.current(dims, &self.faces)
        } else {
            self.output.clone()
        };
        let post = studio.selected < 3;
        let canvas = area.shrink(12.);
        let size = vec2(out.width as f32, out.height as f32);
        let extra = if phone && post { 0.26 } else { 0. };
        let aspect = size.y / size.x;
        let w = canvas
            .width()
            .min(canvas.height() / (aspect + extra))
            .min(if phone { 390. } else { f32::INFINITY })
            .max(1.);
        let rect = Rect::from_center_size(area.center(), vec2(w, w * aspect));
        let resp = ui.allocate_rect(rect, Sense::drag());
        if self.in_studio && !self.split && !out.pad {
            let resp = resp.on_hover_cursor(CursorIcon::Grab);
            let wheel = if resp.hovered() {
                ui.input(|i| i.smooth_scroll_delta.y)
            } else {
                0.
            };
            if resp.dragged() || wheel != 0. {
                let span = source_uv(dims, &out).size();
                let delta = resp.drag_delta() / rect.size();
                for i in 0..2 {
                    if span[i] < 1. {
                        out.framing.position[i] = (out.framing.position[i]
                            - delta[i] * span[i] / (1. - span[i]))
                            .clamp(0., 1.);
                    }
                }
                out.framing.zoom = (out.framing.zoom * (wheel * 0.003).exp()).clamp(1., 5.);
                studio.layouts[studio.selected].manual = Some(out.framing);
            }
        } else if self.split
            && resp.dragged()
            && let Some(p) = resp.interact_pointer_pos()
        {
            self.pos = ((p.x - rect.left()) / w).clamp(0., 1.);
        }
        let painter = ui.painter_at(area);
        if phone {
            let shell = rect.expand2(vec2(6., 6. + w * extra * 0.5));
            painter.rect_filled(shell, 10., Color32::from_gray(10));
            painter.rect_stroke(
                shell,
                10.,
                Stroke::new(1_f32, Color32::from_gray(66)),
                StrokeKind::Inside,
            );
        }
        painter.rect_filled(rect, 0., Color32::BLACK);
        let uv = source_uv(dims, &out);
        let image_rect = if out.pad {
            let native = vec2(dims.0 as f32, dims.1 as f32);
            Rect::from_center_size(rect.center(), native * (rect.size() / native).min_elem())
        } else {
            rect
        };
        let t = self.after.as_ref().unwrap();
        painter.image(t.id(), image_rect, uv, Color32::WHITE);
        let hold = !ui.ctx().wants_keyboard_input() && ui.input(|i| i.key_down(Key::Space));
        if (self.split || hold)
            && let Some(before) = &self.before
        {
            let mut clip = rect;
            if !hold {
                clip.max.x = rect.left() + self.pos * w;
            }
            painter
                .with_clip_rect(clip)
                .image(before.id(), image_rect, uv, Color32::WHITE);
            if !hold {
                painter.vline(clip.right(), rect.y_range(), Stroke::new(2_f32, ACCENT));
            }
        }
        if self.grid {
            grid(&painter, rect);
        }
        if out.profile == "profile-photo" {
            painter.circle_stroke(rect.center(), w * 0.5, Stroke::new(1_f32, ACCENT));
        }
        if phone {
            chrome(&painter, rect, studio.selected);
        }
        if self.in_studio && studio.safe {
            let (left, top, right, bottom) = match studio.selected {
                3 => (0.06, 0.14, 0.06, 0.18),
                4 => (0.06, 0.14, 0.17, 0.23),
                _ => (0.06, 0.06, 0.06, 0.06),
            };
            let safe = Rect::from_min_max(
                rect.min + rect.size() * vec2(left, top),
                rect.max - rect.size() * vec2(right, bottom),
            );
            painter.rect_stroke(
                safe,
                0.,
                Stroke::new(2_f32, Color32::from_black_alpha(95)),
                StrokeKind::Outside,
            );
            painter.rect_stroke(
                safe,
                0.,
                Stroke::new(1_f32, Color32::from_white_alpha(200)),
                StrokeKind::Inside,
            );
        }
    }
}

pub(super) fn grid(p: &Painter, r: Rect) {
    for f in [1. / 3., 2. / 3.] {
        let stroke = Stroke::new(1_f32, Color32::from_white_alpha(120));
        p.vline(r.left() + r.width() * f, r.y_range(), stroke);
        p.hline(r.x_range(), r.top() + r.height() * f, stroke);
    }
}

fn source_uv((w, h): (u32, u32), o: &Output) -> Rect {
    if o.pad {
        return Rect::from_min_max(Pos2::ZERO, pos2(1., 1.));
    }
    let [x, y, a, b] = o.framing.window((w, h), (o.width, o.height));
    Rect::from_min_max(
        pos2(x as f32 / w as f32, y as f32 / h as f32),
        pos2((x + a) as f32 / w as f32, (y + b) as f32 / h as f32),
    )
}

// Decorative preview only. Nothing here is drawn into the exported pixels.
fn chrome(p: &Painter, r: Rect, i: usize) {
    let w = r.width();
    let at = |x: f32, y: f32| r.min + vec2(x * w, y * w);
    let ink = Color32::WHITE;
    let stroke = Stroke::new(1.5_f32, ink);
    let bottom = r.height() / w;
    let y = if i < 3 { -0.064 } else { 0.1 };
    if i >= 3 {
        p.rect_filled(
            Rect::from_min_size(r.min, vec2(w, w * 0.17)),
            0.,
            Color32::from_black_alpha(82),
        );
        p.hline(at(0.03, 0.).x..=at(0.97, 0.).x, at(0., 0.025).y, stroke);
    }
    p.circle_stroke(at(0.065, y), 0.041 * w, Stroke::new(1.5_f32, ACCENT));
    p.text(
        at(0.065, y),
        Align2::CENTER_CENTER,
        "N",
        FontId::proportional(w * 0.04),
        ink,
    );
    p.text(
        at(0.14, y),
        Align2::LEFT_CENTER,
        "noir",
        FontId::proportional(w * 0.044),
        ink,
    );
    for f in [0.90, 0.92, 0.94] {
        p.circle_filled(at(f, y), 1.6, ink);
    }
    let y = if i < 3 { bottom + 0.065 } else { bottom - 0.09 };
    if i >= 3 {
        p.rect_filled(
            Rect::from_min_max(at(0., bottom - 0.17), r.max),
            0.,
            Color32::from_black_alpha(90),
        );
        p.rect_stroke(
            Rect::from_min_max(at(0.04, y - 0.052), at(0.81, y + 0.052)),
            16.,
            stroke,
            StrokeKind::Inside,
        );
        p.text(
            at(0.09, y),
            Align2::LEFT_CENTER,
            if i == 3 {
                "Send message"
            } else {
                "Add a comment…"
            },
            FontId::proportional(w * 0.038),
            ink,
        );
    } else {
        p.circle_stroke(at(0.16, y), 0.026 * w, stroke);
        p.add(Shape::line(
            vec![
                at(0.23, y - 0.023),
                at(0.29, y - 0.023),
                at(0.255, y + 0.03),
                at(0.25, y),
                at(0.23, y - 0.023),
            ],
            stroke,
        ));
        p.add(Shape::line(
            vec![
                at(0.90, y + 0.03),
                at(0.90, y - 0.03),
                at(0.95, y - 0.03),
                at(0.95, y + 0.03),
                at(0.925, y + 0.01),
                at(0.90, y + 0.03),
            ],
            stroke,
        ));
    }
    p.text(
        at(if i < 3 { 0.065 } else { 0.91 }, y),
        Align2::CENTER_CENTER,
        "♡",
        FontId::proportional(w * 0.072),
        ink,
    );
    if i == 4 {
        for j in 0..3 {
            p.circle_stroke(at(0.91, bottom - 0.3 - j as f32 * 0.15), 0.033 * w, stroke);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn auto_frame_and_group_fit() {
        let studio = Studio::default();
        let face = Face {
            min: [0.83, 0.12],
            max: [0.978, 0.4],
        };
        let dims = (1279, 729);
        for i in 0..5 {
            let single = studio.output(i, dims, &[face]);
            let uv = source_uv(dims, &single);
            assert!(!single.pad && uv.contains(face.min.into()) && uv.contains(face.max.into()));
            let group = studio.output(
                i,
                dims,
                &[
                    face,
                    Face {
                        min: [0., 0.],
                        max: [0.2, 0.3],
                    },
                ],
            );
            assert!(group.pad);
        }
    }

    #[test]
    fn independent_frames_and_preview() -> Result<()> {
        let mut studio = Studio {
            post: 1,
            selected: 4,
            ..Default::default()
        };
        studio.layouts[1].manual = Some(Framing {
            position: [0., 1.],
            zoom: 2.,
        });
        studio.layouts[3].manual = Some(Framing {
            position: [1., 0.],
            zoom: 1.,
        });
        let restored: Studio = serde_json::from_slice(&serde_json::to_vec(&studio)?)?;
        restored.validate()?;
        let dims = (800, 400);
        let [post, story] = restored.pair(dims, &[]);
        assert_eq!(post.profile, "instagram-portrait");
        assert_eq!(story.profile, "story");
        let p = source_uv(dims, &post);
        let s = source_uv(dims, &story);
        assert_eq!(p.min, pos2(0., 0.5));
        assert_eq!(s.max, pos2(1., 1.));
        assert_eq!(
            post.framing.window(dims, (post.width, post.height)),
            [0, 200, 160, 200]
        );
        assert_eq!(
            story.framing.window(dims, (story.width, story.height)),
            [575, 0, 225, 400]
        );
        Ok(())
    }

    #[test]
    fn paired_export_preserves_original_and_existing_files() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let dir = tmp.path();
        let input = dir.join("portrait.png");
        let source =
            io::Photo::from_fn(160, 80, |x, _| image::Rgba([x as f32 / 160., 0.3, 0.5, 1.]));
        io::save(&input, source, 95)?;
        let original = std::fs::read(&input)?;
        let mut pair = Studio::default().pair((160, 80), &[]);
        pair[0].framing.position[0] = 0.;
        pair[1].framing.position[0] = 1.;
        let post = dir.join("portrait-instagram-tall.png");
        let story = dir.join("portrait-story.png");
        export_pair(&input, dir, &Edit::default(), &pair)?;
        assert_eq!(image::image_dimensions(&post)?, (1080, 1440));
        assert_eq!(image::image_dimensions(&story)?, (1080, 1920));
        assert!(image::open(&post)?.to_rgb8().get_pixel(540, 720)[0] < 90);
        assert!(image::open(&story)?.to_rgb8().get_pixel(540, 960)[0] > 160);
        assert_eq!(std::fs::read(&input)?, original);
        std::fs::remove_file(&post)?;
        assert!(export_pair(&input, dir, &Edit::default(), &pair).is_err());
        assert!(!post.exists());
        Ok(())
    }

    #[test]
    fn legacy_jpeg_and_new_png_projects() -> Result<()> {
        let studio = Studio::default();
        assert_eq!(studio.current((10, 20), &[]).format, "png");
        let mut old = serde_json::to_value(studio)?;
        old.as_object_mut().unwrap().remove("png");
        let restored: Studio = serde_json::from_value(old)?;
        assert!(
            restored
                .pair((10, 20), &[])
                .iter()
                .all(|o| o.format == "jpg")
        );
        Ok(())
    }
}
