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

impl App {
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
}
