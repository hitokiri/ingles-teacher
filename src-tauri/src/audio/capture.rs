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
use std::sync::Arc;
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

/// Evento con el que se avisa del nivel de audio (~10 veces por segundo).
pub const LEVEL_EVENT: &str = "audio-level";

/// Evento que avisa de empezar/terminar de escuchar.
pub const STATE_EVENT: &str = "recording-state";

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
    pub fn start(app: AppHandle) -> Result<Self, String> {
        let (status_tx, status_rx) = mpsc::channel::<Result<RecordingState, String>>();
        let stop = Arc::new(AtomicBool::new(false));

        let handle = {
            let stop = Arc::clone(&stop);
            std::thread::spawn(move || run(app, stop, status_tx))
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

/// Todo el ciclo de vida de la captura, en su propio hilo.
fn run(app: AppHandle, stop: Arc<AtomicBool>, status: Sender<Result<RecordingState, String>>) {
    let host = cpal::default_host();
    let device = match host.default_input_device() {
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

    consume(app, rx, stop, input_rate, channels);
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
fn consume(app: AppHandle, rx: Receiver<Vec<f32>>, stop: Arc<AtomicBool>, input_rate: u32, channels: u16) {
    let mut resampler = Resampler::new(input_rate, SAMPLE_RATE);
    let mut window: Vec<f32> = Vec::new();
    let mut peak = 0.0f32;
    let mut last_emit = Instant::now();

    while !stop.load(Ordering::SeqCst) {
        match rx.try_recv() {
            Ok(chunk) => {
                window.extend(resampler.push(&downmix(&chunk, channels)));
                peak = peak.max(window.iter().fold(0.0f32, |m, s| m.max(s.abs())));
            }
            Err(TryRecvError::Disconnected) => break,
            Err(TryRecvError::Empty) => std::thread::sleep(Duration::from_millis(10)),
        }

        if last_emit.elapsed() >= LEVEL_INTERVAL {
            last_emit = Instant::now();
            let payload = AudioLevel {
                level: level_from_rms(rms(&window)),
                peak,
            };
            let _ = app.emit(LEVEL_EVENT, payload);
            window.clear();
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
    fn el_estado_detenido_no_lleva_dispositivo() {
        let state = RecordingState::stopped();
        assert!(!state.recording);
        assert!(state.device.is_none());
        assert!(state.sample_rate.is_none());
    }
}