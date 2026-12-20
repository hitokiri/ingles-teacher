import { useEffect, useRef, useState } from 'react'
import {
  EVENTS,
  onEvent,
  recordedSeconds,
  scorePronunciation,
  startListening,
  stopListening,
  transcribeLast,
  type AudioLevel,
  type IssueKind,
  type PronunciationScore,
  type TurnComplete,
  type Verdict,
} from '../lib/tauri'

/** Textos por veredicto (umbrales y acciones de PLAN §5.4). */
const VERDICT_UI: Record<Verdict, { label: string; action: string }> = {
  correct: { label: '¡Correcta!', action: 'Sigue con la siguiente palabra.' },
  close: { label: 'Casi…', action: '¿Probamos otra vez?' },
  review: { label: 'Repásala', action: 'Repite con el consejo fonético de abajo.' },
  wrong: { label: 'No es', action: 'Vamos a descomponerla sonido a sonido.' },
}

const ISSUE_LABEL: Record<IssueKind, string> = {
  substituted: 'Se esperaba',
  missing: 'Falta el sonido',
  extra: 'Sobra el sonido',
  not_recognized: 'No reconocí',
}

/**
 * Fase 1 del plan: practicar la pronunciación de una palabra.
 * Se graba, se transcribe con whisper (local) y se compara fonema a fonema
 * contra el diccionario CMU. El audio se queda en memoria; sin internet.
 */
export default function PronunciationPractice() {
  const [target, setTarget] = useState('')
  const [recording, setRecording] = useState(false)
  const [level, setLevel] = useState(0)
  const [seconds, setSeconds] = useState(0)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [result, setResult] = useState<PronunciationScore | null>(null)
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
        setResult(null)
        setTurnNote(null)
        await startListening()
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

  async function practice() {
    setError(null)
    setBusy(true)
    try {
      const transcription = await transcribeLast()
      setResult(await scorePronunciation(target, transcription.text))
    } catch (e) {
      setError(text(e))
    } finally {
      setBusy(false)
    }
  }

  const percent = Math.round(level * 100)
  const canPractice = !busy && !recording && target.trim().length > 0 && seconds > 0

  return (
    <section className="pronunciation" aria-labelledby="pron-titulo">
      <h2 id="pron-titulo">Practicar pronunciación</h2>
      <p className="hint">
        Escribe una palabra, grábala y te digo qué tan cerca estuviste. Comparación fonema a
        fonema con el diccionario CMU, todo local.
      </p>

      <div className="mic-actions pron-controls">
        <label htmlFor="pron-target">Palabra objetivo</label>
        <input
          id="pron-target"
          data-testid="pron-target"
          value={target}
          onChange={(e) => setTarget(e.target.value)}
          placeholder="think"
          disabled={busy}
          autoComplete="off"
          spellCheck={false}
        />
        <button type="button" onClick={toggle} disabled={busy} data-testid="pron-record">
          {recording ? 'Detener' : 'Grabar'}
        </button>
        <button
          type="button"
          className="btn-secondary"
          onClick={practice}
          disabled={!canPractice}
          data-testid="pron-practice"
        >
          Transcribir y puntuar
        </button>
      </div>

      <div className="meter" aria-hidden="true">
        <div className="meter-fill" style={{ width: `${percent}%` }} data-testid="pron-level" />
      </div>

      {turnNote && (
        <p role="status" className="hint" data-testid="turn-note">
          {turnNote}
        </p>
      )}

      {error && (
        <p role="alert" className="error" data-testid="pron-error">
          {error}
        </p>
      )}

      {result && <PronunciationResult result={result} />}
    </section>
  )
}

/** Desglose del resultado: score grande, veredicto, IPA y consejos. */
function PronunciationResult({ result }: { result: PronunciationScore }) {
  const verdict = VERDICT_UI[result.verdict]
  return (
    <div data-testid="pron-result">
      <p className="pron-score" data-testid="pron-score" data-verdict={result.verdict}>
        {result.score}
        <span className="pron-score-max">/100</span>
      </p>
      <p className="pron-verdict" data-verdict={result.verdict} data-testid="pron-verdict">
        <strong>{verdict.label}</strong> {verdict.action}
      </p>
      <p className="hint" data-testid="pron-heard">
        Oí: «{result.heard}»
      </p>

      {result.words.length > 1 && (
        <ul className="pron-words">
          {result.words.map((word, i) => (
            <li key={i}>
              {word.expected || '(sobró)'} → {word.heard || '(faltó)'} · {word.score}/100
              {word.expected_ipa && ` · ${word.expected_ipa}`}
              {word.heard_ipa && ` vs ${word.heard_ipa}`}
            </li>
          ))}
        </ul>
      )}

      {result.issues.length > 0 && (
        <ul className="pron-issues" data-testid="pron-issues">
          {result.issues.map((issue, i) => (
            <li key={i}>
              <strong>{ISSUE_LABEL[issue.kind]}</strong>{' '}
              {issue.kind === 'not_recognized' ? (
                <span>«{issue.heard}»</span>
              ) : issue.kind === 'extra' ? (
                <span className="ipa">{issue.heard_display}</span>
              ) : (
                <>
                  {issue.expected_display && <span className="ipa">{issue.expected_display}</span>}
                  {issue.heard_display && <span className="ipa"> → {issue.heard_display}</span>}
                </>
              )}
              {issue.typical && <span className="chip pron-typical">típico en hispanohablantes</span>}
              {issue.tip && <em className="hint pron-tip"> {issue.tip}</em>}
            </li>
          ))}
        </ul>
      )}
    </div>
  )
}

function text(error: unknown): string {
  return error instanceof Error ? error.message : String(error)
}