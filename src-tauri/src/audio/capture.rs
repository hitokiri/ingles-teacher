//! Captura de micrófono con cpal.
//!
//! Convierte lo que trae el dispositivo (cualquier frecuencia y formato) a PCM mono
//! f32 a 16 kHz, que es lo que consumen sherpa-onnx y whisper (docs/PLAN.md §4.1).
//!
//! El dispositivo, el stream y el hilo de consumo viven todos dentro del mismo hilo:
//! así no hay que mover entre hilos objetos que cpal no marca como `Send`.
//!
//! Privacidad: el audio solo vive en memoria mientras se graba. Nunca se escribe a
//! disco ni se envía a ningún servicio (docs/SEGURIDAD.md).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use serde::Serialize;
use tauri::{AppHandle, Emitter};

use super::{CHANNELS, SAMPLE_RATE};

/// Cada cuánto se emite el nivel de audio a la interfaz.
const LEVEL_INTERVAL: Duration = Duration::from_millis(100);

/// Timeout para saber si el dispositivo arranca.
const START_TIMEOUT: Duration = Duration::from_secs(5);

/// Segundos de audio que se guardan en memoria para poder transcribirlos despues.
pub const MAX_BUFFER_SECONDS: u32 = 60;

/// Cuantas muestras de 16 kHz caben en la grabacion maxima.
pub fn max_buffer_samples() -> usize {
    MAX_BUFFER_SECONDS as usize * SAMPLE_RATE as usize
}

/// Evento con el que se avisa del nivel de audio (~10 veces por segundo).
pub const LEVEL_EVENT: &str = "audio-level";

/// Evento que avisa de empezar/terminar de escuchar.
pub const STATE_EVENT: &str = "recording-state";

/// Evento que avisa de que el turno de habla terminó (VAD).
pub const TURN_EVENT: &str = "turn-complete";

/// Política de turno: cuándo se da por terminada una intervención (docs/PLAN.md §4.2).
#[derive(Debug, Clone)]
pub struct TurnPolicy {
    /// Nivel normalizado (0..1) a partir del cual se considera voz (~-45 dBFS).
    pub speech_level: f32,
    /// Silencio continuo (ms) que cierra el turno.
    pub silence_ms: f64,
    /// Mínimo de voz (ms) para que el turno cuente; menos que eso se ignora.
    pub min_speech_ms: f64,
    /// Duración máxima (ms) de un turno, pase lo que pase.
    pub max_duration_ms: f64,
}

impl Default for TurnPolicy {
    fn default() -> Self {
        Self {
            speech_level: 0.25,
            silence_ms: 700.0,
            min_speech_ms: 200.0,
            max_duration_ms: 20_000.0,
        }
    }
}

/// Por qué terminó el turno.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TurnReason {
    /// Hubo voz y luego silencio suficiente.
    Silence,
    /// Se alcanzó la duración máxima.
    MaxDuration,
}

/// Aviso de turno terminado que recibe la interfaz.
#[derive(Debug, Clone, Serialize)]
pub struct TurnComplete {
    pub reason: TurnReason,
    /// Cuánta voz (ms) se detectó en el turno.
    pub speech_ms: u64,
    /// Duración total (ms) de la grabación.
    pub total_ms: u64,
}

/// Detección de fin de turno por energía (VAD sencillo, sin modelo).
///
/// Se le alimenta con el nivel normalizado de cada ventana de ~100 ms. Cuando
/// la voz cesa `silence_ms` milisegundos seguidos, el turno termina; los
/// sonidos demasiado cortos se descartan para que un ruido no cuente como
/// intervención.
#[derive(Debug)]
pub struct TurnDetector {
    policy: TurnPolicy,
    speaking: bool,
    speech_ms: f64,
    silence_ms: f64,
    total_ms: f64,
    fired: bool,
}

