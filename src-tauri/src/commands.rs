//! Comandos expuestos al frontend.

use std::sync::{Arc, Mutex};

use base64::Engine as _;
use tauri::{AppHandle, Emitter, State};

use crate::audio::{
    capture::{Recorder, RecordingState, STATE_EVENT},
    SAMPLE_RATE,
};
use crate::llm;
use crate::models::llm::{LlmManager, LlmModelInfo};
use crate::models::{ModelInfo, ModelManager};
use crate::prosody::{self, ProsodyReport};
use crate::pronounce::{self, PronunciationScore};
use crate::tts;
use crate::stt::{Transcription, WhisperEngine};
use crate::types::{AudioStatus, Health};

/// Estado compartido de la grabación.
pub struct AudioState {
    pub recorder: Mutex<Option<Recorder>>,
    /// Audio de la última grabación, mono a 16 kHz, solo en memoria
    pub buffer: Arc<Mutex<Vec<f32>>>,
}

impl Default for AudioState {
    fn default() -> Self {
        Self {
            recorder: Mutex::new(None),
            buffer: Arc::new(Mutex::new(Vec::new())),
        }
    }
}

/// Salud del backend: versión, plataforma y disponibilidad real de los
/// motores de voz (modelo de transcripción en disco + síntesis del sistema).
#[tauri::command]
pub fn health(models: State<'_, ModelManager>) -> Health {
    Health {
        ok: true,
        version: env!("CARGO_PKG_VERSION").to_string(),
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        audio: AudioStatus {
            stt: models.active_path().is_some(),
            tts: tts::available(),
        },
    }
}

/// Empieza a escuchar el micrófono. Emite `recording-state` y `audio-level`.
///
/// `device` es el nombre del micrófono elegido en la configuración; sin él
/// (o si ya no existe) se usa el dispositivo default del sistema.
#[tauri::command]
pub fn start_listening(
    app: AppHandle,
    state: State<'_, AudioState>,
    device: Option<String>,
) -> Result<RecordingState, String> {
    let mut guard = state
        .recorder
        .lock()
        .map_err(|_| "El estado de audio está bloqueado".to_string())?;
    if guard.is_some() {
        return Err("Ya se está escuchando".to_string())
    }

    let recorder = Recorder::start(app.clone(), Arc::clone(&state.buffer), device.as_deref())?;
    let info = recorder.state();
    *guard = Some(recorder);

    let _ = app.emit(STATE_EVENT, &info);
    Ok(info)
}

/// Los micrófonos disponibles para practicar (sección Configuración).
#[tauri::command]
pub async fn list_input_devices() -> Result<Vec<crate::audio::capture::InputDeviceInfo>, String> {
    // Enumerar dispositivos toca al host de audio: fuera del hilo principal
    tauri::async_runtime::spawn_blocking(crate::audio::capture::list_input_devices)
        .await
        .map_err(|e| format!("No se pudieron listar los micrófonos: {e}"))?
}

/// Detiene la escucha y libera el micrófono. El audio se queda en memoria.
///
/// Async a propósito: `Recorder::stop` hace join del hilo de captura, y ese
/// hilo emite eventos al webview — en macOS entregar a WKWebView necesita el
/// hilo principal. Si el join corriera en el hilo principal (como hacen los
/// comandos sync), los dos hilos se esperarían entre sí y la promesa de
/// `stop_listening` nunca resolvería: la interfaz se quedaría con todos los
/// botones "cargando". El join va a spawn_blocking y el hilo principal queda
/// libre para entregar los eventos.
#[tauri::command]
pub async fn stop_listening(app: AppHandle, state: State<'_, AudioState>) -> Result<(), String> {
    let recorder = state
        .recorder
        .lock()
        .map_err(|_| "El estado de audio está bloqueado".to_string())?
        .take();

    match recorder {
        Some(recorder) => {
            let started = std::time::Instant::now();
            tauri::async_runtime::spawn_blocking(move || recorder.stop())
                .await
                .map_err(|e| format!("No se pudo detener la escucha: {e}"))?;
            log::info!("Escucha detenida y micrófono liberado en {} ms", started.elapsed().as_millis());
            let _ = app.emit(STATE_EVENT, &RecordingState::stopped());
            Ok(())
        }
        None => Err("No se está escuchando".to_string()),
    }
}

