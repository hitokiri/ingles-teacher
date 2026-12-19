import { describe, expect, it } from 'vitest'
import { VERDICT_LABEL, verdictFor } from './audio'

describe('verdictFor', () => {
  it.each([
    [100, 'correct'],
    [85, 'correct'],
    [84, 'close'],
    [65, 'close'],
    [64, 'review'],
    [40, 'review'],
    [39, 'wrong'],
    [0, 'wrong'],
  ] as const)('score %i -> %s', (score, expected) => {
    expect(verdictFor(score)).toBe(expected)
  })
})

describe('VERDICT_LABEL', () => {
  it('tiene etiqueta para cada veredicto', () => {
    expect(Object.keys(VERDICT_LABEL).sort()).toEqual(['close', 'correct', 'review', 'wrong'])
  })
})