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
            // Whisper anota el audio sin voz con etiquetas (`[BLANK_AUDIO]`,
            // `[MUSIC]`, `[APPLAUSE]`…): no son lo que se dijo y mandarlos al
            // compañero descarrila la charla. Se quitan; si el segmento no
            // queda con nada, se descarta entero.
            let stripped = strip_non_speech_tags(&segment.to_string());
            let part = stripped.trim();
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

/// Quita las etiquetas de audio sin voz que Whisper inserta en el texto, del
/// estilo `[BLANK_AUDIO]`, `[MUSIC]` o `[APPLAUSE]`: entre corchetes y sólo
/// mayúsculas, guiones bajos y espacios. Lo que no sea una etiqueta (p. ej.
/// `[note]` en minúsculas) se deja intacto.
fn strip_non_speech_tags(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('[') {
        let Some(close_offset) = rest[open + 1..].find(']') else {
            // Sin corchete de cierre: lo que queda no tiene etiqueta
            out.push_str(rest);
            return out;
        };
        let tag = &rest[open + 1..open + 1 + close_offset];
        let is_tag = !tag.is_empty()
            && tag
                .chars()
                .all(|c| c.is_ascii_uppercase() || c == '_' || c == ' ');
        out.push_str(&rest[..open]);
        if is_tag {
            rest = &rest[open + 1 + close_offset + 1..];
        } else {
            // No es etiqueta: se conserva el `[` y se sigue después
            out.push('[');
            rest = &rest[open + 1..];
        }
    }
    out.push_str(rest);
    out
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

    #[test]
    fn las_etiquetas_de_audio_sin_voz_se_eliminan() {
        // El caso que descarrilaba la charla: Whisper devuelve [BLANK_AUDIO]
        // cuando el turno no tenía voz útil; no debe llegar como texto. El
        // helper quita la etiqueta y quien llama recorta (acá se ve el contrato)
        assert_eq!(strip_non_speech_tags("[BLANK_AUDIO]"), "");
        assert!(strip_non_speech_tags("  [BLANK_AUDIO]  ").trim().is_empty());
        assert_eq!(strip_non_speech_tags("[MUSIC][APPLAUSE]"), "");

        // Lo hablado de verdad se queda intacto
        assert_eq!(strip_non_speech_tags("I like coffee"), "I like coffee");

        // Un corchete que no es etiqueta (minúsculas) se conserva
        assert_eq!(strip_non_speech_tags("a [note] b"), "a [note] b");

        // Una etiqueta en medio se quita y lo demás sobrevive
        let middle = strip_non_speech_tags("Hello [MUSIC] world");
        assert!(!middle.contains("MUSIC"));
        assert!(middle.contains("Hello"));
        assert!(middle.contains("world"));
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