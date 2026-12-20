//! Pipeline de audio: captura, VAD y motores de voz.
//!
//! Fase 0 del plan (docs/PLAN.md §4): la captura real con `cpal` y los motores
//! sherpa-onnx / whisper llegan en el spike. Aqui vive la configuracion y el
//! contrato de los parametros de audio para que frontend y backend hablen lo mismo.

// Las constantes y el enum se consumen en el spike de audio; por ahora documentan el contrato.
#![allow(dead_code)]

pub mod capture;
pub mod wav;

use crate::types::AudioStatus;

/// Frecuencia de trabajo del pipeline (la que piden tanto sherpa-onnx como whisper).
pub const SAMPLE_RATE: u32 = 16_000;
/// Mono: el reconocimiento de voz no se beneficia de canales separados.
pub const CHANNELS: u16 = 1;
/// Tamano de chunk para el streaming (~32 ms a 16 kHz).
pub const CHUNK_SAMPLES: usize = 512;

/// Silencio continuo que cierra un turno de habla.
pub const END_OF_TURN_SILENCE_MS: u64 = 700;
/// Habla minima para considerar un turno valido.
pub const MIN_TURN_MS: u64 = 200;
/// Duracion maxima de un turno (se corta y se transcribe igual).
pub const MAX_TURN_MS: u64 = 20_000;

/// Motores de reconocimiento soportados (docs/PLAN.md §4.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SttEngine {
    /// Streaming de sherpa-onnx (Zipformer EN): baja latencia, para conversacion.
    #[default]
    SherpaOnnx,
    /// whisper.cpp por lotes: mas preciso, para calificar pronunciacion.
    Whisper,
}

/// Estado de los motores: al inicio de la app nada esta cargado.
pub fn status() -> AudioStatus {
    AudioStatus { stt: false, tts: false }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_chunk_de_streaming_dura_una_tresima_de_segundo() {
        let millis = CHUNK_SAMPLES as u64 * 1000 / u64::from(SAMPLE_RATE);
        assert_eq!(millis, 32);
    }

    #[test]
    fn el_motor_por_defecto_es_el_de_baja_latencia() {
        assert_eq!(SttEngine::default(), SttEngine::SherpaOnnx);
    }
}