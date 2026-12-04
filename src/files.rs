//! Pad's Open / Save As dialog: a folder listing, a path field and a name
//! field. Dependency-free (no native dialog crate), the same on every OS.

use std::path::{Path, PathBuf};

use egui::{Key, RichText, TextEdit};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Open,
    /// Save the tab at this index under a new name.
    SaveAs(usize),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub dir: bool,
}

pub struct FileDialog {
    pub mode: Mode,
    pub dir: PathBuf,
    pub dir_text: String,
    pub name: String,
    pub hidden: bool,
    pub entries: Vec<Entry>,
    pub error: Option<String>,
    /// Save As over an existing file: asked once.
    pub confirm_overwrite: Option<PathBuf>,
    focus: bool,
}

/// Folders first, then files, each case-insensitively by name.
pub fn list(dir: &Path, hidden: bool) -> std::io::Result<Vec<Entry>> {
    let mut out: Vec<Entry> = std::fs::read_dir(dir)?
        .filter_map(Result::ok)
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            if !hidden && name.starts_with('.') {
                return None;
            }
            // Follow symlinks so a link to a folder opens like one.
            let dir = std::fs::metadata(e.path()).is_ok_and(|m| m.is_dir());
            Some(Entry { name, dir })
        })
        .collect();
    out.sort_by(|a, b| {
        b.dir
            .cmp(&a.dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(out)
}

/// What the dialog decided this frame.
pub enum Outcome {
    None,
    Cancel,
    Open(PathBuf),
    SaveAs(usize, PathBuf),
}

impl FileDialog {
    pub fn new(mode: Mode, dir: PathBuf, name: String) -> Self {
        let mut d = FileDialog {
            mode,
            dir: PathBuf::new(),
            dir_text: String::new(),
            name,
            hidden: false,
            entries: Vec::new(),
            error: None,
            confirm_overwrite: None,
            focus: true,
        };
        d.go(dir);
        d
    }

    fn go(&mut self, dir: PathBuf) {
        match list(&dir, self.hidden) {
            Ok(entries) => {
                self.entries = entries;
                self.dir_text = dir.display().to_string();
                self.dir = dir;
                self.error = None;
            }
            Err(e) => self.error = Some(format!("Cannot open {}: {e}", dir.display())),
        }
    }

    /// The file the name field points at (a full path typed there wins).
    fn target(&self) -> Option<PathBuf> {
        let name = self.name.trim();
        if name.is_empty() {
            return None;
        }
        let p = Path::new(name);
        Some(if p.is_absolute() {
            p.to_path_buf()
        } else {
            self.dir.join(p)
        })
    }

    fn accept(&mut self) -> Outcome {
        let Some(path) = self.target() else {
            return Outcome::None;
        };
        if path.is_dir() {
            self.name.clear();
            self.go(path);
            return Outcome::None;
        }
        match self.mode {
            Mode::Open if path.is_file() => Outcome::Open(path),
            Mode::Open => {
                self.error = Some(format!("{} does not exist", path.display()));
                Outcome::None
            }
            Mode::SaveAs(tab) => {
                if path.exists() && self.confirm_overwrite.as_ref() != Some(&path) {
                    self.confirm_overwrite = Some(path);
                    return Outcome::None;
                }
                if !path.parent().is_some_and(Path::is_dir) {
                    self.error = Some("That folder does not exist".into());
                    return Outcome::None;
                }
                Outcome::SaveAs(tab, path)
            }
        }
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Outcome {
        let mut out = Outcome::None;
        let title = match self.mode {
            Mode::Open => "Open File",
            Mode::SaveAs(_) => "Save As",
        };
        let mut open = true;
        egui::Window::new(title)
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size([560.0, 440.0])
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui.button("⬆").on_hover_text("Parent folder").clicked()
                        && let Some(p) = self.dir.parent()
                    {
                        let p = p.to_path_buf();
                        self.go(p);
                    }
                    if let Some(home) = std::env::home_dir()
                        && ui.button("⌂").on_hover_text("Home folder").clicked()
                    {
                        self.go(home);
                    }
                    let r = ui
                        .add(TextEdit::singleline(&mut self.dir_text).desired_width(f32::INFINITY));
                    if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        let p = PathBuf::from(self.dir_text.trim());
                        self.go(p);
                    }
                });
                if ui.checkbox(&mut self.hidden, "Show hidden files").changed() {
                    let d = self.dir.clone();
                    self.go(d);
                }
                ui.separator();
                let list_h = (ui.available_height() - 72.0).max(120.0);
                let mut go_to = None;
                let mut picked = None;
                egui::ScrollArea::vertical()
                    .max_height(list_h)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for e in &self.entries {
                            let label = if e.dir {
                                format!("📁 {}", e.name)
                            } else {
                                format!("    {}", e.name)
                            };
                            let r = ui.selectable_label(!e.dir && self.name == e.name, label);
                            if r.double_clicked() || (e.dir && r.clicked()) {
                                if e.dir {
                                    go_to = Some(self.dir.join(&e.name));
                                } else {
                                    self.name = e.name.clone();
                                    picked = Some(());
                                }
                            } else if r.clicked() {
                                self.name = e.name.clone();
                            }
                        }
                    });
                if let Some(d) = go_to {
                    self.go(d);
                }
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label("Name");
                    let r = ui.add(TextEdit::singleline(&mut self.name).desired_width(300.0));
                    if self.focus {
                        r.request_focus();
                        self.focus = false;
                    }
                    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    let label = if matches!(self.mode, Mode::Open) {
                        "Open"
                    } else {
                        "Save"
                    };
                    if ui.button(label).clicked() || enter || picked.is_some() {
                        out = self.accept();
                    }
                    if ui.button("Cancel").clicked() {
                        out = Outcome::Cancel;
                    }
                });
                if let Some(p) = &self.confirm_overwrite {
                    ui.label(
                        RichText::new(format!(
                            "{} exists. Press Save again to replace it.",
                            p.display()
                        ))
                        .color(daedalus_ui::theme::current().warning),
                    );
                }
                if let Some(e) = &self.error {
                    ui.label(RichText::new(e).color(daedalus_ui::theme::current().error));
                }
            });
        if !open || ctx.input(|i| i.key_pressed(Key::Escape)) {
            out = Outcome::Cancel;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_folders_first_and_hides_dotfiles() {
        let dir = std::env::temp_dir().join(format!("daedalus-pad-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("zeta")).unwrap();
        std::fs::write(dir.join("b.txt"), "").unwrap();
        std::fs::write(dir.join("A.md"), "").unwrap();
        std::fs::write(dir.join(".hidden"), "").unwrap();
        let names: Vec<_> = list(&dir, false)
            .unwrap()
            .into_iter()
            .map(|e| e.name)
            .collect();
        assert_eq!(names, ["zeta", "A.md", "b.txt"]);
        assert_eq!(list(&dir, true).unwrap().len(), 4);

        let mut d = FileDialog::new(Mode::SaveAs(0), dir.clone(), "b.txt".into());
        // An existing file asks first, then saves.
        assert!(matches!(d.accept(), Outcome::None));
        assert!(d.confirm_overwrite.is_some());
        assert!(matches!(d.accept(), Outcome::SaveAs(0, p) if p == dir.join("b.txt")));
        // A folder name opens the folder.
        d.name = "zeta".into();
        assert!(matches!(d.accept(), Outcome::None));
        assert_eq!(d.dir, dir.join("zeta"));
        let mut o = FileDialog::new(Mode::Open, dir.clone(), "nope.txt".into());
        assert!(matches!(o.accept(), Outcome::None));
        assert!(o.error.is_some());
        o.name = "A.md".into();
        assert!(matches!(o.accept(), Outcome::Open(p) if p == dir.join("A.md")));
        let _ = std::fs::remove_dir_all(dir);
    }
}
