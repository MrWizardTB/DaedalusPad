//! What Pad reopens on start: the open files, unsaved untitled text, the
//! active tab, and view settings. Stored as `session.json` in Pad's config
//! folder and written atomically.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    pub tabs: Vec<SavedTab>,
    pub active: Option<usize>,
    pub font_size: Option<u32>,
    pub minimap: bool,
    pub whitespace: bool,
    /// Files opened recently, newest first.
    pub recent: Vec<PathBuf>,
    /// Folder the Open dialog starts in.
    pub last_dir: Option<PathBuf>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum SavedTab {
    /// A file on disk (its unsaved edits are asked about on exit).
    File { path: PathBuf, line: usize },
    /// An untitled tab: its text is kept, like Notepad++ does.
    Untitled { title: String, text: String },
}

pub const RECENT_MAX: usize = 12;

impl Session {
    pub fn load(path: &Path) -> Session {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        let text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, path)
    }

    pub fn remember(&mut self, path: &Path) {
        self.recent.retain(|p| p != path);
        self.recent.insert(0, path.to_path_buf());
        self.recent.truncate(RECENT_MAX);
        if let Some(dir) = path.parent() {
            self.last_dir = Some(dir.to_path_buf());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_recent() {
        let dir = std::env::temp_dir().join(format!("daedalus-pad-session-{}", std::process::id()));
        let path = dir.join("session.json");
        let mut s = Session {
            tabs: vec![
                SavedTab::File {
                    path: "/a/b.rs".into(),
                    line: 4,
                },
                SavedTab::Untitled {
                    title: "new 1".into(),
                    text: "notes\n".into(),
                },
            ],
            active: Some(1),
            ..Default::default()
        };
        for i in 0..20 {
            s.remember(Path::new(&format!("/f/{i}.txt")));
        }
        s.remember(Path::new("/f/3.txt"));
        assert_eq!(s.recent.len(), RECENT_MAX);
        assert_eq!(s.recent[0], PathBuf::from("/f/3.txt"));
        assert_eq!(s.recent.iter().filter(|p| p.ends_with("3.txt")).count(), 1);
        s.save(&path).unwrap();
        assert_eq!(Session::load(&path), s);
        // A missing or broken file is an empty session, never an error.
        std::fs::write(&path, "{ nope").unwrap();
        assert_eq!(Session::load(&path), Session::default());
        let _ = std::fs::remove_dir_all(dir);
    }
}
