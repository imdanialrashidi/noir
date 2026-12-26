use super::*;
use serde::{Deserialize, Serialize};
use std::{borrow::Cow, collections::BTreeMap};

#[derive(Default, Serialize, Deserialize, Clone, PartialEq)]
pub(super) struct Recipe {
    edit: Edit,
    output: Output,
    studio: Studio,
}

#[derive(Default, Serialize, Deserialize)]
struct Project<'a> {
    files: Cow<'a, [PathBuf]>,
    index: usize,
    checked: Cow<'a, BTreeSet<usize>>,
    in_studio: bool,
    recipes: Cow<'a, BTreeMap<PathBuf, Recipe>>,
}

#[derive(Default)]
pub(super) struct Autosave {
    recipes: BTreeMap<PathBuf, Recipe>,
    pub(super) pending: Option<Instant>,
    pub(super) error: Option<String>,
}

impl Recipe {
    pub(super) fn save(
        &self,
        file: &std::path::Path,
        dest: &std::path::Path,
        i: usize,
        studio: bool,
    ) -> Result<()> {
        if !studio {
            return export(
                file,
                &dest.join(self.output.name(file, i)?),
                &self.edit,
                &self.output,
            );
        }
        let source = io::open(file)?.0;
        // Match the Studio preview, including its face detection resolution.
        let preview = self.edit.crop.apply(io::small(&source, 1280));
        let out = self
            .studio
            .current(preview.dimensions(), &faces::detect(&preview));
        export_loaded(
            file,
            &dest.join(out.name(file, i)?),
            &self.edit,
            &out,
            source,
        )
    }
}

impl App {
    pub(super) fn has_edits(&self, index: usize) -> bool {
        if index == self.index {
            self.edit != Edit::default()
        } else {
            self.autosave
                .recipes
                .get(&self.files[index])
                .is_some_and(|r| r.edit != Edit::default())
        }
    }
    pub(super) fn selected_recipes(&mut self) -> Vec<(PathBuf, Recipe)> {
        self.remember();
        self.checked
            .iter()
            .filter_map(|&i| self.files.get(i))
            .map(|p| {
                (
                    p.clone(),
                    self.autosave.recipes.get(p).cloned().unwrap_or_default(),
                )
            })
            .collect()
    }

    pub(super) fn sync_selected(&mut self, ctx: &Context, output: bool) {
        let mut count = 0;
        for &i in &self.checked {
            if i == self.index {
                continue;
            }
            let recipe = self
                .autosave
                .recipes
                .entry(self.files[i].clone())
                .or_default();
            if output {
                recipe.output = self.output.clone();
                recipe.studio.copy_format(&self.studio);
            } else {
                let crop = recipe.edit.crop.clone();
                recipe.edit = self.edit.clone();
                recipe.edit.crop = crop;
            }
            count += 1;
        }
        self.status = format!("Updated {count} other photos");
        self.dirty(ctx);
    }

    pub(super) fn remember(&mut self) {
        if let Some(path) = self.files.get(self.index) {
            let recipe = Recipe {
                edit: self.edit.clone(),
                output: self.output.clone(),
                studio: self.studio.clone(),
            };
            if recipe == Recipe::default() {
                self.autosave.recipes.remove(path);
            } else {
                self.autosave.recipes.insert(path.clone(), recipe);
            }
        }
    }

    pub(super) fn recall(&mut self) {
        let recipe = self
            .autosave
            .recipes
            .get(&self.files[self.index])
            .cloned()
            .unwrap_or_default();
        self.edit = recipe.edit;
        self.output = recipe.output;
        self.studio = recipe.studio;
    }

    pub(super) fn dirty(&mut self, ctx: &Context) {
        self.autosave.pending = Some(Instant::now() + Duration::from_millis(600));
        ctx.request_repaint_after(Duration::from_millis(650));
    }

    pub(super) fn restore_project(&mut self, dir: &std::path::Path) -> Result<()> {
        let path = dir.join("project.json");
        if !path.exists() {
            return Ok(());
        }
        let project: Project =
            serde_json::from_reader(std::io::BufReader::new(std::fs::File::open(path)?))?;
        for recipe in project.recipes.values() {
            recipe.edit.validate()?;
            recipe.output.validate()?;
            recipe.studio.validate()?;
        }
        self.autosave.recipes = project.recipes.into_owned();
        if self.files.is_empty() {
            self.files = project.files.into_owned();
            self.checked = project
                .checked
                .into_owned()
                .into_iter()
                .filter(|&i| i < self.files.len())
                .collect();
            self.index = project.index.min(self.files.len().saturating_sub(1));
            self.in_studio = project.in_studio;
            if self.files.get(self.index).is_some_and(|p| !p.is_file()) {
                self.index = self
                    .files
                    .iter()
                    .position(|p| p.is_file())
                    .unwrap_or(self.index);
            }
        }
        Ok(())
    }

