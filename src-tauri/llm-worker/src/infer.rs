//! Inferencia LLM local con llama.cpp (M4 del plan, §10).
//!
//! Vive en el worker a propósito: whisper.cpp (en la app) y llama.cpp (aquí)
//! vendorizan copias incompatibles de ggml (0.9 vs 0.26) y linkearlas en un
//! solo binario hace que un motor llame al ggml del otro → corrupción de
//! memoria en runtime. Proceso aparte = cada uno con su ggml, sin colisión.
//!
//! En macOS llama.cpp se enlaza estático con Metal (ggml-metal del propio
//! binario del worker): inferencia 100 % nativa, sin wasm ni WebGPU.

use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Instant, UNIX_EPOCH};

use llama_cpp_2::context::params::LlamaContextParams;
use llama_cpp_2::llama_backend::LlamaBackend;
use llama_cpp_2::llama_batch::LlamaBatch;
use llama_cpp_2::model::params::LlamaModelParams;
use llama_cpp_2::model::{LlamaChatMessage, LlamaChatTemplate, LlamaModel};
use llama_cpp_2::sampling::LlamaSampler;
use llama_cpp_2::token::logit_bias::LlamaLogitBias;
use llama_cpp_2::token::LlamaToken;
use llama_cpp_2::vocab::LlamaVocab;
use serde::{Deserialize, Serialize};

/// Contexto máximo: una conversación de práctica no necesita 8k.
const N_CTX: u32 = 4096;
const N_BATCH: usize = 1024;
/// Respuestas del compañero: cortas (2-4 frases). El presupuesto sólo
/// acota la repetición patológica; el razonamiento ya no se lo come porque
/// los tokens de `<think>` quedan vetados en el muestreo.
const MAX_NEW_TOKENS: usize = 512;
/// Turnos que se conservan como máximo al armar el prompt (la app también
/// recorta; esto es la red de seguridad del contexto).
const MAX_TURNS: usize = 16;

/// Un turno de la conversación (lo que la app manda por el protocolo).
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Turn {
    /// "user" (quien practica) o "assistant" (el compañero)
    pub role: String,
    pub text: String,
}

/// Respuesta generada, con el hardware donde corrió.
#[derive(Debug, Clone, Serialize)]
pub struct Reply {
    pub text: String,
    /// "GPU (Metal)" o "CPU"
    pub device: String,
    pub tokens_per_second: f64,
}

struct Loaded {
    path: PathBuf,
    model: LlamaModel,
    device: String,
}

static BACKEND: OnceLock<LlamaBackend> = OnceLock::new();
/// Modelo cargado en memoria (se reutiliza entre peticiones)
static LOADED: Mutex<Option<Loaded>> = Mutex::new(None);

fn backend() -> Result<&'static LlamaBackend, String> {
    if let Some(b) = BACKEND.get() {
        return Ok(b);
    }
    // Solo un hilo inicializa (dos peticiones pueden llegar a la vez)
    static INIT: Mutex<()> = Mutex::new(());
    let _init = INIT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(b) = BACKEND.get() {
        return Ok(b);
    }
    // llama.cpp por defecto imprime tiempos por token en stderr: se apaga
    // (los logs del worker van por stderr, no pisan el protocolo de stdout)
    llama_cpp_2::send_logs_to_tracing(llama_cpp_2::LogOptions::default().with_logs_enabled(false));
    // En macOS llama.cpp se enlaza estático: Metal y CPU vienen dentro del binario
    let b = LlamaBackend::init().map_err(|e| format!("No se pudo iniciar llama.cpp: {e}"))?;
    Ok(BACKEND.get_or_init(|| b))
}

/// Primer `.gguf` del directorio (orden alfabético), ignorando los
/// proyectores de visión (`mmproj*`), que no son modelos de texto.
pub fn find_model(dir: &Path) -> Option<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension().and_then(|x| x.to_str()) == Some("gguf")
                && !p
                    .file_name()
                    .and_then(|x| x.to_str())
                    .unwrap_or("")
                    .starts_with("mmproj")
        })
        .collect();
    found.sort_by_key(|p| {
        p.file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default()
    });
    found.into_iter().next()
}

fn threads() -> i32 {
    std::thread::available_parallelism()
        .map(|n| n.get() as i32)
        .unwrap_or(4)
}

/// Libera el modelo de memoria. ggml/Metal aborta al terminar el proceso si
/// quedan buffers/residency sets en vuelo (el mismo caso que el shutdown de
/// whisper en la app); el worker lo llama antes de salir.
pub fn unload() {
    if let Ok(mut guard) = LOADED.lock() {
        *guard = None;
    }
}

