//! Audio de referencia: pronunciar la palabra modelo para comparar.
//!
//! En macOS se apoya en la síntesis local del sistema (`say`): sin red, sin
//! disco y sin dependencias nuevas; la voz la genera la máquina. En otras
//! plataformas el backend será TTS local empaquetado (sherpa-onnx con voces
//! Piper/Kokoro, ver docs/PLAN.md §3); mientras tanto devuelve un error
//! claro en vez de fingir que funciona.
//!
//! Privacidad (docs/SEGURIDAD.md): el texto que se habla es la palabra que
//! la persona escribió en la interfaz; nunca sale del proceso ni de la
//! máquina.

use std::process::Command;
use std::sync::OnceLock;

/// Voces inglesas preferidas, en orden (las de mejor calidad conocida en macOS).
const PREFERRED_VOICES: [&str; 4] = ["Samantha", "Alex", "Daniel", "Ava"];

/// Palabras por minuto de habla por defecto: un punto más lento que el
/// default del sistema, porque quien practica necesita separar los fonemas.
pub const DEFAULT_RATE: i32 = 150;
/// Límites del ritmo que se aceptan de la configuración (lo que `say`
/// tolera sin deformar la voz).
pub const MIN_RATE: i32 = 100;
pub const MAX_RATE: i32 = 250;

/// Limita el texto a lo que una palabra o frase de práctica necesita y a
/// caracteres que `say` no interpreta como sintaxis propia. Los saltos de
/// línea y tabuladores se vuelven espacios (no desaparecen: "a\nb" es "a b",
/// no "ab").
pub fn sanitize(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '\'' | '.' | ',' | '-'))
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Voces inglesas disponibles en el sistema, cacheadas.
fn english_voices() -> Result<Vec<String>, String> {
    static VOICES: OnceLock<Result<Vec<String>, String>> = OnceLock::new();
    VOICES
        .get_or_init(|| {
            #[cfg(target_os = "macos")]
            {
                let output = Command::new("/usr/bin/say")
                    .arg("-v")
                    .arg("?")
                    .output()
                    .map_err(|e| format!("No se pudo preguntar por las voces del sistema: {e}"))?;
                let stdout = String::from_utf8_lossy(&output.stdout).to_string();
                // Cada línea: «Nombre    en_US    # comentario»
                let voices: Vec<String> = stdout
                    .lines()
                    .filter_map(|line| {
                        let mut tokens = line.split_whitespace();
                        let name = tokens.next()?;
                        let locale = tokens.next()?;
                        if locale.starts_with("en") {
                            Some(name.to_string())
                        } else {
                            None
                        }
                    })
                    .collect();
                Ok(voices)
            }
            #[cfg(not(target_os = "macos"))]
            {
                Err("El audio de referencia llegará a esta plataforma con TTS local empacado (sherpa-onnx)".to_string())
            }
        })
        .clone()
}

/// Voces inglesas disponibles en el sistema, cacheadas.
pub fn voices() -> Result<Vec<String>, String> {
    english_voices()
}

/// Resuelve la configuración de habla contra lo que el sistema tiene:
/// la voz pedida debe existir en la lista del sistema (nunca se pasa un
/// nombre libre a `say`) y el ritmo se limita a un rango sensato.
pub fn resolve(voice: Option<&str>, rate: Option<i32>, available: &[String]) -> Result<(String, i32), String> {
    let resolved = match voice.map(str::trim).filter(|v| !v.is_empty()) {
        Some(pedida) => {
            if available.iter().any(|v| v == pedida) {
                pedida.to_string()
            } else {
                return Err(format!("La voz «{pedida}» no está instalada en el sistema"));
            }
        }
        None => pick_voice(available)?,
    };
    let rate = rate.unwrap_or(DEFAULT_RATE).clamp(MIN_RATE, MAX_RATE);
    Ok((resolved, rate))
}

/// Elige la voz con la que se hablará: la preferida disponible o la primera
/// inglesa del sistema.
fn pick_voice(voices: &[String]) -> Result<String, String> {
    for preferred in PREFERRED_VOICES {
        if voices.iter().any(|v| v == preferred) {
            return Ok(preferred.to_string());
        }
    }
    voices
        .first()
        .cloned()
        .ok_or_else(|| "No hay ninguna voz inglesa instalada en el sistema".to_string())
}

