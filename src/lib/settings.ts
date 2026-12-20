/**
 * Preferencias de la aplicación (sección Configuración).
 *
 * Viven en localStorage: son ajustes de la interfaz, no datos del sistema,
 * y así el e2e puede sembrarlos igual que el backend simulado. Si el
 * guardado está dañado o incompleto se regresan los defaults en vez de
 * romper la app al arrancar.
 */

export interface AppSettings {
  /** Nombre de la voz de referencia; null = la preferida del sistema. */
  voice: string | null
  /** Palabras por minuto del audio de referencia. */
  rate: number
  /** Micrófono elegido para grabar; null = el default del sistema. */
  inputDevice: string | null
}

export const DEFAULT_SETTINGS: AppSettings = { voice: null, rate: 150, inputDevice: null }

/** Rango del deslizador de ritmo (debe coincidir con tts::MIN/MAX_RATE). */
export const RATE_MIN = 100
export const RATE_MAX = 250

const KEY = 'ingles-teacher.settings'

export function loadSettings(): AppSettings {
  try {
    const raw = localStorage.getItem(KEY)
    if (!raw) return { ...DEFAULT_SETTINGS }
    const parsed = JSON.parse(raw) as Partial<AppSettings>
    const rate = typeof parsed.rate === 'number' && Number.isFinite(parsed.rate) ? Math.round(parsed.rate) : DEFAULT_SETTINGS.rate
    return {
      voice: typeof parsed.voice === 'string' && parsed.voice.trim() ? parsed.voice : null,
      rate: Math.min(RATE_MAX, Math.max(RATE_MIN, rate)),
      inputDevice: typeof parsed.inputDevice === 'string' && parsed.inputDevice.trim() ? parsed.inputDevice : null,
    }
  } catch {
    return { ...DEFAULT_SETTINGS }
  }
}

export function saveSettings(settings: AppSettings): void {
  try {
    localStorage.setItem(KEY, JSON.stringify(settings))
  } catch {
    // localStorage lleno o bloqueado: la preferencia se pierde al cerrar,
    // pero la app sigue funcionando con los defaults
  }
}