impl TurnDetector {
    pub fn new(policy: TurnPolicy) -> Self {
        Self {
            policy,
            speaking: false,
            speech_ms: 0.0,
            silence_ms: 0.0,
            total_ms: 0.0,
            fired: false,
        }
    }

    /// Recibe el nivel (0..1) de una ventana de `dt_ms` milisegundos.
    /// Devuelve el turno terminado, solo la primera vez.
    pub fn push(&mut self, level: f32, dt_ms: f64) -> Option<TurnComplete> {
        if self.fired {
            return None
        }

        self.total_ms += dt_ms;

        if level >= self.policy.speech_level {
            self.speaking = true;
            self.speech_ms += dt_ms;
            self.silence_ms = 0.0;
        } else if self.speaking {
            self.silence_ms += dt_ms;
            if self.silence_ms >= self.policy.silence_ms {
                if self.speech_ms >= self.policy.min_speech_ms {
                    self.fired = true;
                    return Some(self.finish(TurnReason::Silence))
                }
                // Voz demasiado corta (un ruido): se descarta y se sigue escuchando
                self.speaking = false;
                self.speech_ms = 0.0;
                self.silence_ms = 0.0;
            }
        }

        if self.total_ms >= self.policy.max_duration_ms {
            self.fired = true;
            return Some(self.finish(TurnReason::MaxDuration))
        }

        None
    }

    fn finish(&self, reason: TurnReason) -> TurnComplete {
        TurnComplete {
            reason,
            speech_ms: self.speech_ms as u64,
            total_ms: self.total_ms as u64,
        }
    }
}

/// Nivel de audio emitido a la interfaz.
#[derive(Debug, Clone, Serialize)]
pub struct AudioLevel {
    /// Nivel normalizado 0..1 (RMS en dBFS; -60 dBFS o menos es silencio)
    pub level: f32,
    /// Pico desde que empezó la grabación, 0..1
    pub peak: f32,
}

/// Estado de la escucha: qué dispositivo y con qué formato se está capturando.
#[derive(Debug, Clone, Serialize)]
pub struct RecordingState {
    pub recording: bool,
    pub device: Option<String>,
    pub sample_rate: Option<u32>,
    pub channels: Option<u16>,
}

impl RecordingState {
    /// Estado cuando no se está escuchando.
    pub fn stopped() -> Self {
        Self {
            recording: false,
            device: None,
            sample_rate: None,
            channels: None,
        }
    }
}

/// Grabación en curso: mantiene vivo el hilo que captura.
pub struct Recorder {
    stop: Arc<AtomicBool>,
    consumer: Option<JoinHandle<()>>,
    state: RecordingState,
}

impl Recorder {
    /// Abre el dispositivo de entrada y empieza a capturar.
    ///
    /// `buffer` es donde se va guardando el audio (en memoria) para transcribirlo
    /// cuando el usuario pare de hablar.
    ///
    /// `device` es el nombre del dispositivo elegido en la configuración; si
    /// viene ausente (o ya no existe) se usa el default del sistema.
    pub fn start(app: AppHandle, buffer: Arc<Mutex<Vec<f32>>>, device: Option<&str>) -> Result<Self, String> {
        let (status_tx, status_rx) = mpsc::channel::<Result<RecordingState, String>>();
        let stop = Arc::new(AtomicBool::new(false));

        let device_name = device.map(str::to_string);
        let handle = {
            let stop = Arc::clone(&stop);
            std::thread::spawn(move || run(app, stop, status_tx, buffer, device_name))
        };

        let state = match status_rx.recv_timeout(START_TIMEOUT) {
            Ok(Ok(state)) => state,
            Ok(Err(error)) => {
                let _ = handle.join();
                return Err(error)
            }
            // El hilo sigue con el dispositivo; se le pide paro y se libera el microfono
            Err(_) => {
                stop.store(true, Ordering::SeqCst);
                return Err("El dispositivo de audio no responde".to_string())
            }
        };

        Ok(Self {
            stop,
            consumer: Some(handle),
            state,
        })
    }