/// Habla `text` en voz alta con la síntesis local. Bloquea hasta terminar de
/// hablar (el comando lo corre fuera del hilo principal).
///
/// `voice` y `rate` vienen de la configuración de la interfaz; si van
/// ausentes o inválidos se usa la voz preferida y el ritmo por defecto
/// (ver `resolve`).
pub fn speak(text: &str, voice: Option<&str>, rate: Option<i32>) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let clean = sanitize(text);
        if clean.is_empty() {
            return Err("No hay texto que pronunciar".to_string());
        }
        let available = english_voices()?;
        let (voice, rate) = resolve(voice, rate, &available)?;
        // Un guion inicial se interpretaría como opción de `say`
        let text = if clean.starts_with('-') { format!(" {clean}") } else { clean };
        let status = Command::new("/usr/bin/say")
            .arg("-v")
            .arg(&voice)
            .arg("-r")
            .arg(rate.to_string())
            .arg(&text)
            .status()
            .map_err(|e| format!("No se pudo hablar: {e}"))?;
        if status.success() {
            Ok(())
        } else {
            Err("La síntesis de voz del sistema falló".to_string())
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (text, voice, rate);
        Err("El audio de referencia llegará a esta plataforma con TTS local empacado (sherpa-onnx)".to_string())
    }
}

/// ¿Hay síntesis de voz del sistema disponible? La barra de estado la
/// reporta como «TTS listo»; en macOS `say` viene con el sistema.
pub fn available() -> bool {
    std::path::Path::new("/usr/bin/say").exists()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_sintesis_del_sistema_esta_disponible_en_macos() {
        // La app solo corre en macOS, donde `say` es de sistema
        assert!(available());
    }

    #[test]
    fn el_sanitize_deja_solo_lo_que_se_puede_hablar() {
        assert_eq!(sanitize("think"), "think");
        assert_eq!(sanitize("  hola, mundo.  "), "hola, mundo.");
        // Comillas de control y saltos de línea desaparecen
        assert_eq!(sanitize("a\nb\tc"), "a b c");
        assert_eq!(sanitize(""), "");
    }

    #[test]
    fn se_prefera_la_voz_conocida() {
        let voices = vec!["Karen".to_string(), "Samantha".to_string()];
        assert_eq!(pick_voice(&voices).unwrap(), "Samantha");
    }

    #[test]
    fn sin_voces_preferidas_se_usa_la_primera_inglesa() {
        let voices = vec!["Moira".to_string()];
        assert_eq!(pick_voice(&voices).unwrap(), "Moira");
    }

    #[test]
    fn sin_ninguna_voz_es_un_error_claro() {
        let error = pick_voice(&[]).unwrap_err();
        assert!(error.contains("voz inglesa"));
    }

    #[test]
    fn resolve_usa_la_voz_pedida_si_existe() {
        let available = vec!["Samantha".to_string(), "Alex".to_string()];
        let (voice, rate) = resolve(Some("Alex"), Some(160), &available).unwrap();
        assert_eq!(voice, "Alex");
        assert_eq!(rate, 160);
    }

    #[test]
    fn resolve_rechaza_voces_que_no_estan_en_el_sistema() {
        let available = vec!["Samantha".to_string()];
        let error = resolve(Some("Malvoca; rm -rf"), None, &available).unwrap_err();
        assert!(error.contains("no está instalada"));
    }

    #[test]
    fn resolve_sin_voz_usa_la_preferida() {
        let available = vec!["Karen".to_string(), "Samantha".to_string()];
        let (voice, _) = resolve(None, None, &available).unwrap();
        assert_eq!(voice, "Samantha");
        // Una voz vacía o de espacios también cae en la preferida
        let (voice2, _) = resolve(Some("   "), None, &available).unwrap();
        assert_eq!(voice2, "Samantha");
    }

    #[test]
    fn resolve_acota_el_ritmo_a_un_rango_sensato() {
        let available = vec!["Samantha".to_string()];
        assert_eq!(resolve(None, Some(10), &available).unwrap().1, MIN_RATE);
        assert_eq!(resolve(None, Some(999), &available).unwrap().1, MAX_RATE);
        assert_eq!(resolve(None, None, &available).unwrap().1, DEFAULT_RATE);
    }
}