import { useEffect, useRef, useState } from 'react'
import {
  EVENTS,
  alignPronunciation,
  analyzeProsody,
  getAlignmentStatus,
  getLastRecordingWav,
  onEvent,
  recordedSeconds,
  scorePronunciation,
  speakReference,
  startListening,
  stopListening,
  transcribeLast,
  type Alignment,
  type AlignmentStatus,
  type AudioLevel,
  type Contour,
  type PhonemeIssue,
  type ProsodyReport,
  type PronunciationScore,
  type TurnComplete,
  type Verdict,
} from '../lib/tauri'
import { loadSettings } from '../lib/settings'
import { LEVELS, pool, randomWord, type LevelFilter } from '../lib/wordbank'

/** Textos por veredicto (umbrales y acciones de PLAN §5.4). */
const VERDICT_UI: Record<Verdict, { label: string; action: string }> = {
  correct: { label: '¡Correcta!', action: 'Sigue con la siguiente palabra.' },
  close: { label: 'Casi…', action: '¿Probamos otra vez?' },
  review: { label: 'Repásala', action: 'Mira abajo qué sonó distinto y cómo arreglarlo.' },
  wrong: { label: 'Aún no', action: 'Te explico sonido por sonido qué cambió y cómo arreglarlo.' },
}

/**
 * Fase 1 del plan: practicar la pronunciación de una palabra.
 * Se graba, se transcribe con whisper (local) y se compara fonema a fonema
 * contra el diccionario CMU. El audio se queda en memoria; sin internet.
 */
