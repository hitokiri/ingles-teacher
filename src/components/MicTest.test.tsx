import { describe, expect, it, vi, beforeEach } from 'vitest'
import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { invoke } from '@tauri-apps/api/core'
import MicTest from './MicTest'
import { mockInvoke } from '../test-setup'

const estadoOk = { recording: true, device: 'Micrófono', sample_rate: 48000, channels: 1 }

describe('MicTest', () => {
  beforeEach(() => {
    vi.mocked(invoke).mockReset()
  })

  it('empieza a escuchar y muestra el dispositivo', async () => {
    vi.mocked(invoke).mockResolvedValue(estadoOk)
    render(<MicTest />)

    await userEvent.click(screen.getByTestId('mic-toggle'))

    await waitFor(() => expect(screen.getByTestId('mic-info')).toHaveTextContent('Micrófono · 48000 Hz · 1 canal(es)'))
    expect(mockInvoke).toHaveBeenCalledWith('start_listening')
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
})