    pub fn state(&self) -> RecordingState {
        self.state.clone()
    }

    /// Detiene la captura y espera a que el hilo libere el micrófono.
    pub fn stop(mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(handle) = self.consumer.take() {
            let _ = handle.join();
        }
    }
}

/// Un dispositivo de entrada de audio, para la selección en Configuración.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct InputDeviceInfo {
    pub name: String,
    pub is_default: bool,
}

/// Lista los micrófonos disponibles (nombres únicos, el default primero).
/// Lo consume la sección de Configuración para que la persona elija con
/// qué micrófono practicar.
pub fn list_input_devices() -> Result<Vec<InputDeviceInfo>, String> {
    let host = cpal::default_host();
    let default_name = host.default_input_device().and_then(|d| d.name().ok());

    let devices = host
        .input_devices()
        .map_err(|e| format!("No se pudieron listar los micrófonos: {e}"))?;

    let mut seen = std::collections::HashSet::new();
    let mut infos: Vec<InputDeviceInfo> = Vec::new();
    for device in devices {
        let name = match device.name() {
            Ok(name) => name,
            Err(_) => continue, // dispositivo sin nombre legible: no se puede ofrecer
        };
        if !seen.insert(name.clone()) {
            continue; // dos entradas con el mismo nombre: basta con una
        }
        infos.push(InputDeviceInfo {
            is_default: default_name.as_deref() == Some(name.as_str()),
            name,
        });
    }

    // El default primero para que la opción recomendada encabece la lista
    infos.sort_by(|a, b| b.is_default.cmp(&a.is_default));
    Ok(infos)
}

/// Todo el ciclo de vida de la captura, en su propio hilo.
fn run(
    app: AppHandle,
    stop: Arc<AtomicBool>,
    status: Sender<Result<RecordingState, String>>,
    buffer: Arc<Mutex<Vec<f32>>>,
    requested: Option<String>,
) {
    // Cada grabacion empieza de cero
    if let Ok(mut samples) = buffer.lock() {
        samples.clear();
    }

    let host = cpal::default_host();
    // Dispositivo elegido en la configuración (por nombre); si ya no existe
    // o no se pidió ninguno, se usa el default del sistema
    let device = match requested
        .and_then(|want| {
            host.input_devices()
                .ok()?
                .find(|d| d.name().ok().as_deref() == Some(want.as_str()))
        })
        .or_else(|| host.default_input_device())
    {
        Some(device) => device,
        None => {
            let _ = status.send(Err("No hay ningún dispositivo de entrada de audio".to_string()));
            return
        }
    };
    let name = device.name().ok();

    let config = match device.default_input_config() {
        Ok(config) => config,
        Err(e) => {
            let _ = status.send(Err(format!("No se pudo leer la configuración de entrada: {e}")));
            return
        }
    };
    let input_rate = config.sample_rate().0;
    let channels = config.channels();

    let (tx, rx) = mpsc::channel::<Vec<f32>>();
    let stream = match build_stream(&device, &config, tx) {
        Ok(stream) => stream,
        Err(e) => {
            let _ = status.send(Err(e));
            return
        }
    };
    if let Err(e) = stream.play() {
        let _ = status.send(Err(format!("No se pudo iniciar la captura: {e}")));
        return
    }

    log::info!(
        "Capturando de «{}» a {} Hz / {} canales",
        name.as_deref().unwrap_or("(desconocido)"),
        input_rate,
        channels
    );
    let _ = status.send(Ok(RecordingState {
        recording: true,
        device: name,
        sample_rate: Some(input_rate),
        channels: Some(channels),
    }));

    consume(app, rx, stop, input_rate, channels, buffer);
    // Al salir del hilo se suelta el stream y el micrófono queda libre
}

