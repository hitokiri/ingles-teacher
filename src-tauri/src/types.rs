//! Tipos compartidos entre el backend y el frontend.

use serde::Serialize;

/// Disponibilidad real de los motores de voz (lo que el usuario puede usar
/// ahora, no «qué está cargado en memoria»: los modelos se cargan y liberan
/// bajo demanda).
#[derive(Debug, Clone, Serialize)]
pub struct AudioStatus {
    /// Hay un modelo de reconocimiento de voz descargado y activo: la app
    /// puede transcribir (STT)
    pub stt: bool,
    /// Hay síntesis de voz del sistema (`say`): la app puede leer en voz
    /// alta (TTS)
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