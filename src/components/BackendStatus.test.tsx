import { describe, expect, it, vi } from 'vitest'
import { render, screen, waitFor } from '@testing-library/react'
import { invoke } from '@tauri-apps/api/core'
import BackendStatus from './BackendStatus'

describe('BackendStatus', () => {
  it('muestra la version y el estado de los motores cuando el backend responde', async () => {
    vi.mocked(invoke).mockResolvedValue({
      ok: true,
      version: '0.1.0',
      os: 'macos',
      arch: 'aarch64',
      audio: { stt: true, tts: false },
    })

    render(<BackendStatus />)

    expect(screen.getByRole('status')).toHaveTextContent('Conectando')
    await waitFor(() => expect(screen.getByTestId('backend-status')).toHaveAttribute('data-state', 'online'))
    expect(screen.getByRole('status')).toHaveTextContent('v0.1.0')
    expect(screen.getByRole('status')).toHaveTextContent('STT listo')
    expect(screen.getByRole('status')).toHaveTextContent('TTS sin cargar')
  })

  it('avisa cuando no hay backend (navegador)', async () => {
    vi.mocked(invoke).mockRejectedValue(new Error('no tauri'))

    render(<BackendStatus />)

    await waitFor(() => expect(screen.getByTestId('backend-status')).toHaveAttribute('data-state', 'offline'))
    expect(screen.getByRole('status')).toHaveTextContent('Backend no disponible')
  })
})