export default function PronunciationPractice() {
  const [target, setTarget] = useState('')
  // Ojo: `level` sin más ya es el nivel de audio del medidor; el del banco es wordLevel
  const [wordLevel, setWordLevel] = useState<LevelFilter>('facil')
  const [recording, setRecording] = useState(false)
  const [level, setLevel] = useState(0)
  const [seconds, setSeconds] = useState(0)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [result, setResult] = useState<PronunciationScore | null>(null)
  const [prosody, setProsody] = useState<ProsodyReport | null>(null)
  const [alignment, setAlignment] = useState<Alignment | null>(null)
  // null mientras se consulta: sin respuesta no se supone nada malo
  const [alignStatus, setAlignStatus] = useState<AlignmentStatus | null>(null)
  const [turnNote, setTurnNote] = useState<string | null>(null)
  // El callback del VAD no debe quedarse con un `recording` viejo
  const recordingRef = useRef(false)
  // Ni con la palabra escrita: el cierre automático de toma la lee de aquí
  const targetRef = useRef('')
  useEffect(() => {
    targetRef.current = target
  }, [target])

  // El modelo de alineación es opcional (pesos CC-BY-NC, instalación manual):
  // se pregunta al abrir para avisar a tiempo y no fallar con un error raro
  useEffect(() => {
    let active = true
    getAlignmentStatus()
      .then((status) => {
        // Un backend que no responde (pruebas, caídas) no es "modelo
        // faltante": solo se registra una respuesta real
        if (active && status) setAlignStatus(status)
      })
      .catch(() => {
        /* sin estado: el botón queda habilitado y el backend responde */
      })
    return () => {
      active = false
    }
  }, [])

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
      setTurnNote(
        turn.reason === 'max_duration'
          ? 'Se alcanzó la duración máxima.'
          : 'Hiciste una pausa: turno terminado.',
      )
      try {
        await finishTake()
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

  /** Cierra la toma (manual o por fin de turno) y la puntúa sola. */
  async function finishTake() {
    await stopListening()
    recordingRef.current = false
    setRecording(false)
    setLevel(0)
    setSeconds(await recordedSeconds())
    // Con palabra escrita, transcribir y puntuar ocurren sin esperar clic
    if (targetRef.current.trim().length > 0) {
      await practice()
    }
  }

  async function toggle() {
    setError(null)
    setBusy(true)
    try {
      if (recording) {
        await finishTake()
      } else {
        setResult(null)
        setProsody(null)
        setAlignment(null)
        setTurnNote(null)
        await startListening(loadSettings().inputDevice)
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
      setResult(await scorePronunciation(targetRef.current, transcription.text))
    } catch (e) {
      setError(text(e))
    } finally {
      setBusy(false)
    }
  }

  /** Prosodia de la toma: entonación y ritmo sobre el PCM en memoria. */
  async function analyze() {
    setError(null)
    setBusy(true)
    try {
      const words = result ? result.heard.split(/\s+/).filter(Boolean).length : undefined
      setProsody(await analyzeProsody(words))
    } catch (e) {
      setError(text(e))
    } finally {
      setBusy(false)
    }
  }

  /** Alineación forzada (MMS-FA, local): tiempos y calidad por letra. */
  async function align() {
    setError(null)
    setBusy(true)
    try {
      setAlignment(await alignPronunciation(target.trim()))
    } catch (e) {
      setError(text(e))
    } finally {
      setBusy(false)
    }
  }

  const percent = Math.round(level * 100)
  const canPractice = !busy && !recording && target.trim().length > 0 && seconds > 0
  const canAnalyze = !busy && !recording && seconds > 0
  const modelMissing = alignStatus !== null && !alignStatus.available
  const canAlign = canPractice && !modelMissing
  // El botón deshabilitado explica por qué (nunca un candado mudo)
  const practiceTitle =
    target.trim().length === 0
      ? 'Escribe una palabra objetivo para poder puntuar'
      : seconds === 0
        ? 'Graba algo primero'
        : undefined
  const prosodyTitle = seconds === 0 ? 'Graba algo primero' : undefined
  const alignTitle = modelMissing
    ? 'Falta el modelo de alineación (ver el aviso debajo)'
    : target.trim().length === 0
      ? 'Escribe una palabra objetivo para alinear'
      : seconds === 0
        ? 'Graba algo primero'
        : undefined

  return (
    <section className="pronunciation" aria-labelledby="pron-titulo">
      <h2 id="pron-titulo">Practicar pronunciación</h2>
      <p className="hint">
        Escribe una palabra (o pulsa 🎲 para una al azar), grábala y al detener la tomo y la
        puntuación sale sola. Comparación fonema a fonema con el diccionario CMU, todo local.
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
          // Autocompletado con el banco local: ayuda si no se recuerda la ortografía
          list="palabras-banco"
        />
        <datalist id="palabras-banco">
          {pool('todas').map((word) => (
            <option key={word} value={word} />
          ))}
        </datalist>
        {/* El generador evita las palabras que ya se saben: banco local con niveles */}
        <label htmlFor="word-level">Nivel</label>
        <select
          id="word-level"
          data-testid="word-level"
          value={wordLevel}
          onChange={(e) => setWordLevel(e.target.value as LevelFilter)}
          disabled={busy}
        >
          {LEVELS.map((item) => (
            <option key={item.id} value={item.id}>
              {item.label}
            </option>
          ))}
        </select>
        <button
          type="button"
          className="btn-secondary"
          onClick={() => setTarget(randomWord(wordLevel, target))}
          disabled={busy}
          title="Una palabra al azar del nivel elegido"
          data-testid="word-random"
        >
          🎲 Palabra al azar
        </button>
        <button type="button" onClick={toggle} disabled={busy} data-testid="pron-record">
          {recording ? 'Detener' : 'Grabar'}
        </button>
        <button
          type="button"
          className="btn-secondary"
          onClick={practice}
          disabled={!canPractice}
          title={practiceTitle}
          data-testid="pron-practice"
        >
          Transcribir y puntuar
        </button>
        <button
          type="button"
          className="btn-secondary"
          onClick={analyze}
          disabled={!canAnalyze}
          title={prosodyTitle}
          data-testid="prosody-run"
        >
          Analizar prosodia
        </button>
        <button
          type="button"
          className="btn-secondary"
          onClick={align}
          disabled={!canAlign}
          title={alignTitle}
          data-testid="align-run"
        >
          Alinear sonido
        </button>
      </div>

      {modelMissing && (
        <p className="hint" data-testid="align-model-missing">
          Falta el modelo de alineación forzada: copia <code>mms-fa.onnx</code> y{' '}
          <code>mms-fa-labels.json</code> en {alignStatus?.dir} (pesos CC-BY-NC de Meta; ver
          docs/FASE2.md para exportarlo).
        </p>
      )}

      <p className="hint" data-testid="pron-recording-state">
        {recording ? 'Grabando…' : seconds > 0 ? `Grabado: ${seconds.toFixed(1)} s` : 'Sin grabación todavía'}
      </p>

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

      {result && <PronunciationResult result={result} onError={setError} />}
      {prosody && <ProsodyPanel report={prosody} />}
      {alignment && <AlignmentPanel alignment={alignment} />}
    </section>
  )
}

/**
 * Las escuchas comparativas se ofrecen siempre que no esté Correcto:
 * "Casi…" también cuenta como no dicho bien, y comparar ahí es cuando más
 * ayuda (la diferencia suele estar en un fonema, no en toda la palabra).
 */
const HIDE_LISTEN_FOR: Verdict[] = ['correct']

/**
 * Desglose del resultado: score grande, veredicto, IPA y consejos.
 * Cuando no se dijo bien añade las dos escuchas: cómo se dice y cómo lo dijiste.
 */
function PronunciationResult({
  result,
  onError,
}: {
  result: PronunciationScore
  onError: (message: string) => void
}) {
  const verdict = VERDICT_UI[result.verdict]
  const [speaking, setSpeaking] = useState(false)
  const [ownPlaying, setOwnPlaying] = useState(false)
  const audioRef = useRef<HTMLAudioElement | null>(null)
  const urlRef = useRef<string | null>(null)

  // Al desmontar, nada de audio queda sonando ni URLs de Blob vivas
  useEffect(
    () => () => {
      audioRef.current?.pause()
      if (urlRef.current) URL.revokeObjectURL(urlRef.current)
    },
    [],
  )

  async function speakModel() {
    setSpeaking(true)
    try {
      // La configuración de voz/ritmo se lee al pulsar: si se cambió en
      // otra pestaña de la app, se respeta sin recargar nada
      const { voice, rate } = loadSettings()
      await speakReference(result.target, voice, rate)
    } catch (e) {
      onError(e instanceof Error ? e.message : String(e))
    } finally {
      setSpeaking(false)
    }
  }

  /** Reproduce (o detiene) la propia toma; la primera vez pide el WAV al backend. */
  async function toggleOwn() {
    try {
      if (ownPlaying) {
        audioRef.current?.pause()
        setOwnPlaying(false)
        return
      }
      if (audioRef.current) {
        audioRef.current.currentTime = 0
        await audioRef.current.play()
        setOwnPlaying(true)
        return
      }
      const base64 = await getLastRecordingWav()
      const bytes = Uint8Array.from(atob(base64), (char) => char.charCodeAt(0))
      const url = URL.createObjectURL(new Blob([bytes], { type: 'audio/wav' }))
      urlRef.current = url
      const audio = new Audio(url)
      audio.onended = () => setOwnPlaying(false)
      audioRef.current = audio
      await audio.play()
      setOwnPlaying(true)
    } catch (e) {
      setOwnPlaying(false)
      onError(e instanceof Error ? e.message : String(e))
    }
  }

  return (
    <div data-testid="pron-result">
      <p className="pron-score" data-testid="pron-score" data-verdict={result.verdict}>
        {result.score}
        <span className="pron-score-max">/100</span>
      </p>
      <p className="pron-verdict" data-verdict={result.verdict} data-testid="pron-verdict">
        <strong>{verdict.label}</strong> {verdict.action}
      </p>

      {!HIDE_LISTEN_FOR.includes(result.verdict) && (
        <div className="pron-listen" data-testid="pron-listen">
          <button
            type="button"
            className="btn-secondary"
            onClick={speakModel}
            disabled={speaking}
            data-testid="pron-speak-model"
          >
            {speaking ? 'Sonando…' : 'Escuchar cómo se dice'}
          </button>
          <button
            type="button"
            className="btn-secondary"
            onClick={toggleOwn}
            data-testid="pron-speak-own"
          >
            {ownPlaying ? 'Detener la tuya' : 'Escuchar cómo lo dijiste'}
          </button>
        </div>
      )}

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
        <div data-testid="pron-issues-wrap">
          <h3>Qué sonó distinto y cómo arreglarlo</h3>
          <ul className="pron-issues" data-testid="pron-issues">
            {result.issues.map((issue, i) => (
              <li key={i}>
                <p className="pron-issue-main">
                  <IssueSentence issue={issue} />
                  {issue.typical && (
                    <span className="chip pron-typical">típico en hispanohablantes</span>
                  )}
                </p>
                {/* El IPA queda como referencia secundaria: quien no lo
                    lee entiende igual la frase de arriba */}
                {(issue.expected_display || issue.heard_display) && (
                  <p className="hint pron-issue-ipa">
                    {issue.expected_display && <span className="ipa">{issue.expected_display}</span>}
                    {issue.expected_display && issue.heard_display && ' → '}
                    {issue.heard_display && <span className="ipa">{issue.heard_display}</span>}
                  </p>
                )}
                {issue.tip && (
                  <p className="pron-issue-tip">
                    <strong>Cómo arreglarlo:</strong> {issue.tip}
                  </p>
                )}
              </li>
            ))}
          </ul>
        </div>
      )}
    </div>
  )
}