/// Si en este momento se está escuchando.
#[tauri::command]
pub fn audio_state(state: State<'_, AudioState>) -> bool {
    state.recorder.lock().map(|guard| guard.is_some()).unwrap_or(false)
}

/// Cuántos segundos de audio hay grabados (para mostrarlo en la interfaz).
#[tauri::command]
pub fn recorded_seconds(state: State<'_, AudioState>) -> f64 {
    state
        .buffer
        .lock()
        .map(|buffer| buffer.len() as f64 / SAMPLE_RATE as f64)
        .unwrap_or(0.0)
}

/// Modelos de reconocimiento de voz disponibles para descargar.
#[tauri::command]
pub fn list_models(models: State<'_, ModelManager>) -> Vec<ModelInfo> {
    models.list()
}

/// Descarga un modelo en segundo plano (con verificación SHA-256 al terminar).
#[tauri::command]
pub fn download_model(app: AppHandle, models: State<'_, ModelManager>, id: String) -> Result<(), String> {
    models.download(app, &id)
}

/// Cancela una descarga en curso.
#[tauri::command]
pub fn cancel_download(models: State<'_, ModelManager>, id: String) -> Result<(), String> {
    models.cancel(&id)
}

/// Marca un modelo como activo.
#[tauri::command]
pub fn select_model(models: State<'_, ModelManager>, id: String) -> Result<(), String> {
    models.select(&id)
}

/// Borra un modelo descargado.
#[tauri::command]
pub fn delete_model(models: State<'_, ModelManager>, id: String) -> Result<(), String> {
    models.delete(&id)
}

/// Transcribe lo último que se grabó con el modelo activo.
#[tauri::command]
pub async fn transcribe_last(
    audio: State<'_, AudioState>,
    models: State<'_, ModelManager>,
    engine: State<'_, Arc<WhisperEngine>>,
    language: Option<String>,
) -> Result<Transcription, String> {
    let path = models
        .active_path()
        .ok_or_else(|| {
            "Falta el modelo de reconocimiento de voz: descárgalo en Configuración → Modelos".to_string()
        })?;

    let samples = audio
        .buffer
        .lock()
        .map(|buffer| buffer.clone())
        .map_err(|_| "La grabación está ocupada".to_string())?;

    // Menos de medio segundo no da para nada reconocible
    if samples.len() < SAMPLE_RATE as usize / 2 {
        return Err("Graba al menos medio segundo antes de transcribir".to_string())
    }

    let language = language.unwrap_or_else(|| "en".to_string());
    // El motor se comparte con clones del Arc; la inferencia es bloqueante
    let engine = Arc::clone(&engine);

    // Se saca la inferencia del hilo principal con el runtime de Tauri
    // (tokio::task::spawn_blocking exigiria contexto de runtime ambiental)
    tauri::async_runtime::spawn_blocking(move || engine.transcribe(&path, &samples, &language))
        .await
        .map_err(|e| format!("La transcripción falló: {e}"))?
}

/// Puntúa la pronunciación comparando la palabra/frase objetivo con lo que
/// se reconoció en el audio (fonemas CMU + confusiones típicas es->en).
#[tauri::command]
pub fn score_pronunciation(target: String, heard: String) -> Result<PronunciationScore, String> {
    pronounce::score(&target, &heard)
}

/// Estado del modelo de alineación forzada para la interfaz: si está
/// instalado y dónde, para mostrar el aviso de instalación a tiempo.
#[derive(serde::Serialize)]
pub struct AlignmentStatus {
    pub available: bool,
    pub dir: String,
}

/// Si el modelo de alineación (wav2vec2 MMS-FA) está en la carpeta de modelos.
#[tauri::command]
pub fn alignment_status(models: State<'_, ModelManager>) -> AlignmentStatus {
    let dir = models.dir();
    AlignmentStatus {
        available: crate::align::engine::Aligner::is_available(dir),
        dir: dir.display().to_string(),
    }
}

