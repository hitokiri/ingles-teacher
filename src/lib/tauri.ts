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

/** Un modelo de conversación (el compañero) del catalogo. */
export interface LlmModelInfo {
  id: string
  name: string
  description: string
  /** Bondades: por qué elegirlo */
  pros: string[]
  /** Debilidades: qué se paga a cambio */
  cons: string[]
  filename: string
  size_mb: number
  is_downloaded: boolean
  is_downloading: boolean
  download_progress: number
  /** Es el que usa el compañero ahora mismo */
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

/** Cuantificación del score de pronunciación (umbrales de PLAN §5.4). */
export type Verdict = 'correct' | 'close' | 'review' | 'wrong'

/** Tipo de problema al comparar fonemas. */
export type IssueKind = 'substituted' | 'missing' | 'extra' | 'not_recognized'

/** Un problema concreto entre lo esperado y lo oído. */
export interface PhonemeIssue {
  /** Fonema esperado en ARPAbet (o la palabra entera si not_recognized) */
  expected: string
  /** Fonema esperado en IPA, para mostrar */
  expected_display: string
  /** Nombre amigable del esperado («la «th» de «think»»), null a nivel de palabra */
  expected_sound: string | null
  /** Fonema oído, si lo hubo */
  heard: string | null
  /** Fonema oído en IPA */
  heard_display: string | null
  /** Nombre amigable del oído, null a nivel de palabra */
  heard_sound: string | null
  kind: IssueKind
  /** Consejo articular en español */
  tip: string | null
  /** ¿Confusión típica de hispanohablantes? */
  typical: boolean
}

/** Cómo salió una palabra del ejercicio. */
export interface WordScore {
  expected: string
  heard: string
  /** 0..100 */
  score: number
  expected_ipa: string
  heard_ipa: string
  /** ¿Lo oído estaba en el diccionario fonético? */
  heard_in_dict: boolean
}

/** Resultado de puntuar la pronunciación de una palabra o frase. */
export interface PronunciationScore {
  target: string
  heard: string
  /** 0..100 */
  score: number
  verdict: Verdict
  words: WordScore[]
  /** Como máximo 2 correcciones */
  issues: PhonemeIssue[]
}

/** Forma del contorno de entonación de una grabación. */
export type Contour = 'falling' | 'rising' | 'flat' | 'no-voice'

/** Informe de prosodia (entonación y ritmo) de una grabación. */
export interface ProsodyReport {
  /** Fracción de cuadros con voz (0..1) */
  voiced_fraction: number
  /** Tono fundamental medio en Hz */
  mean_f0: number | null
  /** Desviación típica del F0 en Hz */
  f0_std: number | null
  /** Rango p10..p90 del F0 en Hz */
  f0_range: [number, number] | null
  /** Contorno muestreado como [tiempo en s, F0 en Hz] para la gráfica */
  contour: [number, number][]
  contour_shape: Contour
  /** Palabras por minuto de voz */
  words_per_minute: number | null
  /** Comentarios en claro (máximo 3) */
  notes: string[]
}

/** Nombres de los eventos que emite el backend. */
export const EVENTS = {
  audioLevel: 'audio-level',
  recordingState: 'recording-state',
  turnComplete: 'turn-complete',
  modelsUpdated: 'models-updated',
  modelDownloadProgress: 'model-download-progress',
  modelDownloadComplete: 'model-download-complete',
  llmModelsUpdated: 'llm-models-updated',
  llmDownloadProgress: 'llm-download-progress',
  llmDownloadComplete: 'llm-download-complete',
} as const

export async function health(): Promise<Health> {
  return invoke<Health>('health')
}

/** Un micrófono de entrada disponible (lo lista la sección Configuración). */
export interface InputDeviceInfo {
  name: string
  is_default: boolean
}

/** Empieza a escuchar el micrófono (en el dispositivo elegido, o el default). */
export async function startListening(device?: string | null): Promise<RecordingState> {
  return invoke<RecordingState>('start_listening', { device: device ?? null })
}

/** Los micrófonos disponibles en el sistema. */
export async function listInputDevices(): Promise<InputDeviceInfo[]> {
  return invoke<InputDeviceInfo[]>('list_input_devices')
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

/** Modelos de conversación (el compañero) disponibles para descargar. */
export async function listLlmModels(): Promise<LlmModelInfo[]> {
  return invoke<LlmModelInfo[]>('list_llm_models')
}

/** Descarga un modelo de conversación (el backend avisa del progreso por eventos). */
export async function downloadLlmModel(id: string): Promise<void> {
  await invoke<void>('download_llm_model', { id })
}

/** Cancela una descarga de modelo de conversación en curso. */
export async function cancelLlmDownload(id: string): Promise<void> {
  await invoke<void>('cancel_llm_download', { id })
}

/** Marca qué modelo de conversación usa el compañero. */
export async function selectLlmModel(id: string): Promise<void> {
  await invoke<void>('select_llm_model', { id })
}

/** Borra un modelo de conversación descargado. */
export async function deleteLlmModel(id: string): Promise<void> {
  await invoke<void>('delete_llm_model', { id })
}

/** Estado del modelo de conversación (comando `llm_status`): barato, solo mira el disco. */
export interface LlmStatus {
  available: boolean
  path: string | null
  dir: string
}

/** Un turno de la conversación: quien practica («user») o el compañero («assistant»). */
export interface LlmTurn {
  role: 'user' | 'assistant'
  text: string
}

/** Respuesta del compañero, con el hardware donde corrió. */
export interface LlmReply {
  text: string
  /** «GPU (Metal)» o «CPU» */
  device: string
  tokens_per_second: number
}

/** ¿Hay modelo de conversación instalado? */
export async function llmStatus(): Promise<LlmStatus> {
  return invoke<LlmStatus>('llm_status')
}

/**
 * Manda los turnos previos y recibe la respuesta del compañero (modelo local).
 * `topic` es el tema elegido en la interfaz (null = charla libre): afina el
 * prompt del compañero para que la charla gire alrededor de él.
 */
export async function llmChat(turns: LlmTurn[], topic?: string | null): Promise<LlmReply> {
  return invoke<LlmReply>('llm_chat', { turns, topic: topic ?? null })
}

/** Transcribe lo último grabado con el modelo activo. */
export async function transcribeLast(language?: string): Promise<Transcription> {
  return invoke<Transcription>('transcribe_last', { language: language ?? null })
}

/** Puntúa la pronunciación comparando el objetivo con lo reconocido. */
export async function scorePronunciation(target: string, heard: string): Promise<PronunciationScore> {
  return invoke<PronunciationScore>('score_pronunciation', { target, heard })
}

/** Analiza la prosodia (entonación y ritmo) de la última grabación. */
export async function analyzeProsody(words?: number): Promise<ProsodyReport> {
  return invoke<ProsodyReport>('analyze_prosody', { words: words ?? null })
}

/** Estado del modelo de alineación forzada (si está instalado y dónde). */
export interface AlignmentStatus {
  available: boolean
  dir: string
}

/** Un carácter alineado: etiqueta, intervalo en ms y calidad deGOP. */
export interface AlignedChar {
  /** Etiqueta alineada (la letra del texto) */
  label: number
  start_ms: number
  end_ms: number
  /** Goodness of Pronunciation: más bajo = menos parecido al modelo */
  gop: number
}

/** Resultado de la alineación forzada carácter a carácter. */
export interface Alignment {
  /** Letras del texto que se alinearon, en orden */
  chars: string[]
  /** Un tramo por carácter, en el mismo orden (la alineación forzada
   *  cubre todo el texto; el blanco final absorbe el silencio) */
  spans: AlignedChar[]
}

/** Si el modelo de alineación está en la carpeta de modelos. */
export async function getAlignmentStatus(): Promise<AlignmentStatus> {
  return invoke<AlignmentStatus>('alignment_status')
}

/** Alinea la última grabación con el texto objetivo (MMS-FA, local). */
export async function alignPronunciation(target: string): Promise<Alignment> {
  return invoke<Alignment>('align_pronunciation', { target })
}

/** Pronuncia la palabra modelo con la síntesis local del sistema (sin red). */
export async function speakReference(text: string, voice?: string | null, rate?: number): Promise<void> {
  return invoke<void>('speak_reference', { text, voice: voice ?? null, rate: rate ?? null })
}

/** Pronuncia cualquier texto con la síntesis local (sin red): el motor
 *  genérico que lee las respuestas del compañero con la voz y el ritmo
 *  elegidos en Configuración. */
export async function speak(text: string, voice?: string | null, rate?: number): Promise<void> {
  return invoke<void>('speak', { text, voice: voice ?? null, rate: rate ?? null })
}

/** Las voces inglesas disponibles para el audio de referencia. */
export async function listTtsVoices(): Promise<string[]> {
  return invoke<string[]>('list_tts_voices')
}

/** La última grabación como WAV en base64 (solo memoria, para reproducirla). */
export async function getLastRecordingWav(): Promise<string> {
  return invoke<string>('get_last_recording')
}

/** Suscripcion a un evento del backend; devuelve la funcion para cancelarla. */
export async function onEvent<T>(event: string, callback: (payload: T) => void): Promise<() => void> {
  const unlisten = await listen<T>(event, (e) => callback(e.payload))
  return unlisten
}