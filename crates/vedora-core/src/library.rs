//! What Vedora remembers: recent files, added folders, where each document was left and the
//! reader's settings. One small JSON file on the device, and nothing of it leaves it.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::kind::Kind;

const MOST_RECENTS: usize = 60;
const MOST_PLACES: usize = 300;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Recent {
    pub path: String,
    pub name: String,
    pub kind: Kind,
    pub size: u64,
    /// When it was last opened, in milliseconds since 1970
    pub opened: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Folder {
    pub path: String,
    pub name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Place {
    pub key: String,
    /// In the words the viewer page gives and takes: a page number, or a chapter and a distance
    pub at: String,
    /// How far through, for the list of files, from 0 to 100
    #[serde(default)]
    pub percent: u8,
    pub time: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    /// "system", "light" or "dark"
    pub theme: String,
    /// Dark pages in PDF, Word and Excel
    pub night: bool,
    pub remember: bool,
    /// Portable Vedora may offer to become the default reader
    pub offer: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { theme: "system".into(), night: false, remember: true, offer: true }
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Library {
    pub recents: Vec<Recent>,
    pub folders: Vec<Folder>,
    pub places: Vec<Place>,
    pub settings: Settings,
    #[serde(skip)]
    file: Option<PathBuf>,
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

impl Library {
    /// What was saved at `file`, or an empty one where there is nothing that reads.
    pub fn load(file: &Path) -> Library {
        let saved = std::fs::read(file).ok().and_then(|b| serde_json::from_slice::<Library>(&b).ok());
        Library { file: Some(file.to_path_buf()), ..saved.unwrap_or_default() }
    }

    /// Written beside and moved into place, so that a crash leaves the old one and not half a new.
    pub fn save(&self) -> std::io::Result<()> {
        let Some(file) = &self.file else { return Ok(()) };
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let beside = file.with_extension("new");
        std::fs::write(&beside, serde_json::to_vec(self)?)?;
        std::fs::rename(beside, file)
    }

    pub fn opened(&mut self, recent: Recent) {
        if !self.settings.remember {
            return;
        }
        self.recents.retain(|r| r.path != recent.path);
        self.recents.insert(0, recent);
        self.recents.truncate(MOST_RECENTS);
    }

    pub fn place(&self, key: &str) -> Option<&Place> {
        self.places.iter().find(|p| p.key == key)
    }

    /// An empty place forgets it, so a document left at its start opens at its start.
    pub fn left(&mut self, place: Place) {
        self.places.retain(|p| p.key != place.key);
        if self.settings.remember && !place.at.is_empty() {
            self.places.insert(0, place);
            self.places.truncate(MOST_PLACES);
        }
    }

    /// Whether `path` is one the reader has opened or added, or is inside an added folder.
    pub fn knows(&self, path: &str) -> bool {
        self.recents.iter().any(|r| r.path == path)
            || self.folders.iter().any(|f| f.path == path || (is_plain(path) && Path::new(path).starts_with(&f.path)))
    }
}

/// With no step up in it, which would lead out of the folder it seems to be in.
fn is_plain(path: &str) -> bool {
    !Path::new(path).components().any(|c| matches!(c, std::path::Component::ParentDir))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recent(path: &str) -> Recent {
        Recent { path: path.into(), name: path.into(), kind: Kind::Pdf, size: 1, opened: 1 }
    }

    #[test]
    fn it_comes_back_as_it_was_left() {
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("deep/library.json");
        let mut lib = Library::load(&file);
        lib.opened(recent("/a.pdf"));
        lib.opened(recent("/b.pdf"));
        lib.opened(recent("/a.pdf"));
        lib.left(Place { key: "k".into(), at: "12".into(), percent: 40, time: 1 });
        lib.save().unwrap();
        let back = Library::load(&file);
        assert_eq!(back.recents.iter().map(|r| r.path.as_str()).collect::<Vec<_>>(), ["/a.pdf", "/b.pdf"]);
        assert_eq!(back.place("k").unwrap().at, "12");
        std::fs::write(&file, b"{ damaged").unwrap();
        assert!(Library::load(&file).recents.is_empty());
    }

    #[test]
    fn nothing_is_kept_when_told_not_to() {
        let mut lib = Library::default();
        lib.settings.remember = false;
        lib.opened(recent("/a.pdf"));
        lib.left(Place { key: "k".into(), at: "2".into(), percent: 0, time: 1 });
        assert!(lib.recents.is_empty() && lib.places.is_empty());
    }

    #[test]
    fn only_what_the_reader_chose_is_known() {
        let mut lib = Library::default();
        lib.folders.push(Folder { path: "/home/y/Docs".into(), name: "Docs".into() });
        assert!(lib.knows("/home/y/Docs/in/a.pdf"));
        assert!(!lib.knows("/home/y/Docs2/a.pdf"));
        assert!(!lib.knows("/home/y/Docs/../.ssh/id"));
    }
}
