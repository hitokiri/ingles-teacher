import { describe, expect, it, vi, beforeEach } from 'vitest'
import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { invoke } from '@tauri-apps/api/core'
import Conversation from './Conversation'
import { TOPICS_BUILT_IN } from '../lib/topics'
import { mockInvoke, mockListen } from '../test-setup'

const statusCon = { available: true, path: '/m/Qwen3.5-2B-Q4_K_M.gguf', dir: '/m' }
const statusSin = { available: false, path: null, dir: '/m' }
const reply = { text: "Hi! I'm great. How about you?", device: 'GPU (Metal)', tokens_per_second: 46.3 }

/** Dispara un evento como si lo emitiera el backend (toma la última suscripción). */
function emitEvent(event: string, payload: unknown) {
  const calls = mockListen.mock.calls as unknown as Array<[string, (e: { payload: unknown }) => void]>
  const handler = [...calls].reverse().find(([name]) => name === event)?.[1]
  handler?.({ payload })
}

describe('Conversation', () => {
  beforeEach(() => {
    localStorage.clear()
    vi.mocked(invoke).mockReset()
    mockListen.mockImplementation(() => Promise.resolve(vi.fn()))
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === 'llm_status') return statusCon
      if (cmd === 'llm_chat') return reply
      if (cmd === 'start_listening') {
        return { recording: true, device: 'Mic', sample_rate: 48000, channels: 1 }
      }
      if (cmd === 'stop_listening') return undefined
      if (cmd === 'transcribe_last') return { text: 'I like coffee', segments: [] }
      if (cmd === 'speak') return undefined
      return undefined
    })
  })

  it('sin modelo guía a descargarlo en configuración', async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) =>
      cmd === 'llm_status' ? statusSin : undefined,
    )
    const onOpenSettings = vi.fn()
    render(<Conversation onBack={() => {}} onOpenSettings={onOpenSettings} />)

    await waitFor(() => expect(screen.getByTestId('conversation-no-model')).toBeInTheDocument())
    // Sin modelo no hay chat: el compañero no puede responder
    expect(screen.queryByTestId('chat-input')).not.toBeInTheDocument()

    await userEvent.click(screen.getByTestId('conversation-open-settings'))
    expect(onOpenSettings).toHaveBeenCalledOnce()
  })

  it('escribir y enviar manda el turno y muestra la respuesta', async () => {
    render(<Conversation onBack={() => {}} onOpenSettings={() => {}} />)
    await waitFor(() => expect(screen.getByTestId('chat-input')).toBeEnabled())

    await userEvent.type(screen.getByTestId('chat-input'), 'Hello!')
    await userEvent.click(screen.getByTestId('chat-send'))

    // El historial va completo al worker (la charla es el contexto) y con el
    // tema elegido (null = charla libre)
    await waitFor(() =>
      expect(mockInvoke).toHaveBeenCalledWith('llm_chat', {
        turns: [{ role: 'user', text: 'Hello!' }],
        topic: null,
      }),
    )
    expect(screen.getByTestId('chat-msg-0')).toHaveTextContent('Hello!')
    expect(screen.getByTestId('chat-msg-1')).toHaveTextContent("Hi! I'm great. How about you?")
    // Con el hardware y la velocidad con que respondió (verificar antes de decir)
    expect(screen.getByTestId('chat-msg-1')).toHaveTextContent('GPU (Metal)')
    expect(screen.getByTestId('chat-msg-1')).toHaveTextContent('46.3 t/s')
  })

  it('el fin de turno (VAD) transcribe y responde sin pulsar nada', async () => {
    render(<Conversation onBack={() => {}} onOpenSettings={() => {}} />)
    await waitFor(() => expect(screen.getByTestId('chat-mic')).toBeEnabled())

    await userEvent.click(screen.getByTestId('chat-mic'))
    await waitFor(() => expect(screen.getByTestId('chat-mic')).toHaveTextContent('Detener'))
    expect(screen.getByTestId('chat-listening')).toBeInTheDocument()

    emitEvent('turn-complete', { reason: 'silence', speech_ms: 1200, total_ms: 3000 })

    await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith('transcribe_last', { language: null }))
    await waitFor(() => expect(screen.getByTestId('chat-msg-0')).toHaveTextContent('I like coffee'))
    await waitFor(() => expect(screen.getByTestId('chat-msg-1')).toHaveTextContent('How about you?'))
  })

  it('un turno sin voz (Whisper devuelve vacío) no llega ni al chat ni al compañero', async () => {
    // El backend ya quita las etiquetas de no-voz ([BLANK_AUDIO]); lo que llega
    // vacío no es un turno y no debe mandarse al compañero
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === 'llm_status') return statusCon
      if (cmd === 'start_listening') {
        return { recording: true, device: 'Mic', sample_rate: 48000, channels: 1 }
      }
      if (cmd === 'stop_listening') return undefined
      if (cmd === 'transcribe_last') return { text: '', segments: [] }
      return undefined
    })
    render(<Conversation onBack={() => {}} onOpenSettings={() => {}} />)
    await waitFor(() => expect(screen.getByTestId('chat-input')).toBeEnabled())

    await userEvent.click(screen.getByTestId('chat-mic'))
    emitEvent('turn-complete', { reason: 'silence', speech_ms: 1200, total_ms: 3000 })

    await waitFor(() => expect(screen.getByTestId('chat-error')).toHaveTextContent('No te entendí'))
    // Ningún mensaje en el chat y ninguna llamada al compañero
    expect(screen.queryByTestId('chat-msg-0')).not.toBeInTheDocument()
    const chats = (mockInvoke.mock.calls as unknown as Array<[string]>).filter(([c]) => c === 'llm_chat')
    expect(chats).toHaveLength(0)
  })

  it('un error del compañero se muestra y el turno queda', async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === 'llm_status') return statusCon
      if (cmd === 'llm_chat') throw new Error('El compañero se cayó a mitad')
      return undefined
    })
    render(<Conversation onBack={() => {}} onOpenSettings={() => {}} />)
    await waitFor(() => expect(screen.getByTestId('chat-input')).toBeEnabled())

    await userEvent.type(screen.getByTestId('chat-input'), 'Hi')
    await userEvent.click(screen.getByTestId('chat-send'))

    await waitFor(() => expect(screen.getByTestId('chat-error')).toHaveTextContent('se cayó'))
    // Lo que se dijo no se pierde: se puede reintentar
    expect(screen.getByTestId('chat-msg-0')).toHaveTextContent('Hi')
  })

  it('«Escuchar» lee la respuesta con la voz y el ritmo elegidos', async () => {
    localStorage.setItem(
      'ingles-teacher.settings',
      JSON.stringify({ voice: 'Alex', rate: 155, inputDevice: null }),
    )
    render(<Conversation onBack={() => {}} onOpenSettings={() => {}} />)
    await waitFor(() => expect(screen.getByTestId('chat-input')).toBeEnabled())

    await userEvent.type(screen.getByTestId('chat-input'), 'Hi')
    await userEvent.click(screen.getByTestId('chat-send'))
    // La primera respuesta es el mensaje 1 (el 0 fue el turno del usuario)
    await waitFor(() => expect(screen.getByTestId('chat-speak-1')).toBeEnabled())

    await userEvent.click(screen.getByTestId('chat-speak-1'))

    await waitFor(() =>
      expect(mockInvoke).toHaveBeenCalledWith('speak', {
        text: "Hi! I'm great. How about you?",
        voice: 'Alex',
        rate: 155,
      }),
    )
  })

  it('el tema elegido viaja con cada turno', async () => {
    render(<Conversation onBack={() => {}} onOpenSettings={() => {}} />)
    await waitFor(() => expect(screen.getByTestId('chat-input')).toBeEnabled())

    await userEvent.selectOptions(screen.getByTestId('chat-topic-select'), 'Viajes y vacaciones')
    await userEvent.type(screen.getByTestId('chat-input'), 'I love traveling!')
    await userEvent.click(screen.getByTestId('chat-send'))

    await waitFor(() =>
      expect(mockInvoke).toHaveBeenCalledWith('llm_chat', {
        turns: [{ role: 'user', text: 'I love traveling!' }],
        topic: 'Viajes y vacaciones',
      }),
    )
  })

  it('«Al azar» elige un tema sugerido', async () => {
    render(<Conversation onBack={() => {}} onOpenSettings={() => {}} />)
    await waitFor(() => expect(screen.getByTestId('chat-input')).toBeEnabled())

    await userEvent.click(screen.getByTestId('chat-topic-random'))

    const select = screen.getByTestId('chat-topic-select') as HTMLSelectElement
    // Ya no es charla libre y el tema es uno de la lista sugerida
    expect(select.value).not.toBe('')
    expect(TOPICS_BUILT_IN).toContain(select.value)
  })

  it('un tema propio se guarda, se elige y se puede quitar', async () => {
    render(<Conversation onBack={() => {}} onOpenSettings={() => {}} />)
    await waitFor(() => expect(screen.getByTestId('chat-input')).toBeEnabled())

    await userEvent.type(screen.getByTestId('chat-topic-new'), 'Mi equipo de fútbol')
    await userEvent.click(screen.getByTestId('chat-topic-add'))

    // Queda elegido y persiste en el navegador (sobrevive a cerrar la app)
    expect(screen.getByTestId('chat-topic-select')).toHaveValue('Mi equipo de fútbol')
    expect(JSON.parse(localStorage.getItem('ingles-teacher.topics') ?? '[]')).toEqual([
      'Mi equipo de fútbol',
    ])

    // Se puede quitar: vuelve a charla libre y el guardado se limpia
    await userEvent.click(screen.getByTestId('chat-topic-remove'))
    expect(screen.getByTestId('chat-topic-select')).toHaveValue('')
    expect(localStorage.getItem('ingles-teacher.topics')).toBe('[]')
  })
})