function text(error: unknown): string {
  return error instanceof Error ? error.message : String(error)
}

/**
 * Frase explícita del problema en palabras claras: con nombres amigables
 * y palabras de ejemplo, para quien no lee IPA. Los problemas a nivel de
 * palabra (sin sonido) caen en la rama de la palabra entera.
 */
function IssueSentence({ issue }: { issue: PhonemeIssue }) {
  switch (issue.kind) {
    case 'substituted':
      return (
        <>
          Dijiste <strong>{issue.heard_sound}</strong> en vez de{' '}
          <strong>{issue.expected_sound}</strong>.
        </>
      )
    case 'missing':
      return issue.expected_sound ? (
        <>
          Faltó el sonido <strong>{issue.expected_sound}</strong>.
        </>
      ) : (
        <>No se escuchó la palabra «{issue.expected}».</>
      )
    case 'extra':
      return issue.heard_sound ? (
        <>
          Sobró el sonido <strong>{issue.heard_sound}</strong>.
        </>
      ) : (
        <>Sobró la palabra «{issue.heard}».</>
      )
    case 'not_recognized':
      return <>No reconocí «{issue.heard}»: sonó a otra palabra.</>
  }
}

/** Etiquetas en claro de la forma del contorno. */
const SHAPE_LABEL: Record<Contour, string> = {
  falling: 'bajando',
  rising: 'subiendo',
  flat: 'plano',
  'no-voice': 'sin voz',
}

