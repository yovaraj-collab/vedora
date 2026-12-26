//! Vedora for Windows without a setup. It keeps what it remembers beside itself, and since no setup
//! told Windows what it opens, it can do that when the reader asks, and undo it.
//!
//! Windows lets nobody but the person at the computer change a default app, so this lists Vedora as
//! a choice and shows them the page of Settings where it is made.

use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use windows_sys::Win32::UI::Shell::{
    AssocQueryStringW, SHChangeNotify, ASSOCF_NONE, ASSOCSTR_PROGID, SHCNE_ASSOCCHANGED, SHCNF_IDLIST,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, IDYES, MB_ICONINFORMATION, MB_YESNO};
use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

const NAME: &str = "Vedora";
const ABOUT: &str = r"Software\Vedora Portable";
const LISTED: &str = r"Software\RegisteredApplications";
const PROG_ID: &str = "Vedora.Portable";
const WEBVIEW: &str = "https://go.microsoft.com/fwlink/p/?LinkId=2124703";

/// Where Windows is told to look; the page for one app needs Windows 11, and before it the list of
/// all of them opens.
pub const SETTINGS: &str = "ms-settings:defaultapps?registeredAppUser=Vedora";

#[derive(Deserialize)]
struct Association {
    ext: Vec<String>,
    name: String,
}

/// The kinds of file the setup would claim, from the list it takes them from.
fn associations() -> Vec<Association> {
    let mut config: serde_json::Value =
        serde_json::from_str(include_str!("../tauri.conf.json")).expect("tauri.conf.json is read by the build too");
    serde_json::from_value(config["bundle"]["fileAssociations"].take()).expect("each has its ext and name")
}

fn wide(s: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}

/// The folder for all that Vedora keeps: beside the program, or None where it may not write there.
pub fn data() -> Option<PathBuf> {
    let dir = std::env::current_exe().ok()?.parent()?.join("Vedora data");
    std::fs::create_dir_all(&dir).ok()?;
    let probe = dir.join(".probe");
    std::fs::write(&probe, b"").ok()?;
    let _ = std::fs::remove_file(probe);
    Some(dir)
}

/// The setup fetches WebView2 where it is missing. Here the reader is told, and shown where it is.
pub fn webview_or_explain() -> bool {
    if tauri::webview_version().is_ok() {
        return true;
    }
    let text = wide("Vedora needs Microsoft Edge WebView2, which this computer does not have.\n\nDownload it from Microsoft now? Start Vedora again once it is installed.");
    let yes = unsafe {
        MessageBoxW(std::ptr::null_mut(), text.as_ptr(), wide(NAME).as_ptr(), MB_YESNO | MB_ICONINFORMATION)
    };
    if yes == IDYES {
        let _ = tauri_plugin_opener::open_url(WEBVIEW, None::<&str>);
    }
    false
}

/// Started from inside the zip, Explorer runs a copy in a folder it soon deletes.
pub fn passing() -> bool {
    std::env::current_exe().is_ok_and(|exe| exe.starts_with(std::env::temp_dir()))
}

/// Whether any of the files Vedora reads open in it by default.
pub fn is_default() -> bool {
    associations().iter().flat_map(|a| &a.ext).any(|ext| {
        let mut id = [0u16; 260];
        let mut len = id.len() as u32;
        let found = unsafe {
            AssocQueryStringW(
                ASSOCF_NONE,
                ASSOCSTR_PROGID,
                wide(format!(".{ext}")).as_ptr(),
                std::ptr::null(),
                id.as_mut_ptr(),
                &mut len,
            )
        };
        found == 0 && String::from_utf16_lossy(&id[..(len as usize).saturating_sub(1)]).starts_with(PROG_ID)
    })
}

fn listed_in(root: &RegKey) -> bool {
    root.open_subkey(ABOUT).is_ok()
}

pub fn listed() -> bool {
    listed_in(&RegKey::predef(HKEY_CURRENT_USER))
}

