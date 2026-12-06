#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use rss_deck::db::Database;
use std::{error::Error, io::Write, process::ExitCode};
use tauri::Manager;

async fn initialize(app: &tauri::AppHandle) -> Result<(), Box<dyn Error + Send + Sync>> {
    let database = Database::open(app.path().app_data_dir()?).await?;
    let last_updated_at = database.with_connection(|connection| {
        Ok(connection.query_row(
            "SELECT CAST(unixepoch(MAX(last_fetched_at), 'subsec') * 1000 AS INTEGER) FROM feeds",
            [],
            |row| row.get(0),
        )?)
    }).await?;
    app.manage(database);
    app.manage(rss_deck::feeds::refresh::RefreshState::new(last_updated_at)?);
    // Create the webview only after state is ready for its first IPC request.
    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|window| window.label == "main")
        .ok_or_else(|| std::io::Error::other("main window configuration not found"))?;
    let window = tauri::WebviewWindowBuilder::from_config(app, config)?.build()?;
    window.show()?;
    tauri::async_runtime::spawn(rss_deck::feeds::refresh::run_automatic_refresh(app.clone()));
    Ok(())
}

fn main() -> ExitCode {
    let result = tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            rss_deck::decks::commands::list_decks,
            rss_deck::decks::commands::create_deck,
            rss_deck::decks::commands::rename_deck,
            rss_deck::decks::commands::delete_deck,
            rss_deck::decks::commands::reorder_decks,
            rss_deck::feeds::list_deck_feeds,
            rss_deck::feeds::add_deck_feed,
            rss_deck::feeds::remove_deck_feed,
            rss_deck::feeds::refresh::refresh_feeds,
            rss_deck::feeds::refresh::get_refresh_status,
            rss_deck::articles::list_deck_articles,
            rss_deck::articles::open_article_url,
        ])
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
