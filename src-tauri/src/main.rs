#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod commands;
mod models;
mod stt;
mod types;

use commands::AudioState;
use std::sync::Arc;
use tauri::Manager;

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    tauri::Builder::default()
        .plugin(tauri_plugin_store::Builder::new().build())
        .manage(AudioState::default())
        .manage(Arc::new(stt::WhisperEngine::new()))
        .setup(|app| {
            // Los modelos (whisper, LLM, voces) viven en <app_data_dir>/models
            let models_dir = app
                .path()
                .app_data_dir()
                .map(|dir| dir.join("models"))
                .unwrap_or_else(|_| std::env::temp_dir().join("ingles-teacher-models"));

            if let Err(e) = std::fs::create_dir_all(&models_dir) {
                log::error!("No se pudo crear el directorio de modelos: {}", e);
            }
            log::info!(
                "ingles-teacher {} arranco (modelos en {})",
                env!("CARGO_PKG_VERSION"),
                models_dir.display()
            );

            app.manage(models::ModelManager::new(models_dir));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::health,
            commands::start_listening,
            commands::stop_listening,
            commands::audio_state,
            commands::recorded_seconds,
            commands::list_models,
            commands::download_model,
            commands::cancel_download,
            commands::select_model,
            commands::delete_model,
            commands::transcribe_last,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}