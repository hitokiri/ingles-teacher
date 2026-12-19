//! Tipos compartidos entre el backend y el frontend.

use serde::Serialize;

/// Estado de los motores de voz cargados en memoria.
#[derive(Debug, Clone, Serialize)]
pub struct AudioStatus {
    /// Motor de reconocimiento de voz (STT)
    pub stt: bool,
    /// Motor de sintesis de voz (TTS)
    pub tts: bool,
}

/// Respuesta del comando `health`.
#[derive(Debug, Clone, Serialize)]
pub struct Health {
    pub ok: bool,
    pub version: String,
    pub os: String,
    pub arch: String,
    pub audio: AudioStatus,
}