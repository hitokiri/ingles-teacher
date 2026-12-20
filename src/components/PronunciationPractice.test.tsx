import { describe, expect, it, vi, beforeEach } from 'vitest'
import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { invoke } from '@tauri-apps/api/core'
import PronunciationPractice from './PronunciationPractice'
import { mockInvoke, mockListen } from '../test-setup'
import type { Alignment, ProsodyReport, PronunciationScore } from '../lib/tauri'
import { WORD_BANK } from '../lib/wordbank'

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
      expected_sound: 'la «th» sorda de «think» (lengua entre los dientes)',
      heard: 'S',
      heard_display: 's',
      heard_sound: 'la «s» de «sun»',
      kind: 'substituted',
      tip: 'Pon la punta de la lengua entre los dientes',
      typical: true,
    },
  ],
}

/** Informe de prosodia simulado: contorno bajante (afirmación). */
const prosody: ProsodyReport = {
  voiced_fraction: 0.92,
  mean_f0: 181,
  f0_std: 23.5,
  f0_range: [142, 218],
  contour: Array.from({ length: 24 }, (_, i) => [(i / 23) * 1.4, 220 - (i / 23) * 80] as [number, number]),
  contour_shape: 'falling',
  words_per_minute: 128,
  notes: ['La voz baja al final: asi se dicen las afirmaciones en ingles.'],
}

/** WAV en base64 de 0.1 s de silencio (el mismo que entrega el mock e2e). */
function tinyWav(): string {
  const rate = 16_000
  const n = rate / 10
  const bytes = new Uint8Array(44 + n * 2)
  const dv = new DataView(bytes.buffer)
  const ascii = (offset: number, text: string) => {
    for (let i = 0; i < text.length; i += 1) dv.setUint8(offset + i, text.charCodeAt(i))
  }
  ascii(0, 'RIFF')
  dv.setUint32(4, 36 + n * 2, true)
  ascii(8, 'WAVE')
  ascii(12, 'fmt ')
  dv.setUint32(16, 16, true)
  dv.setUint16(20, 1, true)
  dv.setUint16(22, 1, true)
  dv.setUint32(24, rate, true)
  dv.setUint32(28, rate * 2, true)
  dv.setUint16(32, 2, true)
  dv.setUint16(34, 16, true)
  ascii(36, 'data')
  dv.setUint32(40, n * 2, true)
  let binary = ''
  for (let i = 0; i < bytes.length; i += 1) binary += String.fromCharCode(bytes[i])
  return btoa(binary)
}

/** Dispara un evento como si lo emitiera el backend (toma la última suscripción). */
function emitEvent(event: string, payload: unknown) {
  const calls = mockListen.mock.calls as unknown as Array<[string, (e: { payload: unknown }) => void]>
  const handler = [...calls].reverse().find(([name]) => name === event)?.[1]
  handler?.({ payload })
}

/** Alineación simulada: la «i» suena lejos y falta la «k». */
const alignment: Alignment = {
  chars: ['t', 'h', 'i', 'n', 'k'],
  spans: [
    { label: 20, start_ms: 40, end_ms: 90, gop: -0.5 },
    { label: 8, start_ms: 90, end_ms: 180, gop: -0.8 },
    { label: 9, start_ms: 180, end_ms: 260, gop: -5.2 },
    { label: 14, start_ms: 260, end_ms: 340, gop: -0.4 },
  ],
}

