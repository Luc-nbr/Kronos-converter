// Geen extra consolevenster in de Windows-release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod converter;
mod formats;
mod jobs;
#[cfg(test)]
mod tests;
mod tools;

use jobs::{Queue, Source, View};
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;

type Jobs<'a> = State<'a, Arc<Queue>>;

#[tauri::command]
fn list_formats() -> &'static [formats::Format] {
    formats::FORMATS
}

#[tauri::command]
fn default_folder(app: AppHandle) -> Result<PathBuf, String> {
    app.path().download_dir().or_else(|_| app.path().home_dir()).map_err(|e| e.to_string())
}

#[tauri::command]
async fn pick_file(app: AppHandle) -> Option<PathBuf> {
    app.dialog().file().set_title("Kies een video of geluidsbestand").blocking_pick_file()?.into_path().ok()
}

#[tauri::command]
async fn pick_folder(app: AppHandle) -> Option<PathBuf> {
    app.dialog().file().set_title("Waar moeten de bestanden heen?").blocking_pick_folder()?.into_path().ok()
}

#[tauri::command]
fn start(jobs: Jobs, url: Option<String>, file: Option<PathBuf>, format: String, height: u32, bitrate: u32, folder: PathBuf) -> Result<u32, String> {
    let fmt = formats::find(&format).ok_or("Onbekend formaat.")?;
    if !formats::HEIGHTS.contains(&height) || !formats::BITRATES.contains(&bitrate) {
        return Err("Onbekende kwaliteit.".into());
    }
    if !folder.is_dir() {
        return Err("De map om in op te slaan bestaat niet (meer). Kies een andere map.".into());
    }
    let source = match file {
        Some(path) if path.is_file() => Source::File(path),
        Some(_) => return Err("Dit bestand bestaat niet (meer), of het is een map.".into()),
        None => Source::Url(
            converter::youtube_url(&url.unwrap_or_default())
                .ok_or("Plak een YouTube-link, bijvoorbeeld https://youtu.be/…")?,
        ),
    };
    Ok(jobs.add(source, fmt, height, bitrate, folder))
}

#[tauri::command]
fn list_jobs(jobs: Jobs) -> Vec<View> {
    jobs.views()
}

#[tauri::command]
fn remove_job(jobs: Jobs, id: u32) {
    jobs.remove(id);
}

#[tauri::command]
fn reveal(jobs: Jobs, id: u32) -> Result<(), String> {
    let path = jobs.views().into_iter().find(|v| v.id == id).and_then(|v| v.output);
    match path {
        Some(path) if path.exists() => tauri_plugin_opener::reveal_item_in_dir(path).map_err(|e| e.to_string()),
        _ => Err("Dit bestand is verplaatst of verwijderd.".into()),
    }
}

/// Zonder console zou een fout bij het opstarten onzichtbaar zijn: dan "opent de app niet".
#[cfg(windows)]
fn show_panics() {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "user32")]
    extern "system" {
        fn MessageBoxW(window: isize, text: *const u16, title: *const u16, kind: u32) -> i32;
    }
    let main = std::thread::current().id();
    std::panic::set_hook(Box::new(move |info| {
        eprintln!("{info}");
        if std::thread::current().id() == main {
            let wide = |s: &str| std::ffi::OsStr::new(s).encode_wide().chain([0]).collect::<Vec<u16>>();
            let text = wide(&format!("Kronos Converter kan niet verder. Stuur een foto van deze melding door.\n\n{info}"));
            // SAFETY: beide teksten eindigen op nul en blijven tijdens de aanroep bestaan.
            unsafe { MessageBoxW(0, text.as_ptr(), wide("Kronos Converter").as_ptr(), 0x10) };
        }
    }));
}

fn main() {
    #[cfg(windows)]
    show_panics();
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            app.manage(Queue::new(true)?);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_formats, default_folder, pick_file, pick_folder, start, list_jobs, remove_job, reveal
        ])
        .build(tauri::generate_context!())
        .expect("Kronos Converter kan niet starten")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                if let Some(queue) = app.try_state::<Arc<Queue>>() {
                    queue.shutdown();
                }
            }
        });
}
