import { useEffect, useState } from 'react'
import {
  EVENTS,
  onEvent,
  startListening,
  stopListening,
  type AudioLevel,
  type RecordingState,
} from '../lib/tauri'

/**
 * Fase 0 del plan: prueba de micrófono.
 * Muestra el nivel de entrada en vivo; el audio no se graba ni se envía a ningún lado.
 */
export default function MicTest() {
  const [recording, setRecording] = useState(false)
  const [level, setLevel] = useState(0)
  const [info, setInfo] = useState<RecordingState | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)

  useEffect(() => {
    let active = true
    let cancel: (() => void) | undefined

    onEvent<AudioLevel>(EVENTS.audioLevel, (payload) => {
      if (active) setLevel(payload.level)
    }).then((unlisten) => {
      if (active) cancel = unlisten
      else unlisten()
    })

    return () => {
      active = false
      cancel?.()
    }
  }, [])

  async function toggle() {
    setError(null)
    setBusy(true)
    try {
      if (recording) {
        await stopListening()
        setRecording(false)
        setLevel(0)
      } else {
        setInfo(await startListening())
        setRecording(true)
      }
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e))
      setRecording(false)
    } finally {
      setBusy(false)
    }
  }

  const percent = Math.round(level * 100)

  return (
    <section className="mic-test" aria-labelledby="mic-titulo">
      <h2 id="mic-titulo">Prueba de micrófono</h2>
      <p className="hint">
        Fase 0: captura de audio. El sonido se queda en memoria mientras escuchas; no se graba ni se
        envía a ningún servicio.
      </p>

      <button type="button" onClick={toggle} disabled={busy} data-testid="mic-toggle">
        {recording ? 'Detener' : 'Empezar a escuchar'}
      </button>

      <div className="meter" aria-hidden="true">
        <div className="meter-fill" style={{ width: `${percent}%` }} data-testid="mic-level" />
      </div>

      <p data-testid="mic-level-text">Nivel: {percent}%</p>

      <p className="hint" data-testid="mic-info">
        {recording && info
          ? `${info.device ?? 'dispositivo'} · ${info.sample_rate ?? '?'} Hz · ${info.channels ?? '?'} canal(es)`
          : 'Detenido'}
      </p>

      {error && (
        <p role="alert" className="error" data-testid="mic-error">
          {error}
        </p>
      )}
    </section>
  )
}