/// Crea el stream según el formato que soporte el dispositivo.
fn build_stream(
    device: &cpal::Device,
    config: &cpal::SupportedStreamConfig,
    tx: Sender<Vec<f32>>,
) -> Result<cpal::Stream, String> {
    let on_error = |e: cpal::StreamError| log::error!("Error en el stream de audio: {e}");

    let stream = match config.sample_format() {
        cpal::SampleFormat::F32 => device.build_input_stream(
            &config.config(),
            move |data: &[f32], _| {
                let _ = tx.send(data.to_vec());
            },
            on_error,
            None,
        ),
        cpal::SampleFormat::I16 => device.build_input_stream(
            &config.config(),
            move |data: &[i16], _| {
                let _ = tx.send(data.iter().map(|s| *s as f32 / 32768.0).collect());
            },
            on_error,
            None,
        ),
        other => return Err(format!("Formato de entrada no soportado: {other:?}")),
    }
    .map_err(|e| format!("No se pudo crear el stream de audio: {e}"))?;

    Ok(stream)
}

/// Hilo que consume los chunks, calcula el nivel y emite el evento.
fn consume(
    app: AppHandle,
    rx: Receiver<Vec<f32>>,
    stop: Arc<AtomicBool>,
    input_rate: u32,
    channels: u16,
    buffer: Arc<Mutex<Vec<f32>>>,
) {
    let mut resampler = Resampler::new(input_rate, SAMPLE_RATE);
    let mut window: Vec<f32> = Vec::new();
    let mut peak = 0.0f32;
    let mut last_emit = Instant::now();
    let mut detector = TurnDetector::new(TurnPolicy::default());

    while !stop.load(Ordering::SeqCst) {
        match rx.try_recv() {
            Ok(chunk) => {
                let resampled = resampler.push(&downmix(&chunk, channels));
                if !resampled.is_empty() {
                    store_samples(&buffer, &resampled);
                    window.extend_from_slice(&resampled);
                    peak = peak.max(window.iter().fold(0.0f32, |m, s| m.max(s.abs())));
                }
            }
            Err(TryRecvError::Disconnected) => break,
            Err(TryRecvError::Empty) => std::thread::sleep(Duration::from_millis(10)),
        }

        if last_emit.elapsed() >= LEVEL_INTERVAL {
            last_emit = Instant::now();
            let level = level_from_rms(rms(&window));
            let _ = app.emit(
                LEVEL_EVENT,
                AudioLevel {
                    level,
                    peak,
                },
            );
            window.clear();

            // VAD: avisa cuando el turno parece terminado; la interfaz decide parar
            if let Some(turn) = detector.push(level, LEVEL_INTERVAL.as_millis() as f64) {
                log::info!(
                    "Turno terminado ({}): {} ms de voz en {} ms",
                    match turn.reason {
                        TurnReason::Silence => "silencio",
                        TurnReason::MaxDuration => "duración máxima",
                    },
                    turn.speech_ms,
                    turn.total_ms
                );
                let _ = app.emit(TURN_EVENT, turn);
            }
        }
    }

    // Último evento en cero para que la interfaz no se quede con el último valor
    let _ = app.emit(
        LEVEL_EVENT,
        AudioLevel {
            level: 0.0,
            peak,
        },
    );
}

/// Guarda muestras en la grabacion en curso, sin pasar del limite de memoria.
fn store_samples(buffer: &Mutex<Vec<f32>>, samples: &[f32]) {
    let Ok(mut stored) = buffer.lock() else { return };

    let free = max_buffer_samples().saturating_sub(stored.len());
    if free == 0 {
        return
    }
    let take = samples.len().min(free);
    stored.extend_from_slice(&samples[..take]);
}

/// Deja un solo canal: el pipeline de reconocimiento trabaja en mono.
/// `channels` es la cantidad de canales que trae el dispositivo.
pub fn downmix(chunk: &[f32], channels: u16) -> Vec<f32> {
    let target = CHANNELS.max(1);
    if channels <= target {
        return chunk.to_vec()
    }
    chunk
        .iter()
        .step_by((channels as usize) / (target as usize))
        .copied()
        .collect()
}