/// Alinea la última grabación con el texto objetivo carácter a carácter
/// (MMS-FA): tiempos y GOP por carácter. El modelo se carga una vez y
/// queda cacheado; si no está instalado, el error dice dónde colocarlo.
#[tauri::command]
pub async fn align_pronunciation(
    target: String,
    audio: State<'_, AudioState>,
    models: State<'_, ModelManager>,
    align: State<'_, Mutex<Option<Arc<crate::align::engine::Aligner>>>>,
) -> Result<crate::align::engine::Alignment, String> {
    let samples = audio
        .buffer
        .lock()
        .map(|buffer| buffer.clone())
        .map_err(|_| "La grabación está ocupada".to_string())?;

    // Menos de medio segundo no alcanza para ver letras sueltas
    if samples.len() < SAMPLE_RATE as usize / 2 {
        return Err("Graba al menos medio segundo antes de alinear".to_string());
    }

    let dir = models.dir().to_path_buf();
    let cached = align.lock().ok().and_then(|mut guard| guard.take());

    // Cargar el grafo de 1.2 GB y correrlo es pesado: fuera del hilo principal
    let (result, aligner) = tauri::async_runtime::spawn_blocking(move || {
        let loaded = match cached {
            Some(aligner) => Ok(aligner),
            None => crate::align::engine::Aligner::load(&dir).map(Arc::new),
        };
        match loaded {
            Ok(aligner) => {
                let result = aligner.align(&samples, &target);
                (result, Some(aligner))
            }
            Err(e) => (Err(e), None),
        }
    })
    .await
    .map_err(|e| format!("La alineación falló: {e}"))?;

    // El modelo se queda cacheado para el siguiente análisis
    if let (Some(aligner), Ok(mut guard)) = (aligner, align.lock()) {
        *guard = Some(aligner);
    }
    result
}

/// Analiza la prosodia (entonación y ritmo) de la última grabación.
/// DSP puro sobre el PCM que ya está en memoria: sin modelos nuevos,
/// todo offline. `words` es el conteo de palabras reconocidas (para el ritmo).
#[tauri::command]
pub async fn analyze_prosody(
    audio: State<'_, AudioState>,
    words: Option<usize>,
) -> Result<ProsodyReport, String> {
    let samples = audio
        .buffer
        .lock()
        .map(|buffer| buffer.clone())
        .map_err(|_| "La grabación está ocupada".to_string())?;

    // Menos de medio segundo no da para juzgar entonación
    if samples.len() < SAMPLE_RATE as usize / 2 {
        return Err("Graba al menos medio segundo antes de analizar la prosodia".to_string());
    }

    // La autocorrelación de grabaciones largas es pesada: fuera del hilo principal
    tauri::async_runtime::spawn_blocking(move || prosody::analyze(&samples, SAMPLE_RATE, words))
        .await
        .map_err(|e| format!("El análisis de prosodia falló: {e}"))
}

/// Pronuncia la palabra o frase modelo con la síntesis local del sistema.
/// Sin red y sin disco: la voz la genera la máquina (docs/SEGURIDAD.md).
/// Bloquea hasta terminar de hablar, por eso corre fuera del hilo principal.
/// `voice` y `rate` son opcionales: si faltan se usa la preferida del
/// sistema y el ritmo por defecto; si vienen, se validan contra lo que
/// el sistema tiene instalado.
#[tauri::command]
pub async fn speak_reference(text: String, voice: Option<String>, rate: Option<i32>) -> Result<(), String> {
    let clean = tts::sanitize(&text);
    if clean.is_empty() {
        return Err("No hay texto que pronunciar".to_string())
    }
    tauri::async_runtime::spawn_blocking(move || tts::speak(&clean, voice.as_deref(), rate))
        .await
        .map_err(|e| format!("No se pudo pronunciar: {e}"))?
}

/// Pronuncia cualquier texto con la síntesis local (sin red): es el motor
/// genérico del que habla `speak_reference`, y lo usan las respuestas del
/// compañero para que las «lea en voz alta» con la voz y el ritmo elegidos
/// en Configuración.
#[tauri::command]
pub async fn speak(text: String, voice: Option<String>, rate: Option<i32>) -> Result<(), String> {
    let clean = tts::sanitize(&text);
    if clean.is_empty() {
        return Err("No hay texto que pronunciar".to_string())
    }
    tauri::async_runtime::spawn_blocking(move || tts::speak(&clean, voice.as_deref(), rate))
        .await
        .map_err(|e| format!("No se pudo pronunciar: {e}"))?
}

