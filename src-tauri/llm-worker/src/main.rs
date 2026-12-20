//! Worker de inferencia LLM para ingles-teacher (M4 del plan).
//!
//! Proceso aparte de la app a propósito: whisper.cpp (ggml 0.9, en la app) y
//! llama.cpp (ggml 0.26, aquí) vendorizan copias incompatibles de ggml y
//! linkearlas juntas corrompe la memoria en runtime. Cada motor con su ggml.
//!
//! Protocolo con la app: una línea JSON por mensaje en stdin/stdout.
//!
//! ```text
//! → {"cmd":"chat","dir":"<carpeta-modelos>","file":"<modelo elegido, opcional>","system":"...","turns":[{"role":"user","text":"..."}]}
//! → {"cmd":"shutdown"}
//! ← {"ok":true,"text":"...","device":"GPU (Metal)","tokens_per_second":12.3}
//! ← {"ok":false,"error":"..."}
//! ```
//!
//! Los logs van por stderr para no pisar el protocolo de stdout.

mod infer;

use std::io::{BufRead, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};

use infer::{chat, Turn};

#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "lowercase")]
enum Request {
    Chat {
        dir: String,
        /// El .gguf elegido en la interfaz; si falta, se usa el primer .gguf
        /// de `dir` (peticiones antiguas y copias manuales siguen funcionando)
        #[serde(default)]
        file: Option<String>,
        system: String,
        turns: Vec<Turn>,
    },
    Shutdown,
}

#[derive(Serialize)]
struct OkReply {
    ok: bool,
    text: String,
    device: String,
    tokens_per_second: f64,
}

#[derive(Serialize)]
struct ErrReply {
    ok: bool,
    error: String,
}

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut out = stdout.lock();

    for line in stdin.lock().lines() {
        let line = match line {
            Ok(l) => l,
            // EOF: la app se fue; el modelo se libera al terminar el proceso
            Err(e) => {
                log::error!("Error leyendo el protocolo: {e}");
                break;
            }
        };
        if line.trim().is_empty() {
            continue;
        }

        let request: Request = match serde_json::from_str(&line) {
            Ok(r) => r,
            Err(e) => {
                let reply = ErrReply {
                    ok: false,
                    error: format!("Pedido inválido: {e}"),
                };
                if send(&mut out, &reply).is_err() {
                    break;
                }
                continue;
            }
        };

        match request {
            Request::Shutdown => break,
            Request::Chat {
                dir,
                file,
                system,
                turns,
            } => {
                let reply = match chat(
                    Path::new(&dir),
                    file.as_deref().map(Path::new),
                    &system,
                    &turns,
                ) {
                    Ok(r) => serde_json::to_string(&OkReply {
                        ok: true,
                        text: r.text,
                        device: r.device,
                        tokens_per_second: r.tokens_per_second,
                    })
                    .expect("la respuesta se serializa"),
                    Err(e) => serde_json::to_string(&ErrReply { ok: false, error: e })
                        .expect("el error se serializa"),
                };
                if writeln!(out, "{reply}").is_err() || out.flush().is_err() {
                    // La app cerró la tubería: no tiene sentido seguir
                    break;
                }
            }
        }
    }
    // Al salir: liberar el modelo (ggml/Metal exige los residency sets
    // vacíos) y cortar los destructores estáticos con una salida limpia —
    // ggml-metal aborta (GGML_ASSERT) si el proceso termina con buffers en
    // vuelo (mismo caso documentado en el shutdown de whisper, main.rs).
    infer::unload();
    std::process::exit(0);
}

fn send(out: &mut impl Write, reply: &ErrReply) -> Result<(), String> {
    let json = serde_json::to_string(reply).map_err(|e| e.to_string())?;
    writeln!(out, "{json}").map_err(|e| e.to_string())?;
    out.flush().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_protocolo_acepta_chat_y_shutdown() {
        let chat: Request = serde_json::from_str(
            r#"{"cmd":"chat","dir":"/m","system":"s","turns":[{"role":"user","text":"hi"}]}"#,
        )
        .unwrap();
        assert!(matches!(chat, Request::Chat { .. }));

        let shutdown: Request = serde_json::from_str(r#"{"cmd":"shutdown"}"#).unwrap();
        assert!(matches!(shutdown, Request::Shutdown));

        // Sin el campo "file" (peticiones antiguas): el worker usará el
        // primer .gguf del directorio
        let request: Request =
            serde_json::from_str(r#"{"cmd":"chat","dir":"/m","system":"s","turns":[]}"#).unwrap();
        assert!(matches!(request, Request::Chat { file: None, .. }));

        // Pedido basura: error de parseo claro (la app lo reporta)
        assert!(serde_json::from_str::<Request>("{no es json").is_err());
    }

    #[test]
    fn la_respuesta_se_serializa_como_linea_json() {
        let ok = serde_json::to_string(&OkReply {
            ok: true,
            text: "Hi!".into(),
            device: "GPU (Metal)".into(),
            tokens_per_second: 12.5,
        })
        .unwrap();
        assert!(ok.contains("\"ok\":true"));
        assert!(ok.contains("GPU (Metal)"));
        // Una sola línea: el protocolo lo exige
        assert!(!ok.contains('\n'));

        let err = serde_json::to_string(&ErrReply {
            ok: false,
            error: "falta el modelo".into(),
        })
        .unwrap();
        assert!(err.contains("\"ok\":false"));
        assert!(err.contains("falta el modelo"));
    }
}