/// Valida roles y descarta textos vacíos; devuelve los turnos en orden.
fn validate_turns(turns: &[Turn]) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    for t in turns {
        match t.role.as_str() {
            "user" | "assistant" => {}
            other => return Err(format!("Rol de mensaje desconocido: {other}")),
        }
        if !t.text.trim().is_empty() {
            out.push((t.role.clone(), t.text.clone()));
        }
    }
    Ok(out)
}

/// Conserva como mucho los últimos `MAX_TURNS` turnos.
fn clip_turns(turns: &[(String, String)]) -> &[(String, String)] {
    if turns.len() <= MAX_TURNS {
        turns
    } else {
        &turns[turns.len() - MAX_TURNS..]
    }
}

/// Carga el modelo si no es el que ya está en memoria (bloqueante).
fn ensure_loaded(guard: &mut Option<Loaded>, path: &Path) -> Result<(), String> {
    if matches!(guard, Some(l) if l.path == path) {
        return Ok(());
    }
    *guard = None; // liberar el anterior antes de cargar el nuevo
    if !path.is_file() {
        return Err(format!("El modelo ya no está en {}", path.display()));
    }
    log::info!("Cargando el modelo de conversación {}", path.display());
    let backend = backend()?;
    // Primero todo a la GPU (en Apple Silicon la memoria es compartida);
    // si fallara, se reintenta en CPU para no dejar al usuario sin compañero.
    let gpu = LlamaModelParams::default().with_n_gpu_layers(u32::MAX);
    match LlamaModel::load_from_file(backend, path, &gpu) {
        Ok(model) => {
            *guard = Some(Loaded {
                path: path.to_path_buf(),
                model,
                device: "GPU (Metal)".to_string(),
            });
        }
        Err(e) => {
            log::warn!("La carga en GPU falló, se intenta en CPU: {e}");
            let cpu = LlamaModelParams::default().with_n_gpu_layers(0);
            let model = LlamaModel::load_from_file(backend, path, &cpu)
                .map_err(|e| format!("No se pudo cargar el modelo {}: {e}", path.display()))?;
            *guard = Some(Loaded {
                path: path.to_path_buf(),
                model,
                device: "CPU".to_string(),
            });
        }
    }
    Ok(())
}

/// Arma el prompt con la plantilla de chat del propio GGUF (como llama-server);
/// si no la tuviera, se usa chatml.
fn render_prompt(model: &LlamaModel, messages: &[(String, String)]) -> Result<String, String> {
    let chat: Vec<LlamaChatMessage> = messages
        .iter()
        .map(|(role, content)| {
            LlamaChatMessage::new(role.clone(), content.clone())
                .map_err(|e| format!("Mensaje de chat inválido: {e}"))
        })
        .collect::<Result<_, _>>()?;
    let tmpl = model
        .chat_template(None)
        .unwrap_or_else(|_| LlamaChatTemplate::new("chatml").expect("la plantilla chatml existe"));
    model
        .apply_chat_template(&tmpl, &chat, true)
        .map_err(|e| format!("No se pudo armar el prompt: {e}"))
}

/// Limpia la respuesta cruda del modelo. Los Qwen híbridos pueden "restartear"
/// su razonamiento interno (`<think>...</think>`) aun en modo no-pensante;
/// aquí se conserva solo lo que viene después del último cierre. Devuelve
/// `None` si no hay respuesta utilizable (puro razonamiento truncado por el
/// presupuesto, o vacío) para que `chat` reintente con otra semilla.
fn clean_response(raw: &str) -> Option<String> {
    let text = match raw.rfind("</think>") {
        Some(end) => &raw[end + "</think>".len()..],
        // Sin cierre y empieza con la etiqueta de razonamiento: el modelo se
        // quedó pensando hasta agotar el presupuesto; no hay respuesta.
        None if raw.trim_start().starts_with("<think>") => return None,
        None => raw,
    };
    let text = text.trim();
    if text.is_empty() {
        None
    } else {
        Some(text.to_string())
    }
}

