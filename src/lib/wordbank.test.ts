import { describe, expect, it } from 'vitest'
import { LEVELS, WORD_BANK, pool, randomWord } from './wordbank'

describe('wordbank', () => {
  it('cada nivel tiene palabras y son minúsculas simples', () => {
    for (const { id } of LEVELS) {
      const words = WORD_BANK[id]
      expect(words.length).toBeGreaterThanOrEqual(10)
      for (const word of words) {
        expect(word).toMatch(/^[a-z]+$/)
      }
      // Sin repetidas dentro del mismo nivel
      expect(new Set(words).size).toBe(words.length)
    }
  })

  it('pool de todas aplana los tres niveles', () => {
    expect(pool('todas')).toHaveLength(WORD_BANK.facil.length + WORD_BANK.media.length + WORD_BANK.dificil.length)
    expect(pool('media')).toEqual(WORD_BANK.media)
  })

  it('randomWord saca una palabra del nivel y no repite la actual', () => {
    let seed = 0
    // rng determinista que recorre el banco: nunca devuelve la palabra actual
    const rng = () => {
      seed = (seed + 1) % 17
      return seed / 17
    }
    for (const { id } of LEVELS) {
      const words = WORD_BANK[id]
      for (let i = 0; i < 20; i += 1) {
        const word = randomWord(id, words[0], rng)
        expect(words).toContain(word)
        expect(word).not.toBe(words[0])
      }
    }
  })

  it('con una rng constante acaba devolviendo algo del pool', () => {
    const word = randomWord('facil', 'zzz', () => 0.5)
    expect(WORD_BANK.facil).toContain(word)
  })
})