import { describe, expect, it, vi, beforeEach } from 'vitest'
import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { invoke } from '@tauri-apps/api/core'
import ModelPicker from './ModelPicker'
import { mockInvoke, mockListen } from '../test-setup'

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

/** Dispara un evento como si lo emitiera el backend (toma la última suscripción). */
function emitEvent(event: string, payload: unknown) {
  const calls = mockListen.mock.calls as unknown as Array<[string, (e: { payload: unknown }) => void]>
  const handler = [...calls].reverse().find(([name]) => name === event)?.[1]
  handler?.({ payload })
}

describe('ModelPicker', () => {
  beforeEach(() => {
    vi.mocked(invoke).mockReset()
    mockListen.mockImplementation(() => Promise.resolve(vi.fn()))
    vi.mocked(invoke).mockResolvedValue([modelo])
  })

  it('muestra el catalogo con el tamaño de cada modelo', async () => {
    render(<ModelPicker />)

    await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('list_models'))
    expect(screen.getByTestId('model-tiny')).toBeVisible()
    expect(screen.getByTestId('model-tiny')).toHaveTextContent('78 MB')
    expect(screen.getByRole('button', { name: 'Descargar' })).toBeEnabled()
  })

  it('al pulsar Descargar pide la descarga al backend', async () => {
    render(<ModelPicker />)
    await waitFor(() => expect(screen.getByRole('button', { name: 'Descargar' })).toBeEnabled())

    await userEvent.click(screen.getByRole('button', { name: 'Descargar' }))

    await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('download_model', { id: 'tiny' }))
  })

  it('un fallo de descarga se le muestra al usuario', async () => {
    render(<ModelPicker />)
    await waitFor(() => expect(screen.getByTestId('model-tiny')).toBeVisible())

    emitEvent('model-download-complete', { id: 'tiny', ok: false, error: 'cayo la red' })

    await waitFor(() =>
      expect(screen.getByTestId('models-error')).toHaveTextContent('cayo la red'),
    )
    expect(screen.getByRole('alert')).toBeInTheDocument()
  })

  it('el exito de una descarga se confirma y se refresca la lista', async () => {
    // Tras descargar: el modelo esta en disco pero aun no activo -> aparece "Usar"
    vi.mocked(invoke).mockResolvedValue([{ ...modelo, is_downloaded: true, is_active: false }])
    render(<ModelPicker />)
    await waitFor(() => expect(screen.getByTestId('model-tiny')).toBeVisible())

    emitEvent('model-download-complete', { id: 'tiny', ok: true })

    await waitFor(() => expect(screen.getByTestId('models-note')).toHaveTextContent('descargado y verificado'))
    // Tras el exito la lista se vuelve a pedir y el modelo ya viene descargado
    await waitFor(() => expect(screen.getByRole('button', { name: 'Usar' })).toBeEnabled())
  })
})
