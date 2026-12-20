//! Scoring de pronunciación (Fase 1, docs/PLAN.md §5).
//!
//! Compara la palabra objetivo con lo que el reconocimiento de voz escuchó:
//! fonemiza con el diccionario CMU incrustado, aplica la matriz de
//! confusiones típicas es->en y devuelve score 0-100 + veredicto +
//! como máximo 2 correcciones con consejo articular. Todo local y offline.

pub mod dict;
mod phones;
mod score;

pub use score::{score, PronunciationScore};