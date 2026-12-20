import { describe, expect, it, vi, beforeEach } from 'vitest'
import { render, screen, waitFor, fireEvent } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { invoke } from '@tauri-apps/api/core'
import SettingsPanel from './SettingsPanel'
import { mockInvoke } from '../test-setup'

const VOCES = ['Samantha', 'Alex', 'Daniel']

describe('SettingsPanel', () => {
  beforeEach(() => {
    localStorage.clear()
    vi.mocked(invoke).mockReset()
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === 'list_tts_voices') return VOCES
      return undefined
    })
  })

  it('carga las voces del sistema en el desplegable', async () => {
    render(<SettingsPanel />)

    await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('list_tts_voices'))
    const select = screen.getByTestId('settings-voice')
    // La opción automática más las del sistema
    expect(select.querySelectorAll('option')).toHaveLength(VOCES.length + 1)
    expect(select).toHaveValue('')
  })

  it('cambiar la voz o el ritmo se guarda al instante', async () => {
    render(<SettingsPanel />)
    await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('list_tts_voices'))

    await userEvent.selectOptions(screen.getByTestId('settings-voice'), 'Alex')
    expect(JSON.parse(localStorage.getItem('ingles-teacher.settings') ?? '{}')).toEqual({
      voice: 'Alex',
      rate: 150,
      inputDevice: null,
    })

    // jsdom no mueve el range con teclado; fireEvent.change es el camino
    // estándar para inputs controlados (el e2e lo prueba con teclado real)
    const slider = screen.getByTestId('settings-rate')
    fireEvent.change(slider, { target: { value: '160' } })
    expect(screen.getByTestId('settings-rate-value')).toHaveTextContent('160 ppm')
    expect(JSON.parse(localStorage.getItem('ingles-teacher.settings') ?? '{}').rate).toBe(160)
  })

  it('arranca con la configuración guardada', async () => {
    localStorage.setItem('ingles-teacher.settings', JSON.stringify({ voice: 'Daniel', rate: 170 }))
    render(<SettingsPanel />)

    await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('list_tts_voices'))
    expect(screen.getByTestId('settings-voice')).toHaveValue('Daniel')
    expect(screen.getByTestId('settings-rate-value')).toHaveTextContent('170 ppm')
  })

  it('si la plataforma no tiene síntesis, lo dice y esconde los controles', async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === 'list_tts_voices') throw new Error('TTS local empacado pendiente en esta plataforma')
      return undefined
    })

    render(<SettingsPanel />)

    await waitFor(() => expect(screen.getByTestId('settings-unavailable')).toBeVisible())
    expect(screen.getByTestId('settings-unavailable')).toHaveTextContent('TTS local empacado')
    expect(screen.queryByTestId('settings-voice')).not.toBeInTheDocument()
  })
})