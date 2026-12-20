import { describe, expect, it, vi } from 'vitest'
import { act, render, screen, waitFor } from '@testing-library/react'
import { invoke } from '@tauri-apps/api/core'
import BackendStatus from './BackendStatus'

describe('BackendStatus', () => {
  it('muestra la version y la disponibilidad real de los motores', async () => {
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
    expect(screen.getByRole('status')).toHaveTextContent('TTS no disponible')
  })

  it('avisa cuando no hay backend (navegador)', async () => {
    vi.mocked(invoke).mockRejectedValue(new Error('no tauri'))

    render(<BackendStatus />)

    await waitFor(() => expect(screen.getByTestId('backend-status')).toHaveAttribute('data-state', 'offline'))
    expect(screen.getByRole('status')).toHaveTextContent('Backend no disponible')
  })

  it('se actualiza sola cuando aparece un modelo (no se congela)', async () => {
    vi.useFakeTimers()
    const sinModelo = {
      ok: true,
      version: '0.1.0',
      os: 'macos',
      arch: 'aarch64',
      audio: { stt: false, tts: true },
    }
    const conModelo = { ...sinModelo, audio: { stt: true, tts: true } }
    vi.mocked(invoke).mockResolvedValueOnce(sinModelo).mockResolvedValue(conModelo)

    render(<BackendStatus />)
    // Deja resolver la consulta inicial (act vuelca el render de React)
    await act(async () => {
      await vi.advanceTimersByTimeAsync(0)
    })
    expect(screen.getByTestId('backend-status')).toHaveTextContent('STT sin modelo')

    // Al siguiente intervalo el modelo ya se descargó y la barra lo refleja
    await act(async () => {
      await vi.advanceTimersByTimeAsync(5000)
    })
    expect(screen.getByTestId('backend-status')).toHaveTextContent('STT listo')

    vi.useRealTimers()
  })
})