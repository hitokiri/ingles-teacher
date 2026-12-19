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

/** Nombres de los eventos que emite el backend. */
export const EVENTS = {
  audioLevel: 'audio-level',
  recordingState: 'recording-state',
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

/** Suscripcion a un evento del backend; devuelve la funcion para cancelarla. */
export async function onEvent<T>(event: string, callback: (payload: T) => void): Promise<() => void> {
  const unlisten = await listen<T>(event, (e) => callback(e.payload))
  return unlisten
}