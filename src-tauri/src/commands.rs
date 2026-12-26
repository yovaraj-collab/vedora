//! Everything the shell can ask for. Its scripts hold ids and never a file's contents, which only
//! ever go to the viewer's frame.

use serde::Serialize;
use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt;
use vedora_core::library::{now, Folder, Place, Recent, Settings};
use vedora_core::listing::Item;
use vedora_core::{archive, Error, Kind, Source};

use crate::device;
use crate::state::{App, Document, Opened};

/// What went wrong, with a word the shell can act on beside the sentence it shows.
#[derive(Serialize)]
pub struct Failure {
    code: &'static str,
    message: String,
}

impl From<Error> for Failure {
    fn from(e: Error) -> Self {
        let code = match e {
            Error::PasswordNeeded => "password",
            Error::PasswordWrong => "password-wrong",
            _ => "failed",
        };
        Failure { code, message: e.to_string() }
    }
}

impl From<String> for Failure {
    fn from(message: String) -> Self {
        Failure { code: "failed", message }
    }
}

type Answer<T> = Result<T, Failure>;

const CLOSED: &str = "This document is no longer open.";

#[derive(Serialize)]
pub struct Shelf {
    #[serde(flatten)]
    recent: Recent,
    label: &'static str,
}

#[derive(Serialize)]
pub struct Home {
    recents: Vec<Shelf>,
    folders: Vec<Folder>,
    settings: Settings,
    version: String,
    platform: &'static str,
}

#[tauri::command]
pub async fn home(app: AppHandle, state: State<'_, App>) -> Answer<Home> {
    let library = state.library();
    let recents = library.recents.iter().map(|r| Shelf {
        label: r.kind.label(&vedora_core::kind::extension(&r.name)),
        recent: r.clone(),
    });
    Ok(Home {
        recents: recents.collect(),
        folders: library.folders.clone(),
        settings: library.settings.clone(),
        version: app.package_info().version.to_string(),
        platform: std::env::consts::OS,
    })
}

fn open_path(app: &AppHandle, state: &App, path: String) -> Answer<Opened> {
    let file = device::open(app, &path)?;
    let kind = Kind::detect(&file.name, file.mime.as_deref(), &file.source);
    let opened = state.add(Document {
        name: file.name.clone(),
        kind,
        source: file.source,
        path: Some(path.clone()),
        parent: None,
        pages: None,
    })?;
    state.remember(|l| l.opened(Recent { path, name: file.name, kind, size: opened.size, opened: now() }));
    Ok(opened)
}

fn open_bytes(state: &App, name: String, bytes: Vec<u8>, parent: Option<u32>) -> Answer<Opened> {
    let source = Source::bytes(bytes);
    let kind = Kind::detect(&name, None, &source);
    Ok(state.add(Document { name, kind, source, path: None, parent, pages: None })?)
}

/// Files handed over since this was last asked: at launch, dropped on the window, or by another app.
/// The last is the one shown, and the rest are among the recent files.
#[tauri::command]
pub async fn incoming(app: AppHandle, state: State<'_, App>) -> Answer<Option<Opened>> {
    #[cfg(target_os = "android")]
    if let Some(sent) = device::incoming(&app) {
        sent.uris.iter().for_each(|u| state.grant(u));
        state.wait(sent.uris);
        if let Some(text) = sent.text {
            return open_bytes(&state, "Shared text.txt".into(), text.into_bytes(), None).map(Some);
        }
    }
    let mut last = None;
    for path in state.take_waiting() {
        if let Some(Ok(Opened { id, .. })) = last.replace(open_path(&app, &state, path)) {
            state.close(id);
        }
    }
    last.transpose()
}

#[tauri::command]
pub async fn pick_file(app: AppHandle, state: State<'_, App>) -> Answer<Option<Opened>> {
    let Some(chosen) = device::pick_file(&app).await? else { return Ok(None) };
    state.grant(&chosen.path);
    open_path(&app, &state, chosen.path).map(Some)
}

#[tauri::command]
pub async fn open(app: AppHandle, state: State<'_, App>, path: String) -> Answer<Opened> {
    if !state.may_open(&path) {
        return Err("Vedora has not been given this file.".to_string().into());
    }
    open_path(&app, &state, path)
}