/**
 * Prosodia de la última toma (Fase 2): contorno de entonación en una
 * sparkline SVG, métricas en claro y notas de la propia grabación.
 */
function ProsodyPanel({ report }: { report: ProsodyReport }) {
  return (
    <div className="prosody" data-testid="prosody-panel">
      <h3>Prosodia de tu grabación</h3>

      {report.contour.length > 1 && (
        <svg
          className="prosody-chart"
          data-testid="prosody-sparkline"
          viewBox="0 0 300 64"
          role="img"
          aria-label={`Contorno de entonación: ${SHAPE_LABEL[report.contour_shape]}`}
        >
          <polyline points={chartPoints(report.contour)} fill="none" stroke="currentColor" strokeWidth="2" strokeLinejoin="round" />
        </svg>
      )}

      <ul className="prosody-metrics" data-testid="prosody-metrics">
        {report.mean_f0 !== null && (
          <li>
            Tono medio: <strong>{Math.round(report.mean_f0)} Hz</strong>
          </li>
        )}
        <li>
          Forma: <strong>{SHAPE_LABEL[report.contour_shape]}</strong>
        </li>
        <li>
          Voz: <strong>{Math.round(report.voiced_fraction * 100)}%</strong>
        </li>
        {report.words_per_minute !== null && (
          <li>
            Ritmo: <strong>{Math.round(report.words_per_minute)} ppm</strong>
          </li>
        )}
      </ul>

      {report.notes.length > 0 && (
        <ul className="prosody-notes" data-testid="prosody-notes">
          {report.notes.map((note, i) => (
            <li key={i}>{note}</li>
          ))}
        </ul>
      )}
    </div>
  )
}

