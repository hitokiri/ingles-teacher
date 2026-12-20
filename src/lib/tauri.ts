import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'

/** Estado del backend Rust (comando `health`). */
export interface Health {
  ok: boolean
  version: string
  os: string
  arch: string
  audio: {
    /** Motor de reconocimiento de voz cargado */
    stt: boolean
    /** Motor de voz (TTS) cargado */
    tts: boolean
  }
}

/** Evento que emite el backend con texto parcial mientras se habla. */
export interface PartialTranscript {
  text: string
  is_final: boolean
}

/** Nivel de audio que emite el backend mientras se escucha. */
export interface AudioLevel {
  /** 0..1 */
  level: number
  /** Pico desde que empezó la grabación, 0..1 */
  peak: number
}

/** Estado de la escucha del micrófono. */
export interface RecordingState {
  recording: boolean
  device: string | null
  sample_rate: number | null
  channels: number | null
}

/** Un modelo de reconocimiento de voz del catalogo. */
export interface ModelInfo {
  id: string
  name: string
  description: string
  filename: string
  size_mb: number
  is_downloaded: boolean
  is_downloading: boolean
  download_progress: number
  is_active: boolean
  is_recommended: boolean
}

/** Progreso de una descarga en curso. */
export interface ModelProgress {
  id: string
  downloaded: number
  total: number
  percentage: number
}

/** Fragmento de audio con su texto. */
export interface Segment {
  start: number
  end: number
  text: string
}

/** Resultado de transcribir una grabación. */
export interface Transcription {
  text: string
  segments: Segment[]
}

/** Motivo por el que terminó el turno de habla. */
export type TurnReason = 'silence' | 'max_duration'

/** Aviso de turno terminado que emite el backend (VAD por energía). */
export interface TurnComplete {
  reason: TurnReason
  /** Milisegundos de voz detectados en el turno */
  speech_ms: number
  /** Duración total (ms) de la grabación */
  total_ms: number
}

/** Resultado de una descarga de modelo terminada (éxito o fracaso). */
export interface ModelDownloadResult {
  id: string
  ok: boolean
  /** Mensaje de error cuando ok es false */
  error?: string
}

/** Nombres de los eventos que emite el backend. */
export const EVENTS = {
  audioLevel: 'audio-level',
  recordingState: 'recording-state',
  turnComplete: 'turn-complete',
  modelsUpdated: 'models-updated',
  modelDownloadProgress: 'model-download-progress',
  modelDownloadComplete: 'model-download-complete',
} as const

export async function health(): Promise<Health> {
  return invoke<Health>('health')
}

/** Empieza a escuchar el micrófono. */
export async function startListening(): Promise<RecordingState> {
  return invoke<RecordingState>('start_listening')
}

/** Detiene la escucha y libera el micrófono. */
export async function stopListening(): Promise<void> {
  await invoke<void>('stop_listening')
}

/** Si en este momento se está escuchando. */
export async function isRecording(): Promise<boolean> {
  return invoke<boolean>('audio_state')
}

/** Segundos de audio grabados en la última toma. */
export async function recordedSeconds(): Promise<number> {
  return invoke<number>('recorded_seconds')
}

/** Modelos de reconocimiento de voz disponibles. */
export async function listModels(): Promise<ModelInfo[]> {
  return invoke<ModelInfo[]>('list_models')
}

/** Descarga un modelo (el backend avisa del progreso por eventos). */
export async function downloadModel(id: string): Promise<void> {
  await invoke<void>('download_model', { id })
}

/** Cancela una descarga en curso. */
export async function cancelDownload(id: string): Promise<void> {
  await invoke<void>('cancel_download', { id })
}

/** Marca un modelo como activo. */
export async function selectModel(id: string): Promise<void> {
  await invoke<void>('select_model', { id })
}

/** Borra un modelo descargado. */
export async function deleteModel(id: string): Promise<void> {
  await invoke<void>('delete_model', { id })
}

/** Transcribe lo último grabado con el modelo activo. */
export async function transcribeLast(language?: string): Promise<Transcription> {
  return invoke<Transcription>('transcribe_last', { language: language ?? null })
}

/** Suscripcion a un evento del backend; devuelve la funcion para cancelarla. */
export async function onEvent<T>(event: string, callback: (payload: T) => void): Promise<() => void> {
  const unlisten = await listen<T>(event, (e) => callback(e.payload))
  return unlisten
}