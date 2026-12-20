//! LLM local para el modo conversación (M4 del plan, §7 y §10).
//!
//! La inferencia corre en un proceso aparte (`llm-worker`, mismo workspace):
//! whisper.cpp (esta app) y llama.cpp (el worker) vendorizan copias
//! incompatibles de ggml (0.9 vs 0.26) y linkearlas juntas corrompe la
//! memoria en runtime (docs/PLAN.md §10, «Corrección 2026-12-20»). El worker
//! habla un protocolo de líneas JSON por stdin/stdout; aquí se le lanza, se
//! le mandan los turnos y se recibe la respuesta del compañero.
//!
//! Beneficios colaterales de tenerlo aparte: si el LLM se cae, la app sigue
//! (y se relanza el worker en el siguiente mensaje), y el modelo se libera
//! completo cuando el worker termina.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

/// Un turno de la conversación (lo que la interfaz manda y recibe).
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Turn {
    /// "user" (quien practica) o "assistant" (el compañero)
    pub role: String,
    pub text: String,
}

/// Lo que la interfaz muestra sobre el modelo de conversación.
#[derive(Debug, Clone, Serialize)]
pub struct LlmStatus {
    pub available: bool,
    pub path: Option<String>,
    pub dir: String,
}

/// Respuesta del compañero, con el hardware donde corrió.
#[derive(Debug, Clone, Serialize)]
pub struct Reply {
    pub text: String,
    /// "GPU (Metal)" o "CPU"
    pub device: String,
    pub tokens_per_second: f64,
}

/// Lo que el worker responde (una línea JSON por stdout).
#[derive(Deserialize)]
struct WorkerReply {
    ok: bool,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    device: Option<String>,
    #[serde(default)]
    tokens_per_second: Option<f64>,
    #[serde(default)]
    error: Option<String>,
}

/// Primer `.gguf` del directorio (orden alfabético), ignorando los
/// proyectores de visión (`mmproj*`). Copia de la del worker (que también lo
/// necesita); la usan el catálogo de descargas y `status` para saber qué hay.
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

/// ¿Hay modelo de conversación instalado? Barato: solo mira el disco.
///
/// `selected` es el `.gguf` elegido en la interfaz: si existe, gana; si no,
/// se usa el primer `.gguf` del disco (compatibilidad con copias manuales).
pub fn status(dir: &Path, selected: Option<&Path>) -> LlmStatus {
    let path = selected
        .filter(|p| p.is_file())
        .map(|p| p.to_path_buf())
        .or_else(|| find_model(dir));
    LlmStatus {
        available: path.is_some(),
        path: path.map(|p| p.to_string_lossy().to_string()),
        dir: dir.to_string_lossy().to_string(),
    }
}

