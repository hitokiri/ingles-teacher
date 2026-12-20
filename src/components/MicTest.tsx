import { useEffect, useRef, useState } from 'react'
import { loadSettings } from '../lib/settings'
import {
  EVENTS,
  onEvent,
  recordedSeconds,
  startListening,
  stopListening,
  transcribeLast,
  type AudioLevel,
  type RecordingState,
  type Transcription,
  type TurnComplete,
} from '../lib/tauri'

/**
 * Fase 0/1 del plan: probar el micrófono y transcribir lo grabado.
 * El audio se queda en memoria; no se graba a disco ni se envía a ningún servicio.
 */
export default function MicTest() {
  const [recording, setRecording] = useState(false)
  const [level, setLevel] = useState(0)
  const [info, setInfo] = useState<RecordingState | null>(null)
  const [seconds, setSeconds] = useState(0)
  const [transcription, setTranscription] = useState<Transcription | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const [turnNote, setTurnNote] = useState<string | null>(null)
  // El callback del VAD no debe quedarse con un `recording` viejo
  const recordingRef = useRef(false)

  useEffect(() => {
    let active = true
    const cancels: Array<() => void> = []

    onEvent<AudioLevel>(EVENTS.audioLevel, (payload) => {
      if (active) setLevel(payload.level)
    }).then((unlisten) => {
      if (active) cancels.push(unlisten)
      else unlisten()
    })

    // Fin de turno detectado por el backend: parar la escucha y dejar listo el audio
    onEvent<TurnComplete>(EVENTS.turnComplete, async (turn) => {
      if (!active || !recordingRef.current) return
      recordingRef.current = false
      setRecording(false)
      setLevel(0)
      setTurnNote(
        turn.reason === 'max_duration'
          ? 'Se alcanzó la duración máxima.'
          : 'Hiciste una pausa: turno terminado.',
      )
      try {
        await stopListening()
        setSeconds(await recordedSeconds())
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

  async function toggle() {
    setError(null)
    setBusy(true)
    try {
      if (recording) {
        await stopListening()
        recordingRef.current = false
        setRecording(false)
        setLevel(0)
        setSeconds(await recordedSeconds())
      } else {
        setTranscription(null)
        setTurnNote(null)
        setInfo(await startListening(loadSettings().inputDevice))
        recordingRef.current = true
        setRecording(true)
      }
    } catch (e) {
      setError(text(e))
      recordingRef.current = false
      setRecording(false)
    } finally {
      setBusy(false)
    }
  }

  async function transcribe() {
    setError(null)
    setBusy(true)
    try {
      setTranscription(await transcribeLast())
    } catch (e) {
      setError(text(e))
    } finally {
      setBusy(false)
    }
  }

  const percent = Math.round(level * 100)

  return (
    <section className="mic-test" aria-labelledby="mic-titulo">
      <h2 id="mic-titulo">Prueba de micrófono</h2>
      <p className="hint">
        Grabas, paras y se transcribe con el modelo que elijas. El audio se queda en memoria.
      </p>

      <div className="mic-actions">
        <button type="button" onClick={toggle} disabled={busy} data-testid="mic-toggle">
          {recording ? 'Detener' : 'Empezar a escuchar'}
        </button>
        <button
          type="button"
          className="btn-secondary"
          onClick={transcribe}
          disabled={busy || recording}
          data-testid="mic-transcribe"
        >
          Transcribir
        </button>
      </div>

      <div className="meter" aria-hidden="true">
        <div className="meter-fill" style={{ width: `${percent}%` }} data-testid="mic-level" />
      </div>

      <p data-testid="mic-level-text">Nivel: {percent}%</p>

      <p className="hint" data-testid="mic-info">
        {recording && info
          ? `${info.device ?? 'dispositivo'} · ${info.sample_rate ?? '?'} Hz · ${info.channels ?? '?'} canal(es)`
          : seconds > 0
            ? `Grabado: ${seconds.toFixed(1)} s`
            : 'Detenido'}
      </p>

      {turnNote && (
        <p role="status" className="hint" data-testid="turn-note">
          {turnNote}
        </p>
      )}

      <p className="transcription" data-testid="transcription-text">
        {transcription?.text || 'Todavía no hay transcripción.'}
      </p>

      {error && (
        <p role="alert" className="error" data-testid="mic-error">
          {error}
        </p>
      )}
    </section>
  )
}

function text(error: unknown): string {
  return error instanceof Error ? error.message : String(error)
}