/// Tokens que se veta muestrear: las etiquetas de razonamiento de los modelos
/// Qwen híbridos. Medido con Qwen3.5-2B, aun en modo no-pensante el modelo
/// reentra en `<think>` en ~1 de cada 2 intentos y se come el presupuesto;
/// con el logit en -inf (el mismo valor que llama.cpp usa para tokens
/// suprimidos) se le fuerza a responder directo. Si la etiqueta no fuera un
/// token único del vocabulario no podría vetarse y quedaría la reintento
/// como red de seguridad.
fn thinking_bias(vocab: &LlamaVocab<'_>) -> Vec<LlamaLogitBias> {
    let mut biases = Vec::new();
    if std::env::var("LLM_NO_BIAS").is_ok() {
        return biases; // A/B temporal
    }
    for tag in ["<think>", "</think>"] {
        match vocab.tokenize(tag.as_bytes(), false, true).as_slice() {
            [single] => biases.push(LlamaLogitBias::new(*single, f32::NEG_INFINITY)),
            _ => log::warn!("La etiqueta {tag} no es un token único; no se puede vetar"),
        }
    }
    biases
}

/// Un intento de generación: contexto nuevo, prompt evaluado y muestreo hasta
/// el presupuesto (o EOG). Devuelve el texto crudo y las tokens/seg.
fn generate_once(
    model: &LlamaModel,
    tokens: &[LlamaToken],
    seed: u32,
) -> Result<(String, f64), String> {
    let vocab = model.vocab();
    let params = LlamaContextParams::default()
        .with_n_ctx(NonZeroU32::new(N_CTX))
        .with_n_batch(N_BATCH as u32)
        .with_n_ubatch(N_BATCH as u32)
        .with_n_threads(threads())
        .with_n_threads_batch(threads());
    let mut ctx = model
        .new_context(backend()?, params)
        .map_err(|e| format!("No se pudo crear el contexto del modelo: {e}"))?;

    // Evaluar el prompt por lotes
    let mut pos: i32 = 0;
    for chunk_start in (0..tokens.len()).step_by(N_BATCH) {
        let chunk = &tokens[chunk_start..(chunk_start + N_BATCH).min(tokens.len())];
        let mut batch = LlamaBatch::new(chunk.len(), 1);
        for (i, t) in chunk.iter().enumerate() {
            let p = chunk_start + i;
            batch
                .add(*t, p as i32, &[0], p == tokens.len() - 1)
                .map_err(|e| format!("No se pudo procesar el prompt: {e}"))?;
        }
        ctx.decode(&mut batch)
            .map_err(|e| format!("No se pudo procesar el prompt: {e}"))?;
        pos = tokens.len() as i32;
    }

    // Generar: etiquetas de razonamiento vetadas en el muestreo (ver
    // thinking_bias); temperatura baja-media (a 0.7 el modelo de 2B se
    // distrae o responde en español), semilla variable (cada respuesta
    // distinta, como una conversación real)
    let biases = thinking_bias(&vocab);
    let mut sampler = LlamaSampler::chain_simple([
        LlamaSampler::logit_bias(model.n_vocab(), &biases),
        LlamaSampler::top_k(40),
        LlamaSampler::top_p(0.9, 1),
        LlamaSampler::temp(0.5),
        LlamaSampler::dist(seed),
    ]);
    let mut out: Vec<u8> = Vec::new();
    let started = Instant::now();
    let mut generated = 0usize;
    let budget = MAX_NEW_TOKENS.min((N_CTX as i32 - pos).max(0) as usize);
    for _ in 0..budget {
        let tok = sampler.sample(&ctx, -1);
        if vocab.is_eog(tok) {
            break;
        }
        out.extend(vocab.token_to_piece(tok, false, None));
        generated += 1;
        let mut batch = LlamaBatch::new(1, 1);
        batch
            .add(tok, pos, &[0], true)
            .map_err(|e| format!("No se pudo generar la respuesta: {e}"))?;
        pos += 1;
        ctx.decode(&mut batch)
            .map_err(|e| format!("No se pudo generar la respuesta: {e}"))?;
    }
    let secs = started.elapsed().as_secs_f64();
    let tokens_per_second = if secs > 0.0 { generated as f64 / secs } else { 0.0 };
    if std::env::var("LLM_DEBUG_RAW").is_ok() {
        eprintln!(
            "[raw] generated={generated} {:?}",
            String::from_utf8_lossy(&out)
        );
    }
    Ok((String::from_utf8_lossy(&out).into_owned(), tokens_per_second))
}

/// Intentos máximos de generación: red de seguridad para cuando el modelo no
/// produce respuesta utilizable (el veto de `<think>` debería hacerlo raro);
/// con otra semilla suele responder directo.
const MAX_ATTEMPTS: u32 = 3;