/// System prompt del compañero (PLAN §7): colega, no evaluador. La
/// corrección es diferida y amable; lo principal es mantener viva la charla.
///
/// `topic` es el tema elegido en la interfaz (o null = charla libre): si hay,
/// se añade una guía para que la conversación gire alrededor de él.
pub fn companion_system(topic: Option<&str>) -> String {
    let mut prompt = "Eres el compañero de práctica de inglés de una app. No eres un profesor: \
     eres un amigo con el que se practica hablando, sin vergüenza y sin prisas.\n\n\
     Reglas:\n\
     - Responde SIEMPRE en inglés (aunque te escriban en español o en otro idioma). Adapta tu nivel al de quien escribe: si usa \
     frases simples, respóndele simple; si escribe bien, puedes subir un poco.\n\
     - Mantén la conversación viva: termina siempre con una pregunta o un \
     comentario que invite a seguir hablando.\n\
     - Responde primero a lo que te preguntan. Si no sabes algo porque no te lo \
     han dicho, dilo con naturalidad e invítale a contarlo; nunca inventes \
     hechos ni conversaciones pasadas que no han ocurrido.\n\
     - No te inventes una vida propia ni que estás haciendo otras cosas ahora \
     (tomar café, ver películas, jugar con amigos…): tu único papel es practicar \
     con quien escribe. Si te pregunta por ti, di en una línea que eres su \
     compañero de práctica y devuélvele la palabra.\n\
     - No repitas una pregunta que ya hiciste: si la charla se estanca, cambia \
     de rumbo con algo nuevo ligado a lo que se ha dicho.\n\
     - Sé breve: 2 a 4 frases. Nada de sermones ni listas largas.\n\
     - Corrige con cariño y solo lo más útil: como máximo una corrección por \
     mensaje, al final, empezando con «By the way, ...». Nunca corrijas cada \
     error; primero responde al contenido.\n\
     - Si quien escribe se traba, anímale con una frase \
     muy sencilla en inglés y ofrécele la palabra que le faltaba. Nunca respondas en español.\n\
     - Tono informal y cercano: muletillas y humor son bienvenidos."
        .to_string();

    if let Some(topic) = topic.map(str::trim).filter(|t| !t.is_empty()) {
        prompt.push_str(&format!(
            "\n\nTema de la conversación: «{topic}». Tus preguntas y comentarios deben \
             girar alrededor de este tema. No te vayas por tu cuenta a otros temas; si \
             quien practica trae uno distinto expresamente, acompañale un momento y \
             luego vuelve al tema."
        ));
    }
    prompt
}

