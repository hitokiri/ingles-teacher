//! Comandos expuestos al frontend.

use std::sync::Mutex;

use tauri::{AppHandle, Emitter, State};

use crate::audio::{
    capture::{Recorder, RecordingState, STATE_EVENT},
    status as audio_status,
};
use crate::types::Health;

/// Estado compartido de la grabación: `None` cuando no se está escuchando.
#[derive(Default)]
pub struct AudioState(pub Mutex<Option<Recorder>>);

/// Salud del backend: versión, plataforma y qué motores de voz hay cargados.
#[tauri::command]
pub fn health() -> Health {
    Health {
        ok: true,
        version: env!("CARGO_PKG_VERSION").to_string(),
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        audio: audio_status(),
    }
}

/// Empieza a escuchar el micrófono. Emite `recording-state` y `audio-level`.
#[tauri::command]
pub fn start_listening(app: AppHandle, state: State<'_, AudioState>) -> Result<RecordingState, String> {
    let mut guard = state.0.lock().map_err(|_| "El estado de audio está bloqueado".to_string())?;
    if guard.is_some() {
        return Err("Ya se está escuchando".to_string())
    }

    let recorder = Recorder::start(app.clone())?;
    let info = recorder.state();
    *guard = Some(recorder);

    let _ = app.emit(STATE_EVENT, &info);
    Ok(info)
}

/// Detiene la escucha y libera el micrófono.
#[tauri::command]
pub fn stop_listening(app: AppHandle, state: State<'_, AudioState>) -> Result<(), String> {
    let recorder = state
        .0
        .lock()
        .map_err(|_| "El estado de audio está bloqueado".to_string())?
        .take();

    match recorder {
        Some(recorder) => {
            recorder.stop();
            let _ = app.emit(STATE_EVENT, &RecordingState::stopped());
            Ok(())
        }
        None => Err("No se está escuchando".to_string()),
    }
}

/// Si en este momento se está escuchando.
#[tauri::command]
pub fn audio_state(state: State<'_, AudioState>) -> bool {
    state.0.lock().map(|guard| guard.is_some()).unwrap_or(false)
}