#[tauri::command]
pub async fn open_entry(state: State<'_, App>, id: u32, index: usize, name: String, password: Option<String>)
    -> Answer<Opened> {
    let source = state.with(id, |d| d.source.clone()).ok_or_else(|| CLOSED.to_string())?;
    let bytes = archive::read(&source, index, password.as_deref())?;
    let name = name.rsplit('/').next().unwrap_or("file").to_string();
    open_bytes(&state, name, bytes, Some(id))
}

#[tauri::command]
pub async fn archive_list(state: State<'_, App>, id: u32, encoding: Option<String>, password: Option<String>)
    -> Answer<Vec<archive::Entry>> {
    let (source, name) = state.with(id, |d| (d.source.clone(), d.name.clone())).ok_or_else(|| CLOSED.to_string())?;
    Ok(archive::list(&source, &name, encoding.as_deref(), password.as_deref())?)
}

#[tauri::command]
pub async fn close(state: State<'_, App>, id: u32) -> Answer<()> {
    state.close(id);
    Ok(())
}

#[tauri::command]
pub async fn pick_folder(app: AppHandle, state: State<'_, App>) -> Answer<Option<Folder>> {
    let Some(chosen) = device::pick_folder(&app).await? else { return Ok(None) };
    let folder = Folder { path: chosen.path, name: chosen.name };
    state.remember(|l| {
        l.folders.retain(|f| f.path != folder.path);
        l.folders.push(folder.clone());
    });
    Ok(Some(folder))
}

#[tauri::command]
pub async fn folder_list(app: AppHandle, state: State<'_, App>, path: String) -> Answer<Vec<Item>> {
    if !state.library().knows(&path) {
        return Err("This folder has not been added to Vedora.".to_string().into());
    }
    Ok(device::list(&app, &path)?)
}

#[tauri::command]
pub async fn folder_remove(state: State<'_, App>, path: String) -> Answer<()> {
    state.remember(|l| l.folders.retain(|f| f.path != path));
    Ok(())
}

#[tauri::command]
pub async fn recent_remove(state: State<'_, App>, path: String) -> Answer<()> {
    state.remember(|l| l.recents.retain(|r| r.path != path));
    Ok(())
}

#[tauri::command]
pub async fn recents_clear(state: State<'_, App>) -> Answer<()> {
    state.remember(|l| l.recents.clear());
    Ok(())
}

#[tauri::command]
pub async fn settings_set(app: AppHandle, state: State<'_, App>, settings: Settings) -> Answer<()> {
    #[cfg(desktop)]
    dress(&app, &settings.theme);
    #[cfg(target_os = "android")]
    device::dress(&app, &settings.theme).await?;
    state.remember(|l| {
        // Turned off, it also forgets what it had
        if !settings.remember {
            l.recents.clear();
            l.places.clear();
        }
        l.settings = settings;
    });
    Ok(())
}

/// Portable Vedora on Windows, as what opens documents there. Answers "unlisted", "listed" or
/// "default", or nothing where a setup, a store or the system sees to it.
#[tauri::command]
#[allow(unused_variables)]
pub async fn default_reader(app: AppHandle, act: String) -> Answer<Option<&'static str>> {
    #[cfg(all(windows, feature = "portable"))]
    {
        use crate::portable;
        let failed = |e: std::io::Error| format!("Windows did not take the change: {e}");
        match act.as_str() {
            "choose" if portable::passing() => {
                return Err("Extract the zip first, then start Vedora from the new folder.".to_string().into())
            }
            "choose" => {
                portable::list().map_err(failed)?;
                app.opener().open_url(portable::SETTINGS, None::<&str>).map_err(|e| e.to_string())?;
            }
            "remove" => portable::unlist().map_err(failed)?,
            _ => {}
        }
        Ok(Some(match portable::listed() {
            false => "unlisted",
            true if portable::is_default() => "default",
            true => "listed",
        }))
    }
    #[cfg(not(all(windows, feature = "portable")))]
    Ok(None)
}

#[tauri::command]
pub async fn place_save(state: State<'_, App>, key: String, at: String, percent: u8) -> Answer<()> {
    state.remember(|l| l.left(Place { key, at, percent: percent.min(100), time: now() }));
    Ok(())
}

/// The licences of everything Vedora is built from, in its own Markdown viewer.
#[tauri::command]
pub async fn licences(state: State<'_, App>) -> Answer<Opened> {
    open_bytes(&state, "Licences.md".into(), include_bytes!("../../viewer/licences.md").to_vec(), None)
}

/// A link the reader tapped and then agreed to open.
#[tauri::command]
pub async fn follow_link(app: AppHandle, url: String) -> Answer<()> {
    let scheme = url.split(':').next().unwrap_or("").to_ascii_lowercase();
    if !matches!(scheme.as_str(), "http" | "https" | "mailto" | "tel") {
        return Err("Vedora only opens web, email and phone links.".to_string().into());
    }
    app.opener().open_url(url, None::<&str>).map_err(|e| e.to_string().into())
}

/// Where the document is, or for one read out of an archive, where the archive is.
fn place_of(state: &App, id: u32) -> Answer<String> {
    let mut at = Some(id);
    while let Some(id) = at {
        let (path, parent) =
            state.with(id, |d| (d.path.clone(), d.parent)).ok_or_else(|| CLOSED.to_string())?;
        if let Some(path) = path {
            return Ok(path);
        }
        at = parent;
    }
    Err("This document is not a file of its own.".to_string().into())
}

#[tauri::command]
pub async fn open_elsewhere(app: AppHandle, state: State<'_, App>, id: u32) -> Answer<()> {
    let path = place_of(&state, id)?;
    #[cfg(target_os = "android")]
    return Ok(device::act(&app, "openElsewhere", &path)?);
    #[cfg(windows)]
    return app.run_on_main_thread(move || choose_app(&path)).map_err(|e| e.to_string().into());
    #[cfg(all(desktop, not(windows)))]
    app.opener().open_path(path, None::<&str>).map_err(|e| e.to_string().into())
}

/// Windows asks which app: its default may be Vedora itself, which would only open the file again.
#[cfg(windows)]
fn choose_app(path: &str) {
    use windows_sys::Win32::UI::Shell::{SHOpenWithDialog, OAIF_EXEC, OPENASINFO};
    let file: Vec<u16> = path.encode_utf16().chain([0]).collect();
    let info = OPENASINFO { pcszFile: file.as_ptr(), pcszClass: std::ptr::null(), oaifInFlags: OAIF_EXEC };
    // Closing it without a choice is an answer too, and comes back as an error
    unsafe { SHOpenWithDialog(std::ptr::null_mut(), &info) };
}

#[tauri::command]
pub async fn reveal(app: AppHandle, state: State<'_, App>, id: u32) -> Answer<()> {
    let path = place_of(&state, id)?;
    app.opener().reveal_item_in_dir(path).map_err(|e| e.to_string().into())
}

#[tauri::command]
#[allow(unused_variables)]
pub async fn share(app: AppHandle, state: State<'_, App>, id: u32) -> Answer<()> {
    #[cfg(target_os = "android")]
    return Ok(device::act(&app, "share", &place_of(&state, id)?)?);
    #[cfg(desktop)]
    Err("Sharing is only on Android.".to_string().into())
}

/// Android prints a PDF from the file itself. On a computer the page prints itself.
#[tauri::command]
#[allow(unused_variables)]
pub async fn print_pdf(app: AppHandle, state: State<'_, App>, id: u32) -> Answer<()> {
    #[cfg(target_os = "android")]
    return Ok(device::act(&app, "print", &place_of(&state, id)?)?);
    #[cfg(desktop)]
    Err("Print from the page.".to_string().into())
}

/// The theme chosen in Settings, for the window and every page in it.
#[cfg(desktop)]
pub fn dress(app: &AppHandle, theme: &str) {
    app.set_theme(match theme {
        "light" => Some(tauri::Theme::Light),
        "dark" => Some(tauri::Theme::Dark),
        _ => None,
    });
}