    pub(super) fn flush(&mut self, dir: &std::path::Path) -> Result<()> {
        if self.files.is_empty() || self.autosave.pending.is_none() {
            return Ok(());
        }
        self.remember();
        std::fs::create_dir_all(dir)?;
        let mut f = tempfile::NamedTempFile::new_in(dir)?;
        // Serialize borrowed data so large folders don't require cloning the entire project.
        let project = Project {
            files: Cow::Borrowed(&self.files),
            checked: Cow::Borrowed(&self.checked),
            index: self.index,
            in_studio: self.in_studio,
            recipes: Cow::Borrowed(&self.autosave.recipes),
        };
        std::io::Write::write_all(&mut f, &serde_json::to_vec(&project)?)?;
        f.as_file().sync_all()?;
        f.persist(dir.join("project.json"))?;
        self.autosave.pending = None;
        self.autosave.error = None;
        Ok(())
    }

    pub(super) fn save_if_due(&mut self, ctx: &Context) {
        if let Some(at) = self.autosave.pending {
            let delay = at.saturating_duration_since(Instant::now());
            if !delay.is_zero() {
                ctx.request_repaint_after(delay);
            } else if let Err(e) = self.flush(&config()) {
                self.autosave.error = Some(format!("Autosave failed · {e}"));
                self.autosave.pending = Some(Instant::now() + Duration::from_secs(5));
                ctx.request_repaint();
            } else {
                ctx.request_repaint();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reopen() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut app = App {
            files: vec!["عکس.png".into(), "next.jpg".into()],
            ..Default::default()
        };
        app.edit.auto = 44.;
        app.remember();
        app.index = 1;
        app.recall();
        assert_eq!(app.edit.auto, 0.);
        app.edit.crop.ratio = 3;
        app.in_studio = true;
        app.output = Output::profile("story")?;
        app.checked.insert(1);
        app.dirty(&Context::default());
        app.flush(dir.path())?;
        let mut new = App::default();
        new.restore_project(dir.path())?;
        new.recall();
        assert_eq!(new.index, 1);
        assert!(new.checked.contains(&1) && new.in_studio);
        assert_eq!(new.edit.crop.ratio, 3);
        assert_eq!(new.output.profile, "story");
        new.index = 0;
        new.recall();
        assert_eq!(new.edit.auto, 44.);
        Ok(())
    }

    #[test]
    fn batch_uses_individual_edits_and_snapshots() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut app = App::default();
        for name in ["one", "two", "three"] {
            let path = dir.path().join(format!("{name}.png"));
            io::save(
                &path,
                io::Photo::from_pixel(50, 40, image::Rgba([0.45, 0.3, 0.2, 1.])),
                95,
            )?;
            app.files.push(path);
        }
        app.checked.extend([0, 1]);
        app.output.format = "png".into();
        app.edit.manual.insert("exposure".into(), -1.);
        app.edit.crop.ratio = 2;
        app.remember();
        app.index = 1;
        app.recall();
        app.output.format = "png".into();
        app.edit.manual.insert("exposure".into(), 1.);
        let shots = app.selected_recipes();
        assert_eq!(shots.len(), 2);
        app.edit.manual.insert("exposure".into(), 0.);
        for (i, (path, r)) in shots.iter().enumerate() {
            r.save(path, dir.path(), i, false)?;
        }
        let a = image::open(dir.path().join("one-noir.png"))?.into_rgb8();
        let b = image::open(dir.path().join("two-noir.png"))?.into_rgb8();
        assert_eq!(a.dimensions(), (40, 40));
        assert_eq!(b.dimensions(), (50, 40));
        assert!(a.get_pixel(0, 0)[0] + 40 < b.get_pixel(0, 0)[0]);
        assert!(!dir.path().join("three-noir.png").exists());
        let ctx = Context::default();
        app.edit.auto = 45.;
        app.output = Output::profile("story")?;
        app.sync_selected(&ctx, false);
        app.sync_selected(&ctx, true);
        app.index = 0;
        app.recall();
        assert_eq!(app.edit.crop.ratio, 2);
        assert_eq!(app.edit.auto, 45.);
        assert_eq!(app.output.profile, "story");
        app.index = 2;
        app.recall();
        assert_eq!(app.edit, Edit::default());
        Ok(())
    }
}
