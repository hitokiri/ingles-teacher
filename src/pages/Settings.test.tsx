import { describe, expect, it, vi, beforeEach } from 'vitest'
import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { invoke } from '@tauri-apps/api/core'
import Settings from './Settings'
import { mockInvoke } from '../test-setup'

const modelo = {
  id: 'tiny',
  name: 'Tiny',
  description: 'El mas rapido.',
  filename: 'ggml-tiny.en.bin',
  size_mb: 77.7,
  is_downloaded: false,
  is_downloading: false,
  download_progress: 0,
  is_active: false,
  is_recommended: false,
}

const modeloLlm = {
  id: 'qwen3.5-2b-q4-km',
  name: 'Qwen3.5 2B · Q4_K_M',
  description: 'El equilibrio probado en la app.',
  pros: ['Rápido en Apple Silicon'],
  cons: ['Vocabulario más limitado que el 4B'],
  filename: 'Qwen3.5-2B-Q4_K_M.gguf',
  size_mb: 1221.5,
  is_downloaded: false,
  is_downloading: false,
  download_progress: 0,
  is_active: false,
  is_recommended: true,
}

describe('Settings (panel aparte)', () => {
  beforeEach(() => {
    localStorage.clear()
    vi.mocked(invoke).mockReset()
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === 'list_input_devices') return [{ name: 'MacBook Pro Microphone', is_default: true }]
      if (cmd === 'list_tts_voices') return ['Samantha']
      if (cmd === 'list_models') return [modelo]
      if (cmd === 'list_llm_models') return [modeloLlm]
      return undefined
    })
  })

  it('reúne las secciones: micrófono (con su prueba), voz, modelos y conversación', async () => {
    render(<Settings onBack={() => {}} />)

    await waitFor(() => expect(screen.getByTestId('settings-page')).toBeInTheDocument())
    expect(screen.getByTestId('settings-mic')).toBeVisible()
    // Elegir y comprobar el micrófono en el mismo lugar
    expect(screen.getByTestId('mic-toggle')).toBeVisible()
    expect(screen.getByTestId('settings-voice')).toBeVisible()
    expect(screen.getByTestId('model-tiny')).toBeVisible()
    // El catálogo del compañero, con sus bondades y debilidades
    expect(screen.getByTestId('llm-model-qwen3.5-2b-q4-km')).toBeVisible()
  })

  it('el botón volver avisa al padre', async () => {
    const onBack = vi.fn()
    render(<Settings onBack={onBack} />)

    await waitFor(() => expect(screen.getByTestId('settings-back')).toBeInTheDocument())
    await userEvent.click(screen.getByTestId('settings-back'))
    expect(onBack).toHaveBeenCalledOnce()
  })
})