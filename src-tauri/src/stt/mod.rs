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

    /// Libera el modelo de la GPU antes de que el proceso termine.
    ///
    /// ggml/Metal exige que todos los buffers se liberen antes de que el
    /// dispositivo se destructore al salir del proceso; si no, aborta con
    /// `GGML_ASSERT([rsets->data count] == 0)`. El contexto vive en el estado
    /// gestionado de Tauri, que nadie suelta al hacer `exit()`: hay que
    /// soltarlo a mano. Su `Drop` llama a `whisper_free`.
    pub fn shutdown(&self) {
        // Se saca del cache (soltando el lock) y se suelta fuera: el Drop del
        // contexto corre al final de esta sentencia
        let cached = self.cached.lock().ok().and_then(|mut cache| cache.take());
        drop(cached);
        log::info!("Modelo de reconocimiento liberado");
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

    /// Necesita el modelo descargado (~487 MB). Se corre a mano:
    ///   cargo test -- --ignored
    ///
    /// Verifica que tras `shutdown()` el proceso puede salir sin que ggml/Metal
    /// aborte en sus destructores estaticos (el crash de los residency sets:
    /// GGML_ASSERT([rsets->data count] == 0) al cerrar la app).
    #[test]
    #[ignore]
    fn liberar_el_modelo_permitir_una_salida_limpia() {
        let home = std::env::var("HOME").unwrap_or_default();
        let model = std::path::Path::new(&home)
            .join("Library/Application Support/com.ingles.teacher/models/ggml-small.en.bin");
        if !model.is_file() {
            eprintln!("Sin modelo descargado; prueba omitida");
            return;
        }

        let engine = WhisperEngine::new();
        // 1 segundo de silencio: basta para cargar el modelo y decodificar
        let samples = vec![0.0f32; 16_000];
        let _ = engine.transcribe(&model, &samples, "en");

        engine.shutdown();
        // Si el modelo siguiera vivo, el proceso abortaria al salir (aqui)
    }
}