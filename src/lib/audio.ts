/**
 * Contratos de audio y pronunciacion (Fase 1 del plan, ver docs/PLAN.md §5).
 * El calculo vive en Rust; aqui solo vivan los tipos y la presentacion.
 */

export type Verdict = 'correct' | 'close' | 'review' | 'wrong'

export interface PhonemeResult {
  /** Fonema esperado (ARPAbet normalizado a IPA en la UI) */
  expected: string
  /** Fonema escuchado, si se pudo alinear */
  heard: string | null
  ok: boolean
  /** Consejo corto en espanol para ese fonema */
  tip: string | null
}

export interface PronunciationScore {
  /** Palabra que se debia decir */
  target: string
  /** Lo que reconocio el STT */
  heard: string
  /** 0-100 */
  score: number
  verdict: Verdict
  phonemes: PhonemeResult[]
  /** Confianza del STT (0-1) */
  confidence: number
  /** Confianza de que la palabra-alvo fue la dicha (0-1) */
  word_confidence: number
}

export const VERDICT_LABEL: Record<Verdict, string> = {
  correct: 'Correcta',
  close: 'Casi',
  review: 'Repasala',
  wrong: 'Incorrecta',
}

/** Umbrales iniciales del plan (§5.4); se calibran con el corpus de prueba. */
export function verdictFor(score: number): Verdict {
  if (score >= 85) return 'correct'
  if (score >= 65) return 'close'
  if (score >= 40) return 'review'
  return 'wrong'
}