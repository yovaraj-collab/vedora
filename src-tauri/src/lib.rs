//! Vedora: every document, one simple view.
//!
//! The window is a web view with two parts that never share an origin. The shell, in `ui/`, is the
//! app: its lists, its toolbar and the commands below. The viewer, in `viewer/`, draws one document
//! inside a frame and can reach nothing but that document, which `protocol` serves to it.

mod commands;
mod device;
#[cfg(all(windows, feature = "portable"))]
mod portable;
mod protocol;
mod state;

use state::App;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(all(windows, feature = "portable"))]
    if !portable::webview_or_explain() {
        return;
    }
    #[allow(unused_mut)]
    let mut context = tauri::generate_context!();
    // With this off WebView2 may keep a touchpad's pinch from the pages, which do their own zooming.
    // Every page stops the web view's zoom, so with it on nothing else changes.
    #[cfg(windows)]
    context.config_mut().app.windows.iter_mut().for_each(|w| w.zoom_hotkeys_enabled = true);
    // The window is made in `setup`, once it is known where its web view may keep its files
    #[cfg(all(windows, feature = "portable"))]
    context.config_mut().app.windows.iter_mut().for_each(|w| w.create = false);

    let builder = tauri::Builder::default();

    // First, so that a second launch hands its files to the window already open
    #[cfg(desktop)]
    let builder = builder
        .plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
            state::open_from_outside(app, args.into_iter().skip(1), std::path::Path::new(&cwd));
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init());

    builder
        .plugin(tauri_plugin_opener::init())
        .plugin(device::init())
        .register_asynchronous_uri_scheme_protocol(protocol::SCHEME, |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            // Files are read off the main thread, or a slow disk would freeze the window
            std::thread::spawn(move || responder.respond(protocol::answer(&app, &request)));
        })
        .setup(|app| {
            #[cfg(not(all(windows, feature = "portable")))]
            let kept = app.path().app_data_dir()?;
            #[cfg(all(windows, feature = "portable"))]
            let kept = portable::data().map_or_else(|| app.path().app_data_dir(), Ok)?;
            app.manage(App::new(&kept.join("library.json")));
            #[cfg(all(windows, feature = "portable"))]
            {
                portable::follow();
                for window in &app.config().app.windows {
                    tauri::WebviewWindowBuilder::from_config(app.handle(), window)?
                        .data_directory(kept.join("webview"))
                        .build()?;
                }
            }
            #[cfg(desktop)]
            {
                let theme = app.state::<App>().library().settings.theme.clone();
                commands::dress(app.handle(), &theme);
                let cwd = std::env::current_dir().unwrap_or_default();
                state::open_from_outside(app.handle(), std::env::args().skip(1), &cwd);
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::DragDrop(tauri::DragDropEvent::Drop { paths, .. }) = event {
                let paths = paths.iter().map(|p| p.to_string_lossy().into_owned());
                state::open_from_outside(window.app_handle(), paths, std::path::Path::new(""));
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::home,
            commands::incoming,
            commands::pick_file,
            commands::open,
            commands::open_entry,
            commands::archive_list,
            commands::close,
            commands::pick_folder,
            commands::folder_list,
            commands::folder_remove,
            commands::recent_remove,
            commands::recents_clear,
            commands::settings_set,
            commands::default_reader,
            commands::place_save,
            commands::licences,
            commands::follow_link,
            commands::open_elsewhere,
            commands::reveal,
            commands::share,
            commands::print_pdf,
        ])
        .run(context)
        .expect("Vedora could not start");
}
