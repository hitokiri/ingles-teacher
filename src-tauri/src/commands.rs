//! Comandos expuestos al frontend.

use crate::{audio, types::Health};

/// Salud del backend: version, plataforma y que motores de voz hay cargados.
#[tauri::command]
pub fn health() -> Health {
    Health {
        ok: true,
        version: env!("CARGO_PKG_VERSION").to_string(),
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        audio: audio::status(),
    }
}