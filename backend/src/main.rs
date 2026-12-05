#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use rss_deck::db::Database;
use std::{error::Error, io::Write, process::ExitCode};
use tauri::Manager;

async fn initialize(app: &tauri::AppHandle) -> Result<(), Box<dyn Error + Send + Sync>> {
    let database = Database::open(app.path().app_data_dir()?).await?;
    app.manage(database);
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| std::io::Error::other("main window not found"))?;
    window.show()?;
    Ok(())
}

fn main() -> ExitCode {
    let result = tauri::Builder::default()
        .setup(|app| {
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                if let Err(error) = initialize(&handle).await {
                    let message = format!("RSS Deck initialization failed: {error}");
                    eprintln!("{message}");
                    let log_directory = handle.path().app_log_dir();
                    let logged = tauri::async_runtime::spawn_blocking(move || {
                        let directory = log_directory?;
                        std::fs::create_dir_all(&directory)?;
                        let mut file = std::fs::OpenOptions::new()
                            .create(true)
                            .append(true)
                            .open(directory.join("startup-error.log"))?;
                        writeln!(file, "{:?} {message}", std::time::SystemTime::now())?;
                        Ok::<_, Box<dyn Error + Send + Sync>>(())
                    })
                    .await;
                    match logged {
                        Ok(Ok(())) => {}
                        other => eprintln!("Failed to write startup error log: {other:?}"),
                    }
                    handle.exit(1);
                }
            });
            Ok(())
        })
        .run(tauri::generate_context!());
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Failed to run RSS Deck: {error}");
            ExitCode::FAILURE
        }
    }
}
