//! Reconocimiento de voz con whisper.cpp (crate `whisper-rs`).
//!
//! Recibe PCM mono a 16 kHz (lo produce `audio::capture`) y devuelve texto con
//! fragmentos y tiempos. El modelo se queda cargado entre transcripciones porque
//! abrirlo cuesta bastante.

use std::path::Path;
use std::sync::Mutex;

use serde::Serialize;
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

/// Fragmento de audio con su texto
#[derive(Debug, Clone, Serialize)]
pub struct Segment {
    /// Inicio en segundos
    pub start: f64,
    /// Fin en segundos
    pub end: f64,
    pub text: String,
}

/// Resultado de transcribir una grabacion
#[derive(Debug, Clone, Serialize)]
pub struct Transcription {
    pub text: String,
    pub segments: Vec<Segment>,
}

/// Motor con el contexto del modelo en memoria.
pub struct WhisperEngine {
    cached: Mutex<Option<(String, WhisperContext)>>,
}

impl WhisperEngine {
    pub fn new() -> Self {
        Self {
            cached: Mutex::new(None),
        }
    }

    /// Transcribe audio mono a 16 kHz. `language` es el idioma que se va a hablar
    /// (por defecto "en": la app es para practicar ingles).
    pub fn transcribe(&self, model_path: &Path, samples: &[f32], language: &str) -> Result<Transcription, String> {
        if samples.is_empty() {
            return Err("No hay audio para transcribir".to_string())
        }

        let key = model_path.to_string_lossy().to_string();
        let mut cache = self
            .cached
            .lock()
            .map_err(|_| "El motor de reconocimiento esta ocupado".to_string())?;

        let needs_load = cache.as_ref().map(|(path, _)| *path != key).unwrap_or(true);
        if needs_load {
            log::info!("Cargando el modelo de reconocimiento de voz");
            let context = WhisperContext::new_with_params(model_path, WhisperContextParameters::default())
                .map_err(|e| format!("No se pudo cargar el modelo: {e}"))?;
            *cache = Some((key, context));
        }

        let context = &cache.as_ref().expect("el contexto acaba de cargarse").1;
        let mut state = context
            .create_state()
            .map_err(|e| format!("No se pudo preparar el modelo: {e}"))?;

        let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        params.set_language(Some(language));
        // Nada de salida por consola: todo se devuelve como datos
        params.set_print_special(false);
        params.set_print_progress(false);
        params.set_print_realtime(false);
        params.set_print_timestamps(false);
        params.set_n_threads(threads());

        state
            .full(params, samples)
            .map_err(|e| format!("No se pudo transcribir el audio: {e}"))?;

        let mut text = String::new();
        let mut segments = Vec::new();

        for segment in state.as_iter() {
            let part = segment.to_string();
            let part = part.trim();
            if part.is_empty() {
                continue
            }
            if !text.is_empty() {
                text.push(' ')
            }
            text.push_str(part);
            segments.push(Segment {
                // Los tiempos vienen en centesimas de segundo
                start: segment.start_timestamp() as f64 / 100.0,
                end: segment.end_timestamp() as f64 / 100.0,
                text: part.to_string(),
            });
        }

        Ok(Transcription { text, segments })
    }
}

/// Hilos para la inferencia: ni todos (satura) ni uno (va lento)
fn threads() -> i32 {
    std::thread::available_parallelism()
        .map(|n| n.get() as i32)
        .unwrap_or(4)
        .clamp(1, 8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn los_hilos_quedan_dentro_de_un_rango_sensato() {
        let value = threads();
        assert!((1..=8).contains(&value));
    }

    #[test]
    fn sin_audio_no_se_transcribe() {
        let engine = WhisperEngine::new();
        let missing = std::path::Path::new("/no/existe/modelo.bin");

        let error = engine.transcribe(missing, &[], "en").unwrap_err();
        assert!(error.contains("No hay audio"));
    }
}