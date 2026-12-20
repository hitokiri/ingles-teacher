#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod align;
mod audio;
mod commands;
mod llm;
mod models;
mod prosody;
mod pronounce;
mod stt;
mod tts;
mod types;

use align::engine::Aligner;
use commands::AudioState;
use std::sync::{Arc, Mutex};
use tauri::{Manager, RunEvent};

fn main() {
    // Los logs de whisper.cpp/ggml se enrutan por el log crate; se les baja la
    // voz a `warn` para que no tapen los nuestros (RUST_LOG=debug los devuelve)
    env_logger::Builder::from_env(
        env_logger::Env::default().default_filter_or(
            "info,whisper_rs::ggml_logging_hook=warn,whisper_rs::whisper_logging_hook=warn",
        ),
    )
    .init();
    whisper_rs::install_logging_hooks();

    tauri::Builder::default()
        .plugin(tauri_plugin_store::Builder::new().build())
        .manage(AudioState::default())
        .manage(Arc::new(stt::WhisperEngine::new()))
        // El alineador forzada se carga perezoso y queda cacheado aquí
        .manage(Mutex::<Option<Arc<Aligner>>>::new(None))
        // El worker del LLM se lanza a la primera conversación y se cachea
        .manage(Arc::new(llm::WorkerManager::default()))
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

            app.manage(models::ModelManager::new(models_dir.clone()));
            // El catálogo de modelos de conversación (el compañero) comparte
            // la carpeta de modelos con los de voz
            app.manage(models::llm::LlmManager::new(models_dir));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::health,
            commands::start_listening,
            commands::list_input_devices,
            commands::stop_listening,
            commands::audio_state,
            commands::recorded_seconds,
            commands::list_models,
            commands::download_model,
            commands::cancel_download,
            commands::select_model,
            commands::delete_model,
            commands::transcribe_last,
            commands::score_pronunciation,
            commands::alignment_status,
            commands::align_pronunciation,
            commands::analyze_prosody,
            commands::speak_reference,
            commands::speak,
            commands::list_tts_voices,
            commands::get_last_recording,
            commands::list_llm_models,
            commands::download_llm_model,
            commands::cancel_llm_download,
            commands::select_llm_model,
            commands::delete_llm_model,
            commands::llm_status,
            commands::llm_chat,
        ])
        .build(tauri::generate_context!())
        .expect("error while running tauri application")
        .run(|app_handle, event| {
            // Al salir hay que liberar el modelo de la GPU ANTES de que el
            // proceso termine: ggml/Metal aborta (GGML_ASSERT sobre los
            // residency sets) si quedan buffers del whisper en vuelo
            if let RunEvent::ExitRequested { .. } = event {
                if let Some(engine) = app_handle.try_state::<Arc<stt::WhisperEngine>>() {
                    engine.shutdown();
                }
                // El worker del LLM se apaga (y se recolecta) para no dejar
                // procesos huérfanos con el modelo en memoria
                if let Some(manager) = app_handle.try_state::<Arc<llm::WorkerManager>>() {
                    manager.shutdown();
                }
            }
        });
}