/// Responde como compañero dados los turnos previos (bloqueante).
///
/// `file` es el `.gguf` elegido en la interfaz (la app lo resuelve desde su
/// catálogo); si no viene, se usa el primer `.gguf` de `dir` — compatibilidad
/// con peticiones antiguas y con modelos copiados a mano.
pub fn chat(
    dir: &Path,
    file: Option<&Path>,
    system: &str,
    turns: &[Turn],
) -> Result<Reply, String> {
    let path = match file {
        Some(f) if f.is_file() => f.to_path_buf(),
        Some(f) => {
            return Err(format!(
                "El modelo de conversación elegido ya no está en {}",
                f.display()
            ))
        }
        None => find_model(dir).ok_or_else(|| {
            format!(
                "Falta el modelo de conversación: descárgalo en la app \
                 (Configuración → «Modelo de conversación») o copia un archivo \
                 .gguf en {}",
                dir.display()
            )
        })?,
    };
    let valid = validate_turns(turns)?;
    if valid.is_empty() {
        return Err("Escribe algo primero".to_string());
    }

    let mut guard = LOADED
        .lock()
        .map_err(|_| "El motor de conversación está ocupado".to_string())?;
    ensure_loaded(&mut guard, &path)?;
    let loaded = guard.as_ref().expect("el modelo ya se cargó");
    let model = &loaded.model;

    let mut messages: Vec<(String, String)> = vec![("system".to_string(), system.to_string())];
    messages.extend(clip_turns(&valid).iter().cloned());
    let prompt = render_prompt(model, &messages)?;

    let tokens = model.vocab().tokenize(prompt.as_bytes(), false, true);
    if tokens.len() >= N_CTX as usize {
        return Err("La conversación es demasiado larga; empieza una nueva".to_string());
    }

    for attempt in 1..=MAX_ATTEMPTS {
        let seed = UNIX_EPOCH.elapsed().map(|d| d.as_nanos() as u32).unwrap_or(1234);
        let (raw, tokens_per_second) = generate_once(model, &tokens, seed)?;
        match clean_response(&raw) {
            Some(text) => {
                return Ok(Reply {
                    text,
                    device: loaded.device.clone(),
                    tokens_per_second,
                })
            }
            None => log::warn!(
                "Intento {attempt}/{MAX_ATTEMPTS}: el compañero se distrajo pensando; \
                 se reintenta con otra semilla"
            ),
        }
    }
    Err("El compañero se distrajo pensando y no terminó; intenta de nuevo".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ingles-llm-worker-test-{name}-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn find_model_elige_el_gguf_de_texto_e_ignora_mmproj() {
        let dir = temp_dir("find");
        std::fs::write(dir.join("mmproj-modelo.gguf"), b"x").unwrap();
        std::fs::write(dir.join("notas.txt"), b"x").unwrap();
        std::fs::write(dir.join("Qwen3.5-2B-Q4_K_M.gguf"), b"x").unwrap();
        assert_eq!(
            find_model(&dir),
            Some(dir.join("Qwen3.5-2B-Q4_K_M.gguf")),
        );
        // Directorio vacío: no hay modelo
        let vacio = temp_dir("vacio");
        assert_eq!(find_model(&vacio), None);
    }

    #[test]
    fn la_respuesta_se_limpia_del_razonamiento_interno() {
        // Razonamiento completo: se queda con lo que viene después del cierre
        assert_eq!(
            clean_response("<think>pensando…</think>Hola!"),
            Some("Hola!".to_string())
        );
        // Modo no-pensante: el prompt ya trae el bloque vacío y el modelo
        // responde directo (o con un bloque vacío propio)
        assert_eq!(clean_response("<think>\n\n</think>\n\nHi!"), Some("Hi!".to_string()));
        assert_eq!(clean_response("  Hola!  "), Some("Hola!".to_string()));
        // Sin etiqueta: se deja tal cual (solo se recorta)
        assert_eq!(clean_response("a think b"), Some("a think b".to_string()));

        // Puro razonamiento truncado por el presupuesto: no hay respuesta →
        // chat() reintenta con otra semilla
        assert_eq!(clean_response("<think>\npensando sin cierre…"), None);
        // Vacía o solo espacios: tampoco hay respuesta
        assert_eq!(clean_response(""), None);
        assert_eq!(clean_response("   \n "), None);
        assert_eq!(clean_response("<think>\n\n</think>\n\n  "), None);
    }

    #[test]
    fn los_turnos_se_validan_y_se_recortan() {
        let turnos: Vec<Turn> = (0..20)
            .map(|i| Turn {
                role: "user".into(),
                text: format!("m{i}"),
            })
            .collect();
        let validos = validate_turns(&turnos).unwrap();
        assert_eq!(clip_turns(&validos).len(), MAX_TURNS);
        // El recorte se queda con los últimos (la conversación reciente importa)
        assert_eq!(clip_turns(&validos)[0].1, "m4");

        // Roles desconocidos: error claro
        let malo = vec![Turn {
            role: "system".into(),
            text: "x".into(),
        }];
        assert!(validate_turns(&malo).is_err());
        // Textos vacíos se descartan
        let vacio = vec![Turn {
            role: "user".into(),
            text: "  ".into(),
        }];
        assert!(validate_turns(&vacio).unwrap().is_empty());
    }

    #[test]
    fn sin_modelo_el_error_apunta_al_catalogo_de_la_app() {
        let dir = temp_dir("sin-modelo");
        let err = chat(
            &dir,
            None,
            "s",
            &[Turn {
                role: "user".into(),
                text: "hi".into(),
            }],
        )
        .unwrap_err();
        assert!(err.contains("Falta el modelo de conversación"), "{err}");
        assert!(err.contains("Configuración"), "{err}");
    }

    #[test]
    fn el_modelo_elegido_que_desaparece_se_reporta_claro() {
        let dir = temp_dir("elegido-falso");
        let err = chat(
            &dir,
            Some(&dir.join("borrado.gguf")),
            "s",
            &[Turn {
                role: "user".into(),
                text: "hi".into(),
            }],
        )
        .unwrap_err();
        assert!(err.contains("ya no está"), "{err}");
    }

    /// Conversación real de punta a punta con el worker (manual; necesita el
    /// modelo): lanza el binario del worker, le manda un turno por el
    /// protocolo JSON y verifica la respuesta. La inferencia ocurre en el
    /// subproceso a propósito: si el proceso de prueba cargara el modelo,
    /// ggml/Metal abortaría al terminar (GGML_ASSERT sobre los residency
    /// sets) y la prueba fallaría aun teniendo razón.
    ///
    ///   cargo test --manifest-path src-tauri/Cargo.toml -p ingles-llm-worker -- --ignored conversacion_real -- --nocapture
    #[test]
    #[ignore]
    fn la_conversacion_real_responde_en_ingles() {
        use std::io::{BufRead, BufReader, Write};
        use std::process::{Command, Stdio};

        let home = std::env::var("HOME").unwrap_or_default();
        let dir = Path::new(&home).join("Library/Application Support/com.ingles.teacher/models");
        if find_model(&dir).is_none() {
            eprintln!("Sin modelo .gguf instalado; prueba omitida");
            return;
        }
        // El worker queda junto al ejecutable de la app: target/debug/
        let worker = std::env::current_exe()
            .unwrap()
            .parent()
            .and_then(|p| p.parent())
            .map(|p| p.join("ingles-llm-worker"))
            .expect("se ubica la carpeta del worker");
        if !worker.is_file() {
            eprintln!("Sin binario del worker ({}); prueba omitida", worker.display());
            return;
        }

        let mut child = Command::new(worker)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let request = serde_json::json!({
            "cmd": "chat",
            "dir": dir.to_string_lossy(),
            "system": "Eres un compañero de práctica de inglés; responde breve y en inglés.",
            "turns": [{ "role": "user", "text": "Hello! I like coffee." }],
        });
        let mut stdin = child.stdin.take().unwrap();
        writeln!(stdin, "{request}").unwrap();
        stdin.flush().unwrap();

        let mut stdout = BufReader::new(child.stdout.take().unwrap());
        let mut line = String::new();
        stdout.read_line(&mut line).unwrap();
        // Cierra stdin: el worker termina limpio (unload + exit)
        drop(stdin);

        let reply: serde_json::Value = serde_json::from_str(line.trim()).expect("JSON válido");
        println!(
            "compañero: {} [{} · {:.1} t/s]",
            reply["text"].as_str().unwrap_or(""),
            reply["device"].as_str().unwrap_or("?"),
            reply["tokens_per_second"].as_f64().unwrap_or(0.0),
        );
        assert_eq!(reply["ok"], serde_json::json!(true), "respuesta: {line}");
        assert!(!reply["text"].as_str().unwrap_or("").is_empty());

        let status = child.wait().unwrap();
        assert!(status.success(), "el worker terminó con {status}");
    }
}