/** Backend simulado: graba 1.4 s y "escucha" sink. */
function backendOk() {
  vi.mocked(invoke).mockImplementation(async (cmd: string) => {
    if (cmd === 'start_listening') return estadoOk
    if (cmd === 'recorded_seconds') return 1.4
    if (cmd === 'transcribe_last') return { text: 'sink', segments: [] }
    if (cmd === 'score_pronunciation') return resultado
    if (cmd === 'analyze_prosody') return prosody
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

  it('el generador rellena el objetivo con una palabra del nivel elegido', async () => {
    render(<PronunciationPractice />)

    await userEvent.click(screen.getByTestId('word-random'))
    const facil = (screen.getByTestId('pron-target') as HTMLInputElement).value
    expect(WORD_BANK.facil).toContain(facil)

    // Al cambiar de nivel, la siguiente sale del otro banco
    await userEvent.selectOptions(screen.getByTestId('word-level'), 'dificil')
    await userEvent.click(screen.getByTestId('word-random'))
    const dificil = (screen.getByTestId('pron-target') as HTMLInputElement).value
    expect(WORD_BANK.dificil).toContain(dificil)
    expect(dificil).not.toBe(facil)
  })

  it('el campo de palabra ofrece autocompletado con el banco', () => {
    render(<PronunciationPractice />)
    const input = screen.getByTestId('pron-target')
    expect(input.getAttribute('list')).toBe('palabras-banco')
    const list = document.getElementById('palabras-banco')
    expect(list).not.toBeNull()
    // Todas las palabras del banco están disponibles para autocompletar
    expect(list?.querySelectorAll('option').length).toBe(
      WORD_BANK.facil.length + WORD_BANK.media.length + WORD_BANK.dificil.length,
    )
  })

  it('sin palabra ni audio no se puede puntuar', () => {
    render(<PronunciationPractice />)
    expect(screen.getByTestId('pron-practice')).toBeDisabled()
    // Sin toma grabada tampoco hay prosodia que analizar
    expect(screen.getByTestId('prosody-run')).toBeDisabled()
    expect(screen.getByTestId('align-run')).toBeDisabled()
  })

  it('si falta el modelo de alineación lo explica y no ofrece alinear', async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === 'alignment_status') return { available: false, dir: '/Modelos' }
      return undefined
    })
    render(<PronunciationPractice />)

    await waitFor(() => expect(screen.getByTestId('align-model-missing')).toBeInTheDocument())
    expect(screen.getByTestId('align-model-missing')).toHaveTextContent('/Modelos')
    expect(screen.getByTestId('align-model-missing')).toHaveTextContent('mms-fa.onnx')
    expect(screen.getByTestId('align-run')).toBeDisabled()
  })

  it('aline la toma letra a letra y marca las letras flojas y las que faltan', async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === 'start_listening') return estadoOk
      if (cmd === 'recorded_seconds') return 1.4
      if (cmd === 'alignment_status') return { available: true, dir: '/Modelos' }
      if (cmd === 'align_pronunciation') return alignment
      return undefined
    })

    render(<PronunciationPractice />)
    await grabarToma()

    await userEvent.click(screen.getByTestId('align-run'))

    await waitFor(() =>
      expect(mockInvoke).toHaveBeenCalledWith('align_pronunciation', { target: 'think' }),
    )
    expect(screen.getByTestId('alignment-panel')).toBeInTheDocument()
    // La leyenda explica para qué sirve el panel (quien no sabe qué es GOP
    // debe entender qué significan las letras de colores)
    expect(screen.getByTestId('alignment-legend')).toHaveTextContent('normal = clara')
    expect(screen.getByTestId('alignment-legend')).toHaveTextContent('ámbar = floja')
    // Las cuatro letras alineadas, en orden
    const chars = screen.getAllByTestId(/^align-char-/)
    expect(chars.map((node) => node.textContent)).toEqual(['t', 'h', 'i', 'n'])
    // La «i» (gop -5.2) queda marcada como floja
    expect(chars[2]).toHaveClass('weak')
    expect(screen.getByTestId('alignment-weak')).toHaveTextContent('Una letra sonó lejos')
    // La cola que el modelo no sostuvo se explica
    expect(screen.getByTestId('alignment-missing')).toHaveTextContent('k')
  })

  it('grabar empieza la escucha y detener la deja lista', async () => {
    backendOk()
    render(<PronunciationPractice />)

    await userEvent.click(screen.getByTestId('pron-record'))
    await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('start_listening', { device: null }))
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
    // Y la frase explícita para quien no lee IPA: qué dijo y qué se esperaba
    expect(issues).toHaveTextContent('Dijiste la «s» de «sun» en vez de la «th» sorda de «think»')
    expect(issues).toHaveTextContent('Cómo arreglarlo:')
  })

  it('analiza la prosodia de la toma y muestra contorno, métricas y notas', async () => {
    backendOk()
    render(<PronunciationPractice />)
    await grabarToma()

    // Puntuar primero: el conteo de palabras del resultado alimenta el ritmo
    await userEvent.click(screen.getByTestId('pron-practice'))
    await waitFor(() => expect(screen.getByTestId('pron-score')).toBeInTheDocument())

    await userEvent.click(screen.getByTestId('prosody-run'))

    await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('analyze_prosody', { words: 1 }))
    expect(screen.getByTestId('prosody-panel')).toBeInTheDocument()
    expect(screen.getByTestId('prosody-sparkline')).toBeInTheDocument()
    const metrics = screen.getByTestId('prosody-metrics')
    expect(metrics).toHaveTextContent('bajando')
    expect(metrics).toHaveTextContent('181 Hz')
    expect(metrics).toHaveTextContent('92%')
    expect(metrics).toHaveTextContent('128 ppm')
    expect(screen.getByTestId('prosody-notes')).toHaveTextContent('La voz baja al final')
  })

  it('en veredicto de fallo ofrece escuchar el modelo y la propia toma', async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === 'start_listening') return estadoOk
      if (cmd === 'recorded_seconds') return 1.4
      if (cmd === 'transcribe_last') return { text: 'sink', segments: [] }
      if (cmd === 'score_pronunciation') return { ...resultado, verdict: 'review' as const }
      if (cmd === 'speak_reference') return undefined
      if (cmd === 'get_last_recording') return tinyWav()
      return undefined
    })
    // jsdom no implementa URLs de Blob: se simulan
    const create = vi.fn(() => 'blob:toma')
    window.URL.createObjectURL = create

    render(<PronunciationPractice />)
    await grabarToma()
    await userEvent.click(screen.getByTestId('pron-practice'))
    await waitFor(() => expect(screen.getByTestId('pron-score')).toBeInTheDocument())

    await userEvent.click(screen.getByTestId('pron-speak-model'))
    await waitFor(() =>
      expect(mockInvoke).toHaveBeenCalledWith('speak_reference', { text: 'think', voice: null, rate: 150 }),
    )

    await userEvent.click(screen.getByTestId('pron-speak-own'))
    await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('get_last_recording'))
    expect(create).toHaveBeenCalled()
    expect(screen.getByTestId('pron-speak-own')).toHaveTextContent('Detener la tuya')
  })

  it('la configuración de voz y ritmo viaja con la petición de habla', async () => {
    localStorage.setItem('ingles-teacher.settings', JSON.stringify({ voice: 'Alex', rate: 170 }))
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === 'start_listening') return estadoOk
      if (cmd === 'recorded_seconds') return 1.4
      if (cmd === 'transcribe_last') return { text: 'sink', segments: [] }
      if (cmd === 'score_pronunciation') return { ...resultado, verdict: 'review' as const }
      if (cmd === 'speak_reference') return undefined
      return undefined
    })
    window.URL.createObjectURL = vi.fn(() => 'blob:toma')

    render(<PronunciationPractice />)
    await grabarToma()
    await userEvent.click(screen.getByTestId('pron-practice'))
    await waitFor(() => expect(screen.getByTestId('pron-score')).toBeInTheDocument())

    await userEvent.click(screen.getByTestId('pron-speak-model'))
    await waitFor(() =>
      expect(mockInvoke).toHaveBeenCalledWith('speak_reference', { text: 'think', voice: 'Alex', rate: 170 }),
    )
  })

  it('también con «Casi…» se ofrecen las escuchas: no está bien dicho todavía', async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === 'start_listening') return estadoOk
      if (cmd === 'recorded_seconds') return 1.4
      if (cmd === 'transcribe_last') return { text: 'sink', segments: [] }
      if (cmd === 'score_pronunciation') return { ...resultado, verdict: 'close' as const }
      return undefined
    })

    render(<PronunciationPractice />)
    await grabarToma()
    await userEvent.click(screen.getByTestId('pron-practice'))
    await waitFor(() => expect(screen.getByTestId('pron-score')).toBeInTheDocument())

    expect(screen.getByTestId('pron-listen')).toBeInTheDocument()
  })

  it('solo con «Correcto» desaparecen las escuchas', async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === 'start_listening') return estadoOk
      if (cmd === 'recorded_seconds') return 1.4
      if (cmd === 'transcribe_last') return { text: 'sink', segments: [] }
      if (cmd === 'score_pronunciation') return { ...resultado, verdict: 'correct' as const }
      return undefined
    })

    render(<PronunciationPractice />)
    await grabarToma()
    await userEvent.click(screen.getByTestId('pron-practice'))
    await waitFor(() => expect(screen.getByTestId('pron-score')).toBeInTheDocument())

    expect(screen.queryByTestId('pron-listen')).not.toBeInTheDocument()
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