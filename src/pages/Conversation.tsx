import { useEffect, useRef, useState, type FormEvent } from 'react'
import { loadSettings } from '../lib/settings'
import { TOPICS_BUILT_IN, canonicalTopic, loadCustomTopics, saveCustomTopics } from '../lib/topics'
import {
  EVENTS,
  llmChat,
  llmStatus,
  onEvent,
  speak,
  startListening,
  stopListening,
  transcribeLast,
  type AudioLevel,
  type LlmTurn,
  type TurnComplete,
} from '../lib/tauri'

/** Un mensaje del chat: quien practica («user») o el compañero («assistant»). */
interface Message {
  role: 'user' | 'assistant'
  text: string
  /** Solo del compañero: hardware y velocidad con que respondió */
  device?: string
  tokensPerSecond?: number
}

/**
 * Conversación con el compañero (M4 del plan, §7): hablar (micrófono + fin
 * de turno por VAD) o escribir, y recibir respuesta del modelo local. La
 * corrección viaja dentro de la propia respuesta («By the way, ...»), como
 * pide el prompt del compañero: primero responde al contenido, luego arregla.
 *
 * El historial vive aquí y App oculta (no desmonta) esta vista: la charla
 * sobrevive a volver y entrar, igual que la toma de la práctica de
 * pronunciación.
 */
