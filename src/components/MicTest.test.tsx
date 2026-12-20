import { describe, expect, it, vi, beforeEach } from 'vitest'
import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { invoke } from '@tauri-apps/api/core'
import MicTest from './MicTest'
import { mockInvoke, mockListen } from '../test-setup'

const estadoOk = { recording: true, device: 'Micrófono', sample_rate: 48000, channels: 1 }

/** Dispara un evento como si lo emitiera el backend (toma la última suscripción). */
function emitEvent(event: string, payload: unknown) {
  const calls = mockListen.mock.calls as unknown as Array<[string, (e: { payload: unknown }) => void]>
  const handler = [...calls].reverse().find(([name]) => name === event)?.[1]
  handler?.({ payload })
}

describe('MicTest', () => {
  beforeEach(() => {
    vi.mocked(invoke).mockReset()
    // El mock de listen() resuelve a la funcion que cancela la suscripcion
    mockListen.mockImplementation(() => Promise.resolve(vi.fn()))
  })

  it('empieza a escuchar y muestra el dispositivo', async () => {
    vi.mocked(invoke).mockResolvedValue(estadoOk)
    render(<MicTest />)

    await userEvent.click(screen.getByTestId('mic-toggle'))

    await waitFor(() => expect(screen.getByTestId('mic-info')).toHaveTextContent('Micrófono · 48000 Hz · 1 canal(es)'))
    expect(mockInvoke).toHaveBeenCalledWith('start_listening', { device: null })
    expect(screen.getByTestId('mic-toggle')).toHaveTextContent('Detener')
  })

  it('detiene la escucha', async () => {
    vi.mocked(invoke).mockResolvedValue(estadoOk)
    render(<MicTest />)

    const button = screen.getByTestId('mic-toggle')
    await userEvent.click(button)
    await waitFor(() => expect(button).toHaveTextContent('Detener'))

    await userEvent.click(button)
    await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('stop_listening'))
    await waitFor(() => expect(screen.getByTestId('mic-info')).toHaveTextContent('Detenido'))
  })

  it('muestra el error cuando el backend falla', async () => {
    vi.mocked(invoke).mockRejectedValue(new Error('Sin permiso de micrófono'))
    render(<MicTest />)

    await userEvent.click(screen.getByTestId('mic-toggle'))

    await waitFor(() => expect(screen.getByTestId('mic-error')).toHaveTextContent('Sin permiso de micrófono'))
    expect(screen.getByRole('alert')).toBeInTheDocument()
  })

  it('el fin de turno por silencio detiene la escucha solo', async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === 'start_listening') return estadoOk
      if (cmd === 'recorded_seconds') return 2.4
      return undefined
    })
    render(<MicTest />)

    await userEvent.click(screen.getByTestId('mic-toggle'))
    await waitFor(() => expect(screen.getByTestId('mic-toggle')).toHaveTextContent('Detener'))

    emitEvent('turn-complete', { reason: 'silence', speech_ms: 1200, total_ms: 2400 })

    await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('stop_listening'))
    await waitFor(() => expect(screen.getByTestId('mic-toggle')).toHaveTextContent('Empezar a escuchar'))
    expect(screen.getByTestId('turn-note')).toHaveTextContent('Hiciste una pausa: turno terminado.')
    expect(screen.getByTestId('mic-info')).toHaveTextContent('Grabado: 2.4 s')
    // El botón de transcribir queda disponible sin haber pulsado nada más
    expect(screen.getByTestId('mic-transcribe')).toBeEnabled()
  })

  it('el fin de turno por duración máxima se avisa distinto', async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === 'start_listening') return estadoOk
      return undefined
    })
    render(<MicTest />)

    await userEvent.click(screen.getByTestId('mic-toggle'))
    await waitFor(() => expect(screen.getByTestId('mic-toggle')).toHaveTextContent('Detener'))

    emitEvent('turn-complete', { reason: 'max_duration', speech_ms: 20000, total_ms: 20000 })

    await waitFor(() => expect(screen.getByTestId('turn-note')).toHaveTextContent('Se alcanzó la duración máxima.'))
  })

  it('un fin de turno cuando no se está grabando se ignora', async () => {
    vi.mocked(invoke).mockResolvedValue(estadoOk)
    render(<MicTest />)

    emitEvent('turn-complete', { reason: 'silence', speech_ms: 500, total_ms: 1200 })

    // No se llama a stop_listening ni aparece el aviso
    expect(mockInvoke).not.toHaveBeenCalledWith('stop_listening')
    expect(screen.queryByTestId('turn-note')).not.toBeInTheDocument()
  })
})