/// Las voces inglesas que la síntesis local puede usar (para la sección
/// de configuración). En plataformas sin síntesis local devuelve un error
/// claro en vez de una lista vacía que parezca un fallo raro.
#[tauri::command]
pub async fn list_tts_voices() -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(tts::voices)
        .await
        .map_err(|e| format!("No se pudieron listar las voces: {e}"))?
}

/// La última grabación como WAV en base64, para que la interfaz la reproduzca
/// y quien practica compares su voz con la del modelo. Solo memoria: el WAV
/// se construye y se envía por IPC, nunca se escribe a disco.
#[tauri::command]
pub async fn get_last_recording(state: State<'_, AudioState>) -> Result<String, String> {
    let samples = state
        .buffer
        .lock()
        .map(|buffer| buffer.clone())
        .map_err(|_| "La grabación está ocupada".to_string())?;

    if samples.len() < SAMPLE_RATE as usize / 2 {
        return Err("Graba al menos medio segundo primero".to_string());
    }

    tauri::async_runtime::spawn_blocking(move || {
        let wav = crate::audio::wav::to_wav(&samples, SAMPLE_RATE);
        Ok::<String, String>(base64::engine::general_purpose::STANDARD.encode(wav))
    })
    .await
    .map_err(|e| format!("No se pudo preparar el audio: {e}"))?
}

/// ¿Hay modelo de conversación (.gguf) instalado? Barato: solo mira el disco.
/// Refleja el elegido en la interfaz (o el primer .gguf, si no hay selección).
#[tauri::command]
pub fn llm_status(
    models: State<'_, ModelManager>,
    llm_models: State<'_, LlmManager>,
) -> llm::LlmStatus {
    let dir = models.dir();
    llm::status(dir, llm_models.effective_path().as_deref())
}

/// Respuesta del compañero para la conversación: recibe los turnos previos
/// (el historial vive en la interfaz) y se los pasa al worker de inferencia
/// (proceso aparte: el ggml de llama.cpp no puede convivir en el mismo
/// binario con el de whisper.cpp, ver `llm/`). La espera es bloqueante y va
/// a spawn_blocking, como la transcripción.
///
/// `topic` es el tema elegido en la interfaz (null = charla libre); afina el
/// system prompt del compañero para que la charla gire alrededor de él.
#[tauri::command]
pub async fn llm_chat(
    models: State<'_, ModelManager>,
    llm_models: State<'_, LlmManager>,
    worker: State<'_, Arc<llm::WorkerManager>>,
    turns: Vec<llm::Turn>,
    topic: Option<String>,
) -> Result<llm::Reply, String> {
    let dir = models.dir().to_path_buf();
    // El modelo elegido en la interfaz (o el primer .gguf del disco)
    let file = llm_models.effective_path();
    let worker = Arc::clone(&worker);
    tauri::async_runtime::spawn_blocking(move || {
        worker.chat(&dir, file.as_deref(), &llm::companion_system(topic.as_deref()), &turns)
    })
    .await
    .map_err(|e| format!("La conversación falló: {e}"))?
}

/// Catálogo de modelos de conversación (el compañero) disponibles para
/// descargar, con sus bondades y debilidades para elegir según la máquina.
#[tauri::command]
pub fn list_llm_models(llm_models: State<'_, LlmManager>) -> Vec<LlmModelInfo> {
    llm_models.list()
}

/// Descarga un modelo de conversación (la app lo baja y verifica con SHA-256;
/// el worker solo lee el disco).
#[tauri::command]
pub fn download_llm_model(
    app: AppHandle,
    llm_models: State<'_, LlmManager>,
    id: String,
) -> Result<(), String> {
    llm_models.download(app, &id)
}

/// Cancela una descarga de modelo de conversación en curso.
#[tauri::command]
pub fn cancel_llm_download(llm_models: State<'_, LlmManager>, id: String) -> Result<(), String> {
    llm_models.cancel(&id)
}

/// Marca qué modelo de conversación usa el compañero.
#[tauri::command]
pub fn select_llm_model(llm_models: State<'_, LlmManager>, id: String) -> Result<(), String> {
    llm_models.select(&id)
}

/// Borra un modelo de conversación descargado.
#[tauri::command]
pub fn delete_llm_model(llm_models: State<'_, LlmManager>, id: String) -> Result<(), String> {
    llm_models.delete(&id)
}