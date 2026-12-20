import { describe, expect, it, vi, beforeEach } from 'vitest'
import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { invoke } from '@tauri-apps/api/core'
import MicSelect from './MicSelect'
import { mockInvoke } from '../test-setup'

const DISPOSITIVOS = [
  { name: 'MacBook Pro Microphone', is_default: true },
  { name: 'External Mic', is_default: false },
]

describe('MicSelect', () => {
  beforeEach(() => {
    localStorage.clear()
    vi.mocked(invoke).mockReset()
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === 'list_input_devices') return DISPOSITIVOS
      return undefined
    })
  })

  it('lista los micrófonos del sistema con el default primero', async () => {
    render(<MicSelect />)

    await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('list_input_devices'))
    const select = screen.getByTestId('settings-mic')
    // Predeterminado + 2 dispositivos del mock
    expect(select.querySelectorAll('option')).toHaveLength(3)
    expect(select).toHaveValue('')
  })

  it('la elección se guarda al instante', async () => {
    render(<MicSelect />)
    await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('list_input_devices'))

    await userEvent.selectOptions(screen.getByTestId('settings-mic'), 'External Mic')
    expect(JSON.parse(localStorage.getItem('ingles-teacher.settings') ?? '{}')).toEqual({
      voice: null,
      rate: 150,
      inputDevice: 'External Mic',
    })
  })

  it('arranca con el micrófono guardado', async () => {
    localStorage.setItem('ingles-teacher.settings', JSON.stringify({ inputDevice: 'External Mic' }))
    render(<MicSelect />)

    await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('list_input_devices'))
    expect(screen.getByTestId('settings-mic')).toHaveValue('External Mic')
  })

  it('si el backend falla, lo muestra y deshabilita el selector', async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === 'list_input_devices') throw new Error('No se pudieron listar los micrófonos')
      return undefined
    })

    render(<MicSelect />)

    await waitFor(() => expect(screen.getByTestId('settings-mic-error')).toBeVisible())
    expect(screen.getByTestId('settings-mic-error')).toHaveTextContent('No se pudieron listar')
    expect(screen.getByTestId('settings-mic')).toBeDisabled()
  })
})