/** Convierte el contorno [tiempo, F0] en puntos del viewBox 300x64. */
function chartPoints(contour: [number, number][]): string {
  const ts = contour.map((p) => p[0])
  const fs = contour.map((p) => p[1])
  const tMin = Math.min(...ts)
  const tSpan = Math.max(Math.max(...ts) - tMin, 1e-6)
  const fMin = Math.min(...fs)
  const fSpan = Math.max(Math.max(...fs) - fMin, 1)
  return contour
    .map(([t, f]) => `${(((t - tMin) / tSpan) * 292 + 4).toFixed(1)},${(60 - ((f - fMin) / fSpan) * 52).toFixed(1)}`)
    .join(' ')
}

/**
 * GOP por debajo de esto: la letra quedó lejos de lo que el modelo
 * espera oírla (escala log: 0 = idéntica, muy negativo = no se le parece).
 */
const WEAK_GOP = -4

/**
 * Alineación forzada carácter a carácter (Fase 2, MMS-FA local): cada
 * letra con su intervalo y una marca cuando el modelo apenas la sostiene.
 * Sirve para ver DÓNDE dentro de la palabra sonó flojo (los problemas de
 * arriba dicen QUÉ sonido cambió; esto dice en qué letra ocurrió).
 * La alineación cubre todo el texto; el aviso de cola que falta es red de
 * seguridad por si el backend cambiara de contrato.
 */
function AlignmentPanel({ alignment }: { alignment: Alignment }) {
  const missing = alignment.chars.slice(alignment.spans.length)
  const weak = alignment.spans.filter((span) => span.gop < WEAK_GOP).length

  return (
    <div className="alignment" data-testid="alignment-panel">
      <h3>Tu palabra, letra por letra</h3>
      <p className="hint alignment-legend" data-testid="alignment-legend">
        Cada letra muestra qué tan clara sonó: <strong>normal = clara</strong>,{' '}
        <span className="weak-sample">ámbar = floja</span>. Las flojas son las que
        conviene repetir despacio, escuchando primero el modelo.
      </p>
      <ul className="alignment-chars" data-testid="alignment-chars">
        {alignment.spans.map((span, i) => (
          <li
            key={i}
            className={span.gop < WEAK_GOP ? 'weak' : undefined}
            data-testid={`align-char-${i}`}
            title={`${span.start_ms}–${span.end_ms} ms`}
          >
            {alignment.chars[i]}
          </li>
        ))}
      </ul>
      {weak > 0 && (
        <p className="hint" data-testid="alignment-weak">
          {weak === 1 ? 'Una letra sonó lejos' : `${weak} letras sonaron lejos`} de lo esperado
          (marcadas). Repítelas con más aire y claridad.
        </p>
      )}
      {missing.length > 0 && (
        <p className="hint" data-testid="alignment-missing">
          El modelo no sostuvo «{missing.join('')}»: di la palabra más larga o deja un poquito
          más de voz al final.
        </p>
      )}
    </div>
  )
}