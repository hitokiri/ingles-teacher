import { beforeEach, describe, expect, it } from 'vitest'
import { DEFAULT_SETTINGS, RATE_MAX, RATE_MIN, loadSettings, saveSettings } from './settings'

describe('preferencias de la aplicación', () => {
  beforeEach(() => {
    localStorage.clear()
  })

  it('sin nada guardado devuelve los defaults', () => {
    expect(loadSettings()).toEqual(DEFAULT_SETTINGS)
  })

  it('guardar y cargar conserva la configuración', () => {
    saveSettings({ voice: 'Alex', rate: 170, inputDevice: 'External Mic' })
    expect(loadSettings()).toEqual({ voice: 'Alex', rate: 170, inputDevice: 'External Mic' })
  })

  it('un guardado dañado no rompe el arranque', () => {
    localStorage.setItem('ingles-teacher.settings', '{esto no es json')
    expect(loadSettings()).toEqual(DEFAULT_SETTINGS)
  })

  it('valores incompletos o fuera de rango se sanean', () => {
    localStorage.setItem('ingles-teacher.settings', JSON.stringify({ voice: '  ', rate: 9999 }))
    expect(loadSettings().voice).toBeNull()
    expect(loadSettings().rate).toBe(RATE_MAX)

    localStorage.setItem('ingles-teacher.settings', JSON.stringify({ rate: 'rapido' }))
    expect(loadSettings()).toEqual(DEFAULT_SETTINGS)
  })

  it('el rango del deslizador coincide con el del backend', () => {
    // tts::MIN_RATE / tts::MAX_RATE en Rust
    expect(RATE_MIN).toBe(100)
    expect(RATE_MAX).toBe(250)
  })
})