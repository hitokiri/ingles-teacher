/**
 * Temas de conversación (vista Conversación).
 *
 * El compañero puede girar la charla alrededor de un tema: los sugeridos
 * viven aquí (curados para práctica de inglés) y los propios los agrega
 * quien practica. Los propios se guardan en localStorage —son gustos de la
 * interfaz, no datos del sistema— y así el e2e puede sembrarlos igual que
 * las preferencias.
 */

/** Temas sugeridos: cotidianos, con vocabulario útil para practicar. */
export const TOPICS_BUILT_IN: string[] = [
  'Viajes y vacaciones',
  'Comida y restaurantes',
  'Trabajo y estudios',
  'Películas y series',
  'Música',
  'Deportes y ejercicio',
  'Tecnología',
  'Familia y amigos',
  'Compras y dinero',
  'Salud y bienestar',
  'Clima y naturaleza',
  'Tiempo libre y hobbies',
]

const KEY = 'ingles-teacher.topics'

/** Los temas propios guardados; vacío si no hay o el guardado está dañado. */
export function loadCustomTopics(): string[] {
  try {
    const raw = localStorage.getItem(KEY)
    if (!raw) return []
    const parsed: unknown = JSON.parse(raw)
    if (!Array.isArray(parsed)) return []
    return parsed.filter(
      (t): t is string => typeof t === 'string' && t.trim().length > 0,
    ).map((t) => t.trim())
  } catch {
    return []
  }
}

export function saveCustomTopics(topics: string[]): void {
  try {
    localStorage.setItem(KEY, JSON.stringify(topics))
  } catch {
    // localStorage lleno o bloqueado: los temas se pierden al cerrar,
    // pero la conversación sigue funcionando (igual que settings.ts)
  }
}

/**
 * El nombre canónico de un tema ya conocido (sugerido o propio), sin
 * distinguir mayúsculas; null si no existe. Usar el canónico evita que el
 * selector pierda la selección por un «música» vs «Música».
 */
export function canonicalTopic(name: string): string | null {
  const wanted = name.trim().toLowerCase()
  if (!wanted) return null
  return [...TOPICS_BUILT_IN, ...loadCustomTopics()].find(
    (t) => t.toLowerCase() === wanted,
  ) ?? null
}
