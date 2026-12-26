//! What differs between a computer and a phone: how a file is chosen, named and read.
//!
//! On Android Vedora holds no storage permission. The system's own picker hands it the files and
//! folders the reader chooses, by address rather than by path, and `DevicePlugin.kt` turns an
//! address into an open file.

use tauri::plugin::{Builder, TauriPlugin};
use tauri::Wry;

#[cfg(target_os = "android")]
pub use android::*;
#[cfg(desktop)]
pub use desktop::*;

/// Something chosen, as either side names it.
pub struct Chosen {
    pub path: String,
    pub name: String,
}

#[cfg(desktop)]
pub fn init() -> TauriPlugin<Wry> {
    Builder::new("device").build()
}

#[cfg(target_os = "android")]
pub fn init() -> TauriPlugin<Wry> {
    use tauri::Manager;
    Builder::new("device")
        .setup(|app, api| {
            let handle = api.register_android_plugin("com.yova.vedora", "DevicePlugin")?;
            app.manage(Device(handle));
            Ok(())
        })
        .build()
}

#[cfg(desktop)]
mod desktop {
    use super::Chosen;
    use std::path::Path;
    use tauri::AppHandle;
    use tauri_plugin_dialog::DialogExt;
    use vedora_core::listing::{self, Item};
    use vedora_core::Source;

    pub struct File {
        pub name: String,
        pub mime: Option<String>,
        pub source: Source,
    }

    fn chosen(path: tauri_plugin_dialog::FilePath) -> Option<Chosen> {
        let path = path.into_path().ok()?;
        let name = name_of(&path);
        Some(Chosen { path: path.to_string_lossy().into_owned(), name })
    }

    fn name_of(path: &Path) -> String {
        path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned()
    }

    pub async fn pick_file(app: &AppHandle) -> Result<Option<Chosen>, String> {
        Ok(app.dialog().file().set_title("Open a document").blocking_pick_file().and_then(chosen))
    }

    pub async fn pick_folder(app: &AppHandle) -> Result<Option<Chosen>, String> {
        Ok(app.dialog().file().set_title("Add a folder").blocking_pick_folder().and_then(chosen))
    }

    pub fn open(_: &AppHandle, path: &str) -> Result<File, String> {
        let at = Path::new(path);
        if !at.is_file() {
            return Err("This file has been moved, renamed or deleted.".into());
        }
        Ok(File { name: name_of(at), mime: None, source: Source::path(at) })
    }

    pub fn list(_: &AppHandle, path: &str) -> Result<Vec<Item>, String> {
        listing::folder(Path::new(path)).map_err(|e| e.to_string())
    }
}

#[cfg(target_os = "android")]
mod android {
    use super::Chosen;
    use serde::{Deserialize, Serialize};
    use std::os::fd::FromRawFd;
    use tauri::plugin::PluginHandle;
    use tauri::{AppHandle, Manager, Wry};
    use vedora_core::listing::{self, Item};
    use vedora_core::{Kind, Source};

    pub struct Device(pub PluginHandle<Wry>);

    pub struct File {
        pub name: String,
        pub mime: Option<String>,
        pub source: Source,
    }

    #[derive(Serialize)]
    struct Address<'a> {
        uri: &'a str,
    }

    #[derive(Deserialize)]
    struct Picked {
        uri: Option<String>,
        name: Option<String>,
    }

    #[derive(Deserialize)]
    struct Described {
        name: String,
        mime: Option<String>,
        fd: i32,
    }

    #[derive(Deserialize)]
    struct Child {
        uri: String,
        name: String,
        mime: Option<String>,
        folder: bool,
        size: u64,
        modified: u64,
    }

    #[derive(Deserialize)]
    struct Children {
        items: Vec<Child>,
    }

    #[derive(Deserialize)]
    pub struct Incoming {
        pub uris: Vec<String>,
        pub text: Option<String>,
    }

    async fn pick(app: &AppHandle, command: &str) -> Result<Option<Chosen>, String> {
        let device = app.state::<Device>().0.clone();
        let picked: Picked = device.run_mobile_plugin_async(command, ()).await.map_err(|e| e.to_string())?;
        Ok(picked.uri.map(|path| Chosen { path, name: picked.name.unwrap_or_default() }))
    }

    pub async fn pick_file(app: &AppHandle) -> Result<Option<Chosen>, String> {
        pick(app, "pickFile").await
    }

    pub async fn pick_folder(app: &AppHandle) -> Result<Option<Chosen>, String> {
        pick(app, "pickFolder").await
    }

    pub fn open(app: &AppHandle, uri: &str) -> Result<File, String> {
        let device = &app.state::<Device>().0;
        let got: Described = device.run_mobile_plugin("open", Address { uri }).map_err(|_| {
            "Vedora no longer has access to this file. Open it again from where it is kept.".to_string()
        })?;
        // SAFETY: the plugin detached this descriptor for us, and nothing else will close it
        let file = unsafe { std::fs::File::from_raw_fd(got.fd) };
        Ok(File { name: got.name, mime: got.mime, source: Source::open(file).map_err(|e| e.to_string())? })
    }

    pub fn list(app: &AppHandle, uri: &str) -> Result<Vec<Item>, String> {
        let device = &app.state::<Device>().0;
        let got: Children = device.run_mobile_plugin("list", Address { uri }).map_err(|_| {
            "Vedora no longer has access to this folder. Add it again.".to_string()
        })?;
        let mut items: Vec<Item> = got
            .items
            .into_iter()
            .filter(|c| !c.name.starts_with('.'))
            .map(|c| Item {
                kind: Kind::by_name(&c.name, c.mime.as_deref()),
                name: c.name,
                path: c.uri,
                folder: c.folder,
                size: c.size,
                modified: c.modified,
            })
            .collect();
        listing::sort(&mut items);
        Ok(items)
    }

    /// What another app sent, by Share or Open with, since this was last asked.
    pub fn incoming(app: &AppHandle) -> Option<Incoming> {
        app.state::<Device>().0.run_mobile_plugin("incoming", ()).ok()
    }

    #[derive(Serialize)]
    struct Look<'a> {
        theme: &'a str,
    }

    /// The activity keeps the choice too, and puts it on by itself at the next start.
    pub async fn dress(app: &AppHandle, theme: &str) -> Result<(), String> {
        let device = app.state::<Device>().0.clone();
        device
            .run_mobile_plugin_async::<serde_json::Value>("dress", Look { theme })
            .await
            .map(drop)
            .map_err(|e| e.to_string())
    }

    /// "openElsewhere", "share" or "print", for the document at `uri`
    pub fn act(app: &AppHandle, command: &str, uri: &str) -> Result<(), String> {
        let device = &app.state::<Device>().0;
        device.run_mobile_plugin::<serde_json::Value>(command, Address { uri }).map(drop).map_err(|e| e.to_string())
    }
}