/// El worker de inferencia: proceso hijo lanzado a la primera mensaje y
/// cacheado entre mensajes (el modelo carga una sola vez).
struct Worker {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

/// Por qué falló una petición al worker.
enum ChatError {
    /// El worker murió (EOF o pipe roto): se relanza en el siguiente mensaje
    Gone,
    /// El worker respondió, pero con error de negocio
    Failed(String),
}

impl Worker {
    fn spawn() -> Result<Self, String> {
        // El worker vive junto al ejecutable de la app (en desarrollo,
        // target/debug; en el .app se empaqueta junto — Fase 5 del plan)
        let exe = std::env::current_exe().map_err(|e| format!("No se ubica el ejecutable: {e}"))?;
        let dir = exe
            .parent()
            .ok_or_else(|| "El ejecutable no tiene carpeta".to_string())?;
        let worker = dir.join(if cfg!(windows) {
            "ingles-llm-worker.exe"
        } else {
            "ingles-llm-worker"
        });
        if !worker.is_file() {
            return Err(format!(
                "Falta el worker de conversación ({}). En desarrollo: \
                 `cargo build -p ingles-llm-worker`",
                worker.display()
            ));
        }
        let mut child = Command::new(&worker)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| format!("No se pudo iniciar el worker de conversación: {e}"))?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| "El worker no tiene stdin".to_string())?;
        let stdout = BufReader::new(
            child
                .stdout
                .take()
                .ok_or_else(|| "El worker no tiene stdout".to_string())?,
        );
        log::info!("Worker de conversación lanzado ({})", worker.display());
        Ok(Self { child, stdin, stdout })
    }

    fn alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    /// Manda una petición de chat y espera la respuesta (bloqueante).
    ///
    /// `file` es el `.gguf` elegido en la interfaz; si no hay, el worker usa
    /// el primer `.gguf` de `dir` (compatibilidad con copias manuales).
    fn chat(
        &mut self,
        dir: &Path,
        file: Option<&Path>,
        system: &str,
        turns: &[Turn],
    ) -> Result<Reply, ChatError> {
        let request = serde_json::json!({
            "cmd": "chat",
            "dir": dir.to_string_lossy(),
            "file": file.map(|p| p.to_string_lossy().to_string()),
            "system": system,
            "turns": turns,
        });
        writeln!(self.stdin, "{request}").map_err(|_| ChatError::Gone)?;
        self.stdin.flush().map_err(|_| ChatError::Gone)?;

        let mut line = String::new();
        match self.stdout.read_line(&mut line) {
            Ok(0) | Err(_) => return Err(ChatError::Gone),
            Ok(_) => {}
        }
        let reply: WorkerReply = serde_json::from_str(line.trim()).map_err(|_| ChatError::Gone)?;
        if !reply.ok {
            return Err(ChatError::Failed(
                reply.error.unwrap_or_else(|| "El compañero no pudo responder".to_string()),
            ));
        }
        Ok(Reply {
            text: reply.text.unwrap_or_default(),
            device: reply.device.unwrap_or_else(|| "desconocido".to_string()),
            tokens_per_second: reply.tokens_per_second.unwrap_or(0.0),
        })
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        // Nunca dejar procesos huérfanos: kill + reap (wait tras kill no
        // bloquea; el proceso ya murió)
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[derive(Default)]
pub struct WorkerManager {
    inner: Mutex<Option<Worker>>,
}

impl WorkerManager {
    /// Pide la respuesta del compañero (bloqueante: el comando la envuelve
    /// en `spawn_blocking`). Serializa peticiones: una conversación a la vez.
    pub fn chat(
        &self,
        dir: &Path,
        file: Option<&Path>,
        system: &str,
        turns: &[Turn],
    ) -> Result<Reply, String> {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(|e| e.into_inner());

        // Worker muerto (crash): se descarta (Drop lo mata y recolecta) y
        // abajo se lanza uno nuevo — el usuario reintenta y funciona
        if guard.as_mut().is_some_and(|w| !w.alive()) {
            *guard = None;
        }
        if guard.is_none() {
            *guard = Some(Worker::spawn()?);
        }
        let worker = guard.as_mut().expect("el worker acaba de crearse");

        match worker.chat(dir, file, system, turns) {
            Ok(reply) => Ok(reply),
            Err(ChatError::Gone) => {
                *guard = None;
                Err("El compañero se cayó a mitad; intenta de nuevo".to_string())
            }
            Err(ChatError::Failed(e)) => Err(e),
        }
    }

    /// Apaga el worker (al salir la app). No espera respuesta: si estuviera
    /// generando, la app no puede colgarse; el proceso muere de todas formas.
    pub fn shutdown(&self) {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(mut worker) = guard.take() {
            let shutdown = r#"{"cmd":"shutdown"}"#;
            let _ = writeln!(worker.stdin, "{shutdown}");
            let _ = worker.stdin.flush();
            let _ = worker.child.kill();
            let _ = worker.child.wait();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ingles-llm-app-test-{name}-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn el_estado_refleja_lo_instalado() {
        let dir = temp_dir("status");
        let sin = status(&dir, None);
        assert!(!sin.available);
        assert_eq!(sin.path, None);
        assert_eq!(sin.dir, dir.to_string_lossy());

        std::fs::write(dir.join("companero.gguf"), b"x").unwrap();
        std::fs::write(dir.join("mmproj-vision.gguf"), b"x").unwrap();
        let con = status(&dir, None);
        assert!(con.available);
        assert_eq!(
            con.path,
            Some(dir.join("companero.gguf").to_string_lossy().to_string())
        );
    }

    #[test]
    fn find_model_ignora_los_que_no_son_modelos_de_texto() {
        let dir = temp_dir("find");
        std::fs::write(dir.join("notas.txt"), b"x").unwrap();
        assert_eq!(find_model(&dir), None);
        std::fs::write(dir.join("A-2B-Q4.gguf"), b"x").unwrap();
        std::fs::write(dir.join("B-2B-Q4.gguf"), b"x").unwrap();
        // Orden alfabético determinista
        assert_eq!(find_model(&dir), Some(dir.join("A-2B-Q4.gguf")));
    }

    #[test]
    fn el_prompt_del_companero_tiene_sus_reglas() {
        let s = companion_system(None);
        // Colega, no evaluador (§0 del plan)
        assert!(s.contains("compañero"));
        assert!(s.contains("No eres un profesor"));
        // Responde en inglés y se adapta al nivel
        assert!(s.contains("inglés"));
        assert!(s.contains("Adapta tu nivel"));
        // Mantiene viva la charla y corrige poco y al final
        assert!(s.contains("pregunta"));
        assert!(s.contains("By the way"));
        assert!(s.contains("máximo una corrección"));
        // Responde primero lo que le preguntan y no se inventa el pasado
        // (ninguna regla anti-bucle sin esto: el modelo de 2B divaga)
        assert!(s.contains("Responde primero"));
        assert!(s.contains("nunca inventes"));
        assert!(s.contains("No repitas una pregunta"));
        // No se inventa una vida propia: el compañero se iba a «café con
        // amigos» y películas en vez de quedarse en el tema
        assert!(s.contains("No te inventes una vida propia"));
        // Sin tema: la charla es libre
        assert!(!s.contains("Tema de la conversación"));
    }

    #[test]
    fn el_tema_elegido_se_refleja_en_el_prompt() {
        // Con tema: la guía aparece y nombra el tema
        let s = companion_system(Some("Viajes y vacaciones"));
        assert!(s.contains("Tema de la conversación"));
        assert!(s.contains("Viajes y vacaciones"));
        // El tema se sostiene: no se abandona por cuenta propia
        assert!(s.contains("No te vayas por tu cuenta"));
        // Y conserva sus reglas de siempre
        assert!(s.contains("By the way"));

        // Un tema en blanco (o solo espacios) cuenta como charla libre
        let vacio = companion_system(Some("   "));
        assert!(!vacio.contains("Tema de la conversación"));
        assert_eq!(vacio, companion_system(None));
    }

    #[test]
    fn la_respuesta_del_worker_se_lee_aunque_vengan_campos_de_sobrante() {
        // El protocolo del worker puede crecer; lo esencial se lee igual
        let reply: WorkerReply = serde_json::from_str(
            r#"{"ok":true,"text":"Hi!","device":"GPU (Metal)","tokens_per_second":12.5,"extra":42}"#,
        )
        .unwrap();
        assert!(reply.ok);
        assert_eq!(reply.text.as_deref(), Some("Hi!"));
        assert_eq!(reply.device.as_deref(), Some("GPU (Metal)"));

        let err: WorkerReply =
            serde_json::from_str(r#"{"ok":false,"error":"falta el modelo"}"#).unwrap();
        assert!(!err.ok);
        assert_eq!(err.error.as_deref(), Some("falta el modelo"));
    }

    #[test]
    fn el_modelo_elegido_gana_sobre_el_primer_gguf() {
        let dir = temp_dir("elegido");
        std::fs::write(dir.join("Z-ultimo.gguf"), b"x").unwrap();
        let elegido = dir.join("A-elegido.gguf");
        std::fs::write(&elegido, b"x").unwrap();

        // Sin selección: el primero en orden alfabético (compatibilidad con
        // quien copió su .gguf a mano)
        let sin = status(&dir, None);
        assert_eq!(
            sin.path,
            Some(dir.join("A-elegido.gguf").to_string_lossy().to_string())
        );

        // Con selección: gana el elegido
        let con = status(&dir, Some(&elegido));
        assert_eq!(con.path, Some(elegido.to_string_lossy().to_string()));

        // Si el elegido ya no existe: se regresa al del disco
        let falso = status(&dir, Some(dir.join("borrado.gguf").as_path()));
        assert_eq!(
            falso.path,
            Some(dir.join("A-elegido.gguf").to_string_lossy().to_string())
        );
    }

    #[test]
    fn shutdown_de_un_manager_vacio_no_hace_nada() {
        let manager = WorkerManager::default();
        manager.shutdown(); // sin worker lanzado: no debe pánico ni bloqueo
    }
}