import { describe, expect, it, vi, beforeEach } from 'vitest'
import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { invoke } from '@tauri-apps/api/core'
import LlmModelPicker from './LlmModelPicker'
import { mockInvoke, mockListen } from '../test-setup'

const modelo = {
  id: 'qwen3.5-2b-q4-km',
  name: 'Qwen3.5 2B · Q4_K_M',
  description: 'El equilibrio probado en la app.',
  pros: ['Rápido en Apple Silicon', 'Ligero en memoria'],
  cons: ['Vocabulario más limitado que el 4B'],
  filename: 'Qwen3.5-2B-Q4_K_M.gguf',
  size_mb: 1221.5,
  is_downloaded: false,
  is_downloading: false,
  download_progress: 0,
  is_active: false,
  is_recommended: true,
}

/** Dispara un evento como si lo emitiera el backend (toma la última suscripción). */
function emitEvent(event: string, payload: unknown) {
  const calls = mockListen.mock.calls as unknown as Array<[string, (e: { payload: unknown }) => void]>
  const handler = [...calls].reverse().find(([name]) => name === event)?.[1]
  handler?.({ payload })
}

describe('LlmModelPicker', () => {
  beforeEach(() => {
    vi.mocked(invoke).mockReset()
    mockListen.mockImplementation(() => Promise.resolve(vi.fn()))
    vi.mocked(invoke).mockResolvedValue([modelo])
  })

  it('muestra el catalogo con tamano, bondades y debilidades', async () => {
    render(<LlmModelPicker />)

    await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('list_llm_models'))
    const card = screen.getByTestId('llm-model-qwen3.5-2b-q4-km')
    expect(card).toBeVisible()
    expect(card).toHaveTextContent('1222 MB')
    expect(card).toHaveTextContent('Recomendado')
    // La decision de descarga es informada: se ve que gana y que paga
    expect(card).toHaveTextContent('Rápido en Apple Silicon')
    expect(card).toHaveTextContent('Vocabulario más limitado que el 4B')
    expect(screen.getByRole('button', { name: 'Descargar' })).toBeEnabled()
  })

  it('al pulsar Descargar pide la descarga al backend', async () => {
    render(<LlmModelPicker />)
    await waitFor(() => expect(screen.getByRole('button', { name: 'Descargar' })).toBeEnabled())

    await userEvent.click(screen.getByRole('button', { name: 'Descargar' }))

    await waitFor(() =>
      expect(mockInvoke).toHaveBeenCalledWith('download_llm_model', { id: 'qwen3.5-2b-q4-km' }),
    )
  })

  it('un fallo de descarga se le muestra al usuario', async () => {
    render(<LlmModelPicker />)
    await waitFor(() => expect(screen.getByTestId('llm-model-qwen3.5-2b-q4-km')).toBeVisible())

    emitEvent('llm-download-complete', { id: 'qwen3.5-2b-q4-km', ok: false, error: 'cayo la red' })

    await waitFor(() =>
      expect(screen.getByTestId('llm-models-error')).toHaveTextContent('cayo la red'),
    )
    expect(screen.getByRole('alert')).toBeInTheDocument()
  })

  it('el exito de una descarga se confirma y se refresca la lista', async () => {
    // Tras descargar: el modelo esta en disco pero aun no activo -> aparece "Usar"
    vi.mocked(invoke).mockResolvedValue([{ ...modelo, is_downloaded: true, is_active: false }])
    render(<LlmModelPicker />)
    await waitFor(() => expect(screen.getByTestId('llm-model-qwen3.5-2b-q4-km')).toBeVisible())

    emitEvent('llm-download-complete', { id: 'qwen3.5-2b-q4-km', ok: true })

    await waitFor(() =>
      expect(screen.getByTestId('llm-models-note')).toHaveTextContent('descargado y verificado'),
    )
    // Tras el exito la lista se vuelve a pedir y el modelo ya viene descargado
    await waitFor(() => expect(screen.getByRole('button', { name: 'Usar' })).toBeEnabled())
  })
})