/// Raíz media cuadrada de la señal.
pub fn rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0
    }
    let sum: f64 = samples.iter().map(|s| (*s as f64) * (*s as f64)).sum();
    (sum / samples.len() as f64).sqrt() as f32
}

/// Convierte un RMS a un nivel 0..1 para la interfaz (-60 dBFS o menos es silencio).
pub fn level_from_rms(value: f32) -> f32 {
    if value <= 0.0 {
        return 0.0
    }
    let db = 20.0 * value.log10();
    ((db + 60.0) / 60.0).clamp(0.0, 1.0)
}

/// Remuestreador lineal: lleva la frecuencia del dispositivo a la del pipeline.
pub struct Resampler {
    /// Muestras de entrada por cada muestra de salida
    ratio: f64,
    /// Historial de muestras de entrada todavía sin consumir
    buffer: Vec<f32>,
    /// Posición (en muestras de entrada) de la próxima muestra de salida
    next_position: f64,
}

impl Resampler {
    pub fn new(input_rate: u32, output_rate: u32) -> Self {
        Self {
            ratio: input_rate as f64 / output_rate as f64,
            buffer: Vec::new(),
            next_position: 0.0,
        }
    }

    /// Recibe una tanda de muestras de entrada y devuelve las de salida correspondientes.
    pub fn push(&mut self, input: &[f32]) -> Vec<f32> {
        if input.is_empty() {
            return Vec::new()
        }

        self.buffer.extend_from_slice(input);
        let mut out = Vec::with_capacity((input.len() as f64 / self.ratio).ceil() as usize + 1);

        while self.next_position + 1.0 < self.buffer.len() as f64 {
            let index = self.next_position.floor() as usize;
            let frac = (self.next_position - index as f64) as f32;
            let a = self.buffer[index];
            let b = self.buffer[index + 1];
            out.push(a + (b - a) * frac);
            self.next_position += self.ratio;
        }

        // Se libera lo ya consumido, dejando la muestra de contorno para interpolar
        let consumed = (self.next_position - self.ratio - 1.0).max(0.0) as usize;
        if consumed > 0 && consumed <= self.buffer.len() {
            self.buffer.drain(..consumed);
            self.next_position -= consumed as f64;
        }

        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_rms_de_una_senal_conocida() {
        let samples = [0.5f32, -0.5, 0.5, -0.5];
        assert!((rms(&samples) - 0.5).abs() < 1e-6);
        assert_eq!(rms(&[]), 0.0);
    }

    #[test]
    fn el_nivel_mapea_el_silencio_y_la_senal_llena() {
        assert_eq!(level_from_rms(0.0), 0.0);
        assert!((level_from_rms(1.0) - 1.0).abs() < 1e-6);
        // -60 dBFS es el suelo de la escala
        assert!(level_from_rms(0.001) < 0.05);
    }

    #[test]
    fn el_remuestreo_conserva_la_forma() {
        // 48 kHz -> 16 kHz: de cada 3 muestras de entrada sale 1
        let input: Vec<f32> = (0..30).map(|i| i as f32).collect();
        let mut resampler = Resampler::new(48_000, 16_000);
        let out = resampler.push(&input);

        assert_eq!(out.len(), 10);
        assert!((out[0] - 0.0).abs() < 1e-3);
        assert!((out[9] - 27.0).abs() < 1e-3);
    }

    #[test]
    fn el_remuestreo_no_pierde_muestras_entre_tandas() {
        let mut resampler = Resampler::new(48_000, 16_000);
        let first: Vec<f32> = (0..4).map(|i| i as f32).collect();
        let second: Vec<f32> = (4..8).map(|i| i as f32).collect();

        let a = resampler.push(&first);
        let b = resampler.push(&second);

        // 8 muestras de entrada a 16 kHz son 2.67 de salida: ninguna se pierde
        assert!(a.len() + b.len() >= 2);
        assert_eq!(a[0], 0.0);
    }

    #[test]
    fn el_downmix_deja_un_solo_canal() {
        assert_eq!(downmix(&[1.0, 2.0, 3.0, 4.0], 2), vec![1.0, 3.0]);
        assert_eq!(downmix(&[1.0, 2.0], 1), vec![1.0, 2.0]);
    }

    #[test]
    fn la_grabacion_no_pasa_del_limite_de_memoria() {
        let buffer = Mutex::new(Vec::new());

        store_samples(&buffer, &[0.1f32; 10]);
        assert_eq!(buffer.lock().unwrap().len(), 10);

        // Se llena hasta el tope y lo que sobre se descarta
        store_samples(&buffer, &vec![0.2f32; max_buffer_samples() + 100]);
        assert_eq!(buffer.lock().unwrap().len(), max_buffer_samples());
    }

    #[test]
    fn el_estado_detenido_no_lleva_dispositivo() {
        let state = RecordingState::stopped();
        assert!(!state.recording);
        assert!(state.device.is_none());
        assert!(state.sample_rate.is_none());
    }

    fn voice(policy: &TurnPolicy) -> f32 {
        policy.speech_level + 0.1
    }

    #[test]
    fn el_turno_termina_cuando_cesa_la_voz() {
        let policy = TurnPolicy::default();
        let voz = voice(&policy);
        let mut detector = TurnDetector::new(policy);
        let dt = 100.0;

        // 1 s de voz: nada que reportar todavía
        for _ in 0..10 {
            assert!(detector.push(voz, dt).is_none());
        }
        // Silencio: el turno termina al pasar el umbral (700 ms)
        assert!(detector.push(0.0, dt).is_none());
        let turn = (0..8)
            .filter_map(|_| detector.push(0.0, dt))
            .next()
            .expect("el turno debe terminar tras el silencio");

        assert_eq!(turn.reason, TurnReason::Silence);
        assert_eq!(turn.speech_ms, 1000);
        // 1 s de voz + 700 ms de silencio hasta el disparo
        assert_eq!(turn.total_ms, 1700);
    }

    #[test]
    fn los_ruidos_cortos_no_cierran_el_turno() {
        let policy = TurnPolicy::default();
        let voz = voice(&policy);
        let mut detector = TurnDetector::new(policy);
        let dt = 100.0;

        // Un solo pulso de voz (100 ms < mínimo de 200 ms) y luego silencio
        assert!(detector.push(voz, dt).is_none());
        for _ in 0..15 {
            assert!(detector.push(0.0, dt).is_none());
        }
        // Y la señal sigue viva: puede haber un turno de verdad después
        assert!(detector.push(voz, dt).is_none());
    }

    #[test]
    fn el_turno_largo_se_corta_en_la_duracion_maxima() {
        let mut policy = TurnPolicy::default();
        policy.max_duration_ms = 1_000.0;
        let mut detector = TurnDetector::new(policy);
        let dt = 100.0;

        for _ in 0..9 {
            assert!(detector.push(0.0, dt).is_none());
        }
        let turn = detector
            .push(0.0, dt)
            .expect("la duración máxima debe cortar el turno");
        assert_eq!(turn.reason, TurnReason::MaxDuration);
        assert_eq!(turn.total_ms, 1_000);
    }

    #[test]
    fn el_detector_solo_avisa_una_vez() {
        let mut policy = TurnPolicy::default();
        policy.max_duration_ms = 500.0;
        let mut detector = TurnDetector::new(policy);

        for _ in 0..10 {
            detector.push(0.0, 100.0);
        }
        // Los siguientes avisos sobran: la interfaz ya(paró o va a parar)
        assert!(detector.push(0.0, 100.0).is_none());
    }
}