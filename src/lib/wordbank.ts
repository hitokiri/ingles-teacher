/**
 * Banco de palabras para el generador (offline, sin red).
 *
 * Curado pensando en hispanohablantes: cada nivel agrupa palabras por
 * dificultad de vocabulario y de pronunciación (los niveles medios y
 * altos concentran los sonidos que más cuestan: th, sh, pares vocálicos,
 * grupos consonánticos complicados).
 */

export type WordLevel = 'facil' | 'media' | 'dificil'
export type LevelFilter = WordLevel | 'todas'

export const LEVELS: Array<{ id: WordLevel; label: string }> = [
  { id: 'facil', label: 'Fácil' },
  { id: 'media', label: 'Media' },
  { id: 'dificil', label: 'Difícil' },
]

export const WORD_BANK: Record<WordLevel, string[]> = {
  facil: [
    'cat',
    'bed',
    'sun',
    'cup',
    'book',
    'red',
    'blue',
    'green',
    'house',
    'mouse',
    'water',
    'apple',
    'banana',
    'orange',
    'school',
    'friend',
    'sister',
    'table',
    'chair',
    'window',
    'flower',
    'happy',
    'dance',
    'drink',
    'sleep',
    'dream',
    'morning',
    'teacher',
    'pencil',
    'paper',
  ],
  media: [
    'think',
    'three',
    'bathroom',
    'brother',
    'father',
    'weather',
    'world',
    'work',
    'word',
    'short',
    'shirt',
    'shoe',
    'fish',
    'watch',
    'ship',
    'sheep',
    'full',
    'fool',
    'bad',
    'bud',
    'cherry',
    'journal',
    'young',
    'people',
  ],
  dificil: [
    'squirrel',
    'rural',
    'library',
    'february',
    'vocabulary',
    'pronounced',
    'rhythm',
    'sixth',
    'twelfth',
    'clothes',
    'comfortable',
    'environment',
    'opportunity',
    'necessarily',
    'ridiculous',
    'mysterious',
    'efficient',
    'sufficient',
    'surveillance',
    'melancholy',
  ],
}

/** Las palabras del nivel elegido (o todas, para probar suerte). */
export function pool(level: LevelFilter): string[] {
  return level === 'todas' ? Object.values(WORD_BANK).flat() : WORD_BANK[level]
}

/**
 * Palabra al azar del nivel, evitando repetir la que ya está escrita.
 * `rng` se puede inyectar para las pruebas.
 */
export function randomWord(level: LevelFilter, current: string, rng: () => number = Math.random): string {
  const words = pool(level)
  for (let tries = 0; tries < 10; tries += 1) {
    const word = words[Math.floor(rng() * words.length)]
    if (word !== current) return word
  }
  return words[Math.floor(rng() * words.length)]
}