import { describe, expect, it, vi, beforeEach } from 'vitest'
import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { invoke } from '@tauri-apps/api/core'
import PronunciationPractice from './PronunciationPractice'
import { mockInvoke, mockListen } from '../test-setup'
import type { PronunciationScore } from '../lib/tauri'

const estadoOk = { recording: true, device: 'Micrófono', sample_rate: 48000, channels: 1 }

const resultado: PronunciationScore = {
  target: 'think',
  heard: 'sink',
  score: 83,
  verdict: 'close',
  words: [
    {
      expected: 'think',
      heard: 'sink',
      score: 83,
      expected_ipa: 'ˈθɪŋk',
      heard_ipa: 'ˈsɪŋk',
      heard_in_dict: true,
    },
  ],
  issues: [
    {
      expected: 'TH',
      expected_display: 'θ',
      heard: 'S',
      heard_display: 's',
      kind: 'substituted',
      tip: 'Pon la punta de la lengua entre los dientes',
      typical: true,
    },
  ],
}

/** Dispara un evento como si lo emitiera el backend (toma la última suscripción). */
function emitEvent(event: string, payload: unknown) {
  const calls = mockListen.mock.calls as unknown as Array<[string, (e: { payload: unknown }) => void]>
  const handler = [...calls].reverse().find(([name]) => name === event)?.[1]
  handler?.({ payload })
}

/** Backend simulado: graba 1.4 s y "escucha" sink. */
function backendOk() {
  vi.mocked(invoke).mockImplementation(async (cmd: string) => {
    if (cmd === 'start_listening') return estadoOk
    if (cmd === 'recorded_seconds') return 1.4
    if (cmd === 'transcribe_last') return { text: 'sink', segments: [] }
    if (cmd === 'score_pronunciation') return resultado
    return undefined
  })
}

/** Escribe el objetivo y graba una toma completa (start + stop). */
async function grabarToma(word = 'think') {
  await userEvent.type(screen.getByTestId('pron-target'), word)
  await userEvent.click(screen.getByTestId('pron-record'))
  await waitFor(() => expect(screen.getByTestId('pron-record')).toHaveTextContent('Detener'))
  await userEvent.click(screen.getByTestId('pron-record'))
  await waitFor(() => expect(screen.getByTestId('pron-record')).toHaveTextContent('Grabar'))
}

describe('PronunciationPractice', () => {
  beforeEach(() => {
    vi.mocked(invoke).mockReset()
    mockListen.mockImplementation(() => Promise.resolve(vi.fn()))
  })

  it('muestra el campo de palabra objetivo con su etiqueta', () => {
    render(<PronunciationPractice />)
    const input = screen.getByTestId('pron-target')
    expect(input).toBeVisible()
    expect(screen.getByLabelText('Palabra objetivo')).toBe(input)
  })

  it('sin palabra ni audio no se puede puntuar', () => {
    render(<PronunciationPractice />)
    expect(screen.getByTestId('pron-practice')).toBeDisabled()
  })

  it('grabar empieza la escucha y detener la deja lista', async () => {
    backendOk()
    render(<PronunciationPractice />)

    await userEvent.click(screen.getByTestId('pron-record'))
    await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('start_listening'))
    expect(screen.getByTestId('pron-record')).toHaveTextContent('Detener')

    await userEvent.click(screen.getByTestId('pron-record'))
    await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('stop_listening'))
    expect(screen.getByTestId('pron-record')).toHaveTextContent('Grabar')
    // Con palabra vacía sigue sin poder puntuarse (aunque haya audio)
    expect(screen.getByTestId('pron-practice')).toBeDisabled()
  })

  it('el fin de turno del VAD detiene la escucha solo', async () => {
    backendOk()
    render(<PronunciationPractice />)

    await userEvent.click(screen.getByTestId('pron-record'))
    await waitFor(() => expect(screen.getByTestId('pron-record')).toHaveTextContent('Detener'))

    emitEvent('turn-complete', { reason: 'silence', speech_ms: 900, total_ms: 1400 })

    await waitFor(() => expect(screen.getByTestId('pron-record')).toHaveTextContent('Grabar'))
    expect(screen.getByTestId('turn-note')).toHaveTextContent('Hiciste una pausa')
    // Con la toma lista, basta escribir la palabra para poder puntuar
    await userEvent.type(screen.getByTestId('pron-target'), 'think')
    expect(screen.getByTestId('pron-practice')).toBeEnabled()
  })

  it('transcribe, puntúa y muestra score con IPA y consejo', async () => {
    backendOk()
    render(<PronunciationPractice />)
    await grabarToma()

    await userEvent.click(screen.getByTestId('pron-practice'))

    await waitFor(() =>
      expect(mockInvoke).toHaveBeenCalledWith('score_pronunciation', { target: 'think', heard: 'sink' }),
    )
    expect(screen.getByTestId('pron-score')).toHaveTextContent('83')
    expect(screen.getByTestId('pron-verdict')).toHaveTextContent('Casi')
    expect(screen.getByTestId('pron-heard')).toHaveTextContent('sink')

    const issues = screen.getByTestId('pron-issues')
    // La interfaz muestra IPA, no ARPAbet (PLAN §5.2)
    expect(issues).toHaveTextContent('θ')
    expect(issues).toHaveTextContent('típico en hispanohablantes')
    expect(issues).toHaveTextContent('Pon la punta de la lengua entre los dientes')
  })

  it('un fallo del backend se le muestra al usuario', async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === 'start_listening') return estadoOk
      if (cmd === 'recorded_seconds') return 1.4
      if (cmd === 'transcribe_last') throw new Error('El modelo no está listo')
      return undefined
    })
    render(<PronunciationPractice />)
    await grabarToma()

    await userEvent.click(screen.getByTestId('pron-practice'))

    await waitFor(() =>
      expect(screen.getByTestId('pron-error')).toHaveTextContent('El modelo no está listo'),
    )
    expect(screen.getByRole('alert')).toBeInTheDocument()
  })
})