export default function Conversation({
  onBack,
  onOpenSettings,
}: {
  onBack: () => void
  onOpenSettings: () => void
}) {
  const [messages, setMessages] = useState<Message[]>([])
  const [input, setInput] = useState('')
  /** null = todavía se consulta al backend; false = falta el modelo */
  const [modelReady, setModelReady] = useState<boolean | null>(null)
  const [recording, setRecording] = useState(false)
  const [level, setLevel] = useState(0)
  /** El compañero está pensando (o transcribiendo lo último grabado) */
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  /** Tema elegido para la charla; null = libre */
  const [topic, setTopic] = useState<string | null>(null)
  /** Temas propios que ya agregó quien practica */
  const [customTopics, setCustomTopics] = useState<string[]>(loadCustomTopics)
  /** Lo que se escribe en el campo «agregar tema propio» */
  const [newTopic, setNewTopic] = useState('')
  // El callback del VAD no debe quedarse con valores viejos: vive en refs
  // (mismo truco que MicTest y PronunciationPractice)
  const recordingRef = useRef(false)
  const messagesRef = useRef<Message[]>([])
  const topicRef = useRef<string | null>(null)
  const chatRef = useRef<HTMLDivElement | null>(null)

  /** Cambia el tema de la charla (estado y ref, para el callback del VAD). */
  function chooseTopic(next: string | null) {
    topicRef.current = next
    setTopic(next)
  }

  function append(message: Message) {
    messagesRef.current = [...messagesRef.current, message]
    setMessages(messagesRef.current)
  }

  // ¿Hay modelo de conversación? Barato: solo mira el disco
  useEffect(() => {
    let active = true
    llmStatus()
      .then((status) => {
        if (active) setModelReady(status.available)
      })
      .catch(() => {
        if (active) setModelReady(false)
      })
    return () => {
      active = false
    }
  }, [])

  // Nivel de audio y fin de turno: cuando el VAD detecta una pausa se
  // transcribe lo grabado y se manda al compañero sin que nadie pulse nada
  useEffect(() => {
    let active = true
    const cancels: Array<() => void> = []

    onEvent<AudioLevel>(EVENTS.audioLevel, (payload) => {
      if (active) setLevel(payload.level)
    }).then((unlisten) => {
      if (active) cancels.push(unlisten)
      else unlisten()
    })

    onEvent<TurnComplete>(EVENTS.turnComplete, async (turn) => {
      if (!active || !recordingRef.current) return
      recordingRef.current = false
      setRecording(false)
      setLevel(0)
      try {
        await stopListening()
        await transcribeAndSend(turn.reason === 'max_duration')
      } catch (e) {
        setError(text(e))
      }
    }).then((unlisten) => {
      if (active) cancels.push(unlisten)
      else unlisten()
    })

    return () => {
      active = false
      cancels.forEach((cancel) => cancel())
    }
  }, [])

  // El chat se mantiene abajo: lo nuevo siempre se ve
  useEffect(() => {
    const chat = chatRef.current
    if (chat) chat.scrollTop = chat.scrollHeight
  }, [messages, busy])

  /** Transcribe lo último grabado y lo manda al compañero como turno del usuario. */
  async function transcribeAndSend(maxedOut: boolean) {
    setBusy(true)
    try {
      const transcription = await transcribeLast()
      const said = transcription.text.trim()
      if (said) {
        await sendUser(said)
      } else {
        setError(
          maxedOut
            ? 'Se alcanzó la duración máxima y no se entendió nada; inténtalo de nuevo.'
            : 'No te entendí nada; inténtalo de nuevo.',
        )
      }
    } catch (e) {
      setError(text(e))
    } finally {
      setBusy(false)
    }
  }

  /** Manda un turno del usuario (escrito o transcripto) y espera la respuesta. */
  async function sendUser(said: string) {
    setError(null)
    append({ role: 'user', text: said })
    const history: LlmTurn[] = messagesRef.current.map(({ role, text }) => ({ role, text }))
    setBusy(true)
    try {
      // El tema se lee de la ref: el fin de turno (VAD) puede llegar desde un
      // callback creado en el primer render, y el estado de ahí estaría viejo
      const reply = await llmChat(history, topicRef.current)
      append({
        role: 'assistant',
        text: reply.text,
        device: reply.device,
        tokensPerSecond: reply.tokens_per_second,
      })
    } catch (e) {
      setError(text(e))
    } finally {
      setBusy(false)
    }
  }

  async function submitTyped(event: FormEvent) {
    event.preventDefault()
    const said = input.trim()
    if (!said || busy || modelReady !== true) return
    setInput('')
    await sendUser(said)
  }

  async function toggleMic() {
    setError(null)
    try {
      if (recording) {
        recordingRef.current = false
        setRecording(false)
        setLevel(0)
        await stopListening()
        await transcribeAndSend(false)
      } else {
        await startListening(loadSettings().inputDevice)
        recordingRef.current = true
        setRecording(true)
      }
    } catch (e) {
      setError(text(e))
      recordingRef.current = false
      setRecording(false)
      setLevel(0)
    }
  }

  /** Lee una respuesta del compañero en voz alta (voz y ritmo de Configuración). */
  async function hear(toHear: string) {
    setError(null)
    try {
      const { voice, rate } = loadSettings()
      await speak(toHear, voice, rate)
    } catch (e) {
      setError(text(e))
    }
  }

  /** Un tema sugerido al azar (distinto del actual si se puede). */
  function randomTopic() {
    const pool = TOPICS_BUILT_IN.filter((t) => t !== topicRef.current)
    const next = pool[Math.floor(Math.random() * pool.length)]
    if (next) chooseTopic(next)
  }

  /** Agrega un tema propio (si no existe ya) y lo deja elegido. */
  function addTopic(event: FormEvent) {
    event.preventDefault()
    const name = newTopic.trim()
    if (!name) return
    // Si ya existe (sugerido o propio), se elige el canónico en vez de duplicar
    const canonical = canonicalTopic(name)
    if (!canonical) {
      const next = [...customTopics, name]
      setCustomTopics(next)
      saveCustomTopics(next)
      chooseTopic(name)
    } else {
      chooseTopic(canonical)
    }
    setNewTopic('')
  }

  /** Quita el tema propio que está elegido y vuelve a charla libre. */
  function removeTopic() {
    const current = topicRef.current
    if (!current) return
    const next = customTopics.filter((t) => t !== current)
    setCustomTopics(next)
    saveCustomTopics(next)
    chooseTopic(null)
  }

  return (
    <div className="conversation-page" data-testid="conversation-page">
      <div className="conversation-page-header">
        <h2 id="conversacion-titulo">Conversación</h2>
        <button type="button" className="btn-secondary" onClick={onBack} data-testid="conversation-back">
          ← Volver
        </button>
      </div>

      <section className="conversation" aria-labelledby="conversacion-titulo">
        <p className="hint">
          Habla o escribe en inglés y el compañero te contesta — también en inglés, con una
          corrección cariñosa cuando toca. Todo ocurre en tu computadora, sin internet.
        </p>

        {modelReady === false ? (
          <div className="conversation-notice" data-testid="conversation-no-model">
            <p>
              Falta el modelo de conversación: sin él el compañero no puede responder. Descárgalo
              en Configuración — sección «Modelo de conversación» (elige según tu máquina; cada
              uno pesa entre 0.9 y 2.6 GB).
            </p>
            <button type="button" onClick={onOpenSettings} data-testid="conversation-open-settings">
              Abrir Configuración
            </button>
          </div>
        ) : (
          <>
            {/* Tema de la charla: sugeridos, al azar o propios. Se aplica a
                partir del siguiente turno (la charla seguida no se corta) */}
            <div className="chat-topics" data-testid="chat-topics">
              <label className="chat-topics-label" htmlFor="chat-topic">
                Tema de la charla
              </label>
              <select
                id="chat-topic"
                data-testid="chat-topic-select"
                value={topic ?? ''}
                onChange={(event) => chooseTopic(event.target.value || null)}
              >
                <option value="">Libre (lo que se ofrezca)</option>
                <optgroup label="Temas sugeridos">
                  {TOPICS_BUILT_IN.map((name) => (
                    <option key={name} value={name}>
                      {name}
                    </option>
                  ))}
                </optgroup>
                {customTopics.length > 0 && (
                  <optgroup label="Tus temas">
                    {customTopics.map((name) => (
                      <option key={name} value={name}>
                        {name}
                      </option>
                    ))}
                  </optgroup>
                )}
              </select>
              <button
                type="button"
                className="btn-secondary"
                onClick={randomTopic}
                data-testid="chat-topic-random"
              >
                🎲 Al azar
              </button>
              {topic !== null && customTopics.includes(topic) && (
                <button
                  type="button"
                  className="btn-secondary"
                  onClick={removeTopic}
                  data-testid="chat-topic-remove"
                >
                  ✕ Quitar
                </button>
              )}
            </div>

            <form className="chat-topics-add" onSubmit={addTopic} data-testid="chat-topics-add">
              <label className="sr-only" htmlFor="chat-topic-new">
                Tema propio para practicar
              </label>
              <input
                id="chat-topic-new"
                data-testid="chat-topic-new"
                value={newTopic}
                onChange={(event) => setNewTopic(event.target.value)}
                placeholder="¿Un tema tuyo? Ej.: «Mi equipo de fútbol»"
                autoComplete="off"
              />
              <button
                type="submit"
                className="btn-secondary"
                disabled={!newTopic.trim()}
                data-testid="chat-topic-add"
              >
                Agregar
              </button>
            </form>

            {/* aria-live: lo que responde el compañero se anuncia solo */}
            <div className="chat" ref={chatRef} data-testid="chat-messages" aria-live="polite">
              {messages.length === 0 && (
                <p className="hint" data-testid="chat-empty">
                  El compañero te espera: elige un tema (o uno al azar 🎲) y saluda, o presiona
                  «🎙️ Hablar» y dile hola.
                </p>
              )}
              {messages.map((message, index) => (
                <div
                  key={index}
                  className={`chat-msg chat-msg-${message.role}`}
                  data-testid={`chat-msg-${index}`}
                  data-role={message.role}
                >
                  <div className="chat-bubble">
                    <p>{message.text}</p>
                    {message.role === 'assistant' && (
                      <div className="chat-msg-foot">
                        <button
                          type="button"
                          className="btn-secondary chat-speak"
                          onClick={() => hear(message.text)}
                          data-testid={`chat-speak-${index}`}
                        >
                          🔊 Escuchar
                        </button>
                        {message.device && (
                          <span className="hint chat-meta">
                            {message.device} · {message.tokensPerSecond?.toFixed(1)} t/s
                          </span>
                        )}
                      </div>
                    )}
                  </div>
                </div>
              ))}
              {busy && (
                <p className="hint" data-testid="chat-thinking">
                  El compañero está pensando…
                </p>
              )}
            </div>

            {recording && (
              <>
                <div className="meter" aria-hidden="true">
                  <div
                    className="meter-fill"
                    style={{ width: `${Math.round(level * 100)}%` }}
                    data-testid="chat-level"
                  />
                </div>
                <p className="hint" data-testid="chat-listening">
                  Escuchando… paro solo cuando hagas una pausa.
                </p>
              </>
            )}

            <form className="chat-form" onSubmit={submitTyped} data-testid="chat-form">
              <label className="sr-only" htmlFor="chat-input">
                Tu mensaje en inglés
              </label>
              <input
                id="chat-input"
                data-testid="chat-input"
                value={input}
                onChange={(event) => setInput(event.target.value)}
                placeholder="Escribe en inglés… o usa el micrófono"
                disabled={busy || modelReady !== true}
                autoComplete="off"
              />
              <button type="submit" disabled={busy || modelReady !== true || !input.trim()} data-testid="chat-send">
                Enviar
              </button>
              <button
                type="button"
                className="btn-secondary"
                onClick={toggleMic}
                disabled={busy || modelReady !== true}
                data-testid="chat-mic"
              >
                {recording ? 'Detener' : '🎙️ Hablar'}
              </button>
            </form>
          </>
        )}

        {error && (
          <p role="alert" className="error" data-testid="chat-error">
            {error}
          </p>
        )}
      </section>
    </div>
  )
}

function text(error: unknown): string {
  return error instanceof Error ? error.message : String(error)
}