fn list_in(root: &RegKey, exe: &Path) -> io::Result<()> {
    let exe = exe.to_string_lossy();
    let set = |path: &str, name: &str, value: &str| root.create_subkey(path)?.0.set_value(name, &value);
    let about = format!(r"{ABOUT}\Capabilities");
    set(ABOUT, "Program", &exe)?;
    set(&about, "ApplicationName", NAME)?;
    set(&about, "ApplicationDescription", "Every document. One simple view.")?;
    set(&about, "ApplicationIcon", &format!("{exe},0"))?;
    for kind in associations() {
        for ext in &kind.ext {
            let id = format!("{PROG_ID}.{ext}");
            let class = format!(r"Software\Classes\{id}");
            set(&class, "", &kind.name)?;
            set(&format!(r"{class}\DefaultIcon"), "", &format!("{exe},0"))?;
            set(&format!(r"{class}\shell\open\command"), "", &format!("\"{exe}\" \"%1\""))?;
            set(&format!(r"Software\Classes\.{ext}\OpenWithProgids"), &id, "")?;
            set(&format!(r"{about}\FileAssociations"), &format!(".{ext}"), &id)?;
        }
    }
    // Last, so that Windows never lists an app that is half described
    set(LISTED, NAME, &about)
}

/// Tells Windows that Vedora opens these files, for this person only.
pub fn list() -> io::Result<()> {
    list_in(&RegKey::predef(HKEY_CURRENT_USER), &std::env::current_exe()?)?;
    changed();
    Ok(())
}

fn unlist_in(root: &RegKey) -> io::Result<()> {
    let gone = |r: io::Result<()>| match r {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        r => r,
    };
    if let Ok(apps) = root.open_subkey_with_flags(LISTED, winreg::enums::KEY_ALL_ACCESS) {
        // Only the entry made here
        if apps.get_value::<String, _>(NAME).is_ok_and(|v| v.starts_with(ABOUT)) {
            gone(apps.delete_value(NAME))?;
        }
    }
    for ext in associations().iter().flat_map(|a| &a.ext) {
        let id = format!("{PROG_ID}.{ext}");
        gone(root.delete_subkey_all(format!(r"Software\Classes\{id}")))?;
        let with = format!(r"Software\Classes\.{ext}\OpenWithProgids");
        if let Ok(key) = root.open_subkey_with_flags(with, winreg::enums::KEY_ALL_ACCESS) {
            gone(key.delete_value(id))?;
        }
    }
    gone(root.delete_subkey_all(ABOUT))
}

/// Takes back all that `list` wrote. Windows then asks what to open those files with.
pub fn unlist() -> io::Result<()> {
    unlist_in(&RegKey::predef(HKEY_CURRENT_USER))?;
    changed();
    Ok(())
}

/// A portable folder moves. Once listed, Vedora is listed again from wherever it now is.
pub fn follow() {
    let Ok(exe) = std::env::current_exe() else { return };
    let was = RegKey::predef(HKEY_CURRENT_USER).open_subkey(ABOUT).and_then(|k| k.get_value::<String, _>("Program"));
    if !passing() && was.is_ok_and(|was| Path::new(&was) != exe) {
        if let Err(e) = list() {
            eprintln!("Vedora could not tell Windows that it moved: {e}");
        }
    }
}

fn changed() {
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED as i32, SHCNF_IDLIST, std::ptr::null(), std::ptr::null()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_itself_and_leaves_nothing_behind() {
        let user = RegKey::predef(HKEY_CURRENT_USER);
        let (root, _) = user.create_subkey(r"Software\Vedora test").unwrap();
        // Another program's, which must outlive ours
        root.create_subkey(r"Software\Classes\.pdf\OpenWithProgids").unwrap().0.set_value("Other.pdf", &"").unwrap();
        root.create_subkey(LISTED).unwrap().0.set_value("Other", &"x").unwrap();

        list_in(&root, Path::new(r"D:\My tools\Vedora.exe")).unwrap();
        let read = |path: &str, name: &str| root.open_subkey(path)?.get_value::<String, _>(name);
        assert!(listed_in(&root));
        let about = read(LISTED, NAME).unwrap();
        for ext in associations().iter().flat_map(|a| a.ext.clone()) {
            let id = read(&format!(r"{about}\FileAssociations"), &format!(".{ext}")).unwrap();
            let command = read(&format!(r"Software\Classes\{id}\shell\open\command"), "").unwrap();
            assert_eq!(command, r#""D:\My tools\Vedora.exe" "%1""#);
        }

        unlist_in(&root).unwrap();
        unlist_in(&root).unwrap();
        assert!(!listed_in(&root) && read(LISTED, NAME).is_err());
        assert!(root.open_subkey(r"Software\Classes\Vedora.Portable.pdf").is_err());
        let with = root.open_subkey(r"Software\Classes\.pdf\OpenWithProgids").unwrap();
        assert_eq!(with.enum_values().count(), 1);
        assert_eq!(read(LISTED, "Other").unwrap(), "x");
        user.delete_subkey_all(r"Software\Vedora test").unwrap();
    }
}
