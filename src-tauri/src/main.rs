#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod commands;
mod types;

use commands::AudioState;
use std::sync::Mutex;
use tauri::Manager;

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    tauri::Builder::default()
        .plugin(tauri_plugin_store::Builder::new().build())
        .manage(AudioState(Mutex::new(None)))
        .setup(|app| {
            // Los modelos (STT, LLM, voces) viviran en <app_data_dir>/models, como en Handy
            // y en matematicas-teacher. Aqui solo se prepara el directorio.
            if let Ok(dir) = app.path().app_data_dir() {
                let models = dir.join("models");
                if let Err(e) = std::fs::create_dir_all(&models) {
                    log::error!("No se pudo crear el directorio de modelos: {}", e);
                }
                log::info!(
                    "ingles-teacher {} arranco (modelos en {})",
                    env!("CARGO_PKG_VERSION"),
                    models.display()
                );
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::health,
            commands::start_listening,
            commands::stop_listening,
            commands::audio_state,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}