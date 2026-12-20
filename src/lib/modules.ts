/** Modulos del producto (docs/PLAN.md §2). Estado visible para saber que sigue. */
export type ModuleState = 'listo' | 'en-progreso' | 'pendiente'

export interface ModuleInfo {
  id: string
  name: string
  description: string
  state: ModuleState
}

export const MODULES: ModuleInfo[] = [
  { id: 'audio', name: 'Captura de audio', description: 'Microfono, VAD y fin de turno', state: 'en-progreso' },
  { id: 'stt', name: 'Reconocimiento de voz', description: 'Habla a texto, en vivo y por lotes', state: 'en-progreso' },
  { id: 'pronunciation', name: 'Pronunciacion', description: 'Se dice correcta la palabra? Score y fonemas', state: 'en-progreso' },
  { id: 'conversation', name: 'Conversacion', description: 'Hablar con el companero y que te corrija', state: 'pendiente' },
  { id: 'vocabulary', name: 'Vocabulario', description: 'Palabras nuevas y repaso espaciado', state: 'pendiente' },
  { id: 'dictionary', name: 'Diccionario', description: 'Busqueda offline con fonetica y ejemplos', state: 'pendiente' },
  { id: 'games', name: 'Juegos', description: 'Matching, anagramas y armar dialogos', state: 'pendiente' },
  { id: 'progress', name: 'Progreso', description: 'Fonemas difíciles, nivel y historial', state: 'pendiente' },
]

export const STATE_LABEL: Record<ModuleState, string> = {
  listo: 'Listo',
  'en-progreso': 'En progreso',
  pendiente: 'Pendiente',
}