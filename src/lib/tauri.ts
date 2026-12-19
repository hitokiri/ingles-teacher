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

export async function health(): Promise<Health> {
  return invoke<Health>('health')
}

/** Suscripcion a un evento del backend; devuelve la funcion para cancelarla. */
export async function onEvent<T>(event: string, callback: (payload: T) => void): Promise<() => void> {
  const unlisten = await listen<T>(event, (e) => callback(e.payload))
  return unlisten
}