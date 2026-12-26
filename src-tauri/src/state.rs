//! What is open now, what is remembered, and which files the shell may ask for.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use vedora_core::library::Library;
use vedora_core::{Kind, Source};

/// Told to the shell when files arrive from outside: another launch, or dropped on the window.
pub const INCOMING: &str = "vedora://incoming";

pub struct Document {
    pub name: String,
    pub kind: Kind,
    pub source: Source,
    /// Where it was opened from; None for one read out of an archive
    pub path: Option<String>,
    /// The document whose archive it came out of
    pub parent: Option<u32>,
    /// A comic's pages, listed once
    pub pages: Option<Vec<vedora_core::archive::Entry>>,
}

/// A document as the shell and its viewer know it.
#[derive(Serialize)]
pub struct Opened {
    pub id: u32,
    pub name: String,
    pub ext: String,
    pub kind: Kind,
    pub label: &'static str,
    /// The page in the viewer that draws it; empty for an archive, which the shell lists
    pub page: &'static str,
    pub size: u64,
    pub path: Option<String>,
    pub key: String,
    /// Where it was left, as the page itself said it
    pub at: String,
}

pub struct App {
    library: Mutex<Library>,
    open: Mutex<HashMap<u32, Document>>,
    next: Mutex<u32>,
    /// Files the reader picked, dropped or launched Vedora with, this time
    granted: Mutex<HashSet<String>>,
    waiting: Mutex<Vec<String>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl App {
    pub fn new(file: &Path) -> App {
        App {
            library: Mutex::new(Library::load(file)),
            open: Mutex::default(),
            next: Mutex::new(1),
            granted: Mutex::default(),
            waiting: Mutex::default(),
        }
    }

    pub fn library(&self) -> MutexGuard<'_, Library> {
        lock(&self.library)
    }

    /// Changes what is remembered and writes it down. A disk that will not take it costs the
    /// memory of it and not the document on screen.
    pub fn remember(&self, change: impl FnOnce(&mut Library)) {
        let mut library = self.library();
        change(&mut library);
        if let Err(e) = library.save() {
            eprintln!("Vedora could not save its library: {e}");
        }
    }

    pub fn grant(&self, path: &str) {
        lock(&self.granted).insert(path.to_string());
    }

    /// The shell may only name a file the reader has: a script that found its way into the shell
    /// could not have it read any other.
    pub fn may_open(&self, path: &str) -> bool {
        lock(&self.granted).contains(path) || self.library().knows(path)
    }

    pub fn add(&self, doc: Document) -> vedora_core::Result<Opened> {
        let size = doc.source.len()?;
        let key = doc.source.fingerprint()?;
        let at = self.library().place(&key).map(|p| p.at.clone()).unwrap_or_default();
        let id = {
            let mut next = lock(&self.next);
            *next += 1;
            *next
        };
        let ext = vedora_core::kind::extension(&doc.name);
        let opened = Opened {
            id,
            label: doc.kind.label(&ext),
            page: doc.kind.page(),
            name: doc.name.clone(),
            kind: doc.kind,
            path: doc.path.clone(),
            ext,
            size,
            key,
            at,
        };
        lock(&self.open).insert(id, doc);
        Ok(opened)
    }

    pub fn close(&self, id: u32) {
        lock(&self.open).remove(&id);
    }

    pub fn with<T>(&self, id: u32, f: impl FnOnce(&mut Document) -> T) -> Option<T> {
        lock(&self.open).get_mut(&id).map(f)
    }

    pub fn wait(&self, paths: Vec<String>) {
        lock(&self.waiting).extend(paths);
    }

    pub fn take_waiting(&self) -> Vec<String> {
        std::mem::take(&mut lock(&self.waiting))
    }
}

/// Files named on the command line, by a second launch or dropped on the window. They wait here
/// until the shell asks, since at launch it is not listening yet.
pub fn open_from_outside(app: &AppHandle, args: impl Iterator<Item = String>, cwd: &Path) {
    let mut paths = Vec::new();
    for arg in args {
        if arg.starts_with('-') {
            continue;
        }
        // File managers on Linux may give an address rather than a path
        let path = match tauri::Url::parse(&arg) {
            Ok(url) if url.scheme() == "file" => url.to_file_path().unwrap_or_else(|_| arg.clone().into()),
            _ => cwd.join(&arg),
        };
        if path.is_file() {
            paths.push(path.to_string_lossy().into_owned());
        }
    }
    if paths.is_empty() {
        return;
    }
    let state = app.state::<App>();
    paths.iter().for_each(|p| state.grant(p));
    state.wait(paths);
    let _ = app.emit(INCOMING, ());
}
