import { describe, expect, it, vi } from 'vitest'
import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { invoke } from '@tauri-apps/api/core'
import App from './App'
import { MODULES } from './lib/modules'

describe('App', () => {
  it('muestra el nombre de la app y el mapa de modulos', async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === 'health') {
        return {
          ok: true,
          version: '0.1.0',
          os: 'macos',
          arch: 'aarch64',
          audio: { stt: false, tts: false },
        }
      }
      if (cmd === 'list_models') return []
      if (cmd === 'list_llm_models') return []
      if (cmd === 'llm_status') return { available: false, path: null, dir: '/m' }
      if (cmd === 'list_tts_voices') return []
      if (cmd === 'list_input_devices') return [{ name: 'MacBook Pro Microphone', is_default: true }]
      if (cmd === 'audio_state') return { recording: false, level: 0 }
      return undefined
    })

    render(<App />)

    expect(screen.getByRole('heading', { level: 1, name: 'Inglés Teacher' })).toBeInTheDocument()
    expect(screen.getByRole('status')).toBeInTheDocument()
    for (const m of MODULES) {
      expect(screen.getByTestId(`module-${m.id}`)).toBeInTheDocument()
    }
  })

  it('la configuración es una vista aparte que se abre y se cierra', async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === 'health') {
        return { ok: true, version: '0.1.0', os: 'macos', arch: 'aarch64', audio: { stt: false, tts: false } }
      }
      if (cmd === 'list_models') return []
      if (cmd === 'list_llm_models') return []
      if (cmd === 'llm_status') return { available: false, path: null, dir: '/m' }
      if (cmd === 'list_tts_voices') return []
      if (cmd === 'list_input_devices') return []
      if (cmd === 'audio_state') return { recording: false, level: 0 }
      return undefined
    })

    render(<App />)

    // En la página principal no están las tarjetas de configuración
    expect(screen.queryByTestId('settings-page')).not.toBeInTheDocument()

    await userEvent.click(screen.getByTestId('open-settings'))
    expect(screen.getByTestId('settings-page')).toBeInTheDocument()
    // Estando dentro, el botón del encabezado sobra: la vista tiene su volver
    expect(screen.queryByTestId('open-settings')).not.toBeInTheDocument()

    await userEvent.click(screen.getByTestId('settings-back'))
    expect(screen.queryByTestId('settings-page')).not.toBeInTheDocument()
    // La prueba de micrófono vive en la vista de configuración, no en la principal
    expect(screen.queryByTestId('mic-toggle')).not.toBeInTheDocument()
    expect(screen.getByTestId('pron-target')).toBeInTheDocument()
  })

  it('abrir y cerrar configuración no reinicia lo que se llevaba escrito', async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === 'health') {
        return { ok: true, version: '0.1.0', os: 'macos', arch: 'aarch64', audio: { stt: false, tts: false } }
      }
      if (cmd === 'list_models') return []
      if (cmd === 'list_llm_models') return []
      if (cmd === 'llm_status') return { available: false, path: null, dir: '/m' }
      if (cmd === 'list_tts_voices') return []
      if (cmd === 'list_input_devices') return []
      if (cmd === 'audio_state') return { recording: false, level: 0 }
      return undefined
    })

    render(<App />)
    await userEvent.type(screen.getByTestId('pron-target'), 'three')

    await userEvent.click(screen.getByTestId('open-settings'))
    expect(screen.getByTestId('settings-page')).toBeInTheDocument()

    await userEvent.click(screen.getByTestId('settings-back'))
    // La práctica se oculta, no se desmonta: la palabra sobrevive
    expect(screen.getByTestId('pron-target')).toHaveValue('three')
    expect(screen.getByTestId('pron-target')).toBeVisible()
  })

  it('la conversación es una vista aparte que se abre y se cierra', async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === 'health') {
        return { ok: true, version: '0.1.0', os: 'macos', arch: 'aarch64', audio: { stt: false, tts: false } }
      }
      if (cmd === 'list_models') return []
      if (cmd === 'list_llm_models') return []
      if (cmd === 'llm_status') return { available: false, path: null, dir: '/m' }
      if (cmd === 'list_tts_voices') return []
      if (cmd === 'list_input_devices') return []
      if (cmd === 'audio_state') return { recording: false, level: 0 }
      return undefined
    })

    render(<App />)

    await userEvent.click(screen.getByTestId('open-conversation'))
    expect(screen.getByTestId('conversation-page')).toBeVisible()
    // Estando dentro, los botones del encabezado sobran
    expect(screen.queryByTestId('open-conversation')).not.toBeInTheDocument()
    expect(screen.queryByTestId('open-settings')).not.toBeInTheDocument()

    await userEvent.click(screen.getByTestId('conversation-back'))
    // La vista se oculta (la charla sobrevive) y el encabezado vuelve
    expect(screen.getByTestId('conversation-page')).not.toBeVisible()
    expect(screen.getByTestId('open-conversation')).toBeInTheDocument()
  })
})