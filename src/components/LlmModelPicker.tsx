import { useCallback, useEffect, useState } from 'react'
import {
  EVENTS,
  cancelLlmDownload,
  deleteLlmModel,
  downloadLlmModel,
  listLlmModels,
  onEvent,
  selectLlmModel,
  type LlmModelInfo,
  type ModelDownloadResult,
  type ModelProgress,
} from '../lib/tauri'

/**
 * Catalogo de modelos de conversación (el compañero LLM).
 *
 * Pesan entre ~0.9 y ~2.6 GB, así que cada tarjeta muestra sus bondades y
 * debilidades: el usuario elige según su máquina antes de descargar. La
 * descarga se verifica con SHA-256, igual que los modelos de voz.
 */
export default function LlmModelPicker() {
  const [models, setModels] = useState<LlmModelInfo[]>([])
  const [error, setError] = useState<string | null>(null)
  const [note, setNote] = useState<string | null>(null)

  const refresh = useCallback(() => {
    listLlmModels()
      .then(setModels)
      .catch((e: unknown) => setError(message(e)))
  }, [])

  useEffect(() => {
    refresh()

    let active = true
    const cancels: Array<() => void> = []

    onEvent(EVENTS.llmModelsUpdated, () => {
      if (active) refresh()
    }).then((cancel) => (active ? cancels.push(cancel) : cancel()))

    onEvent<ModelProgress>(EVENTS.llmDownloadProgress, (progress) => {
      if (!active) return
      setModels((current) =>
        current.map((model) =>
          model.id === progress.id ? { ...model, download_progress: progress.percentage } : model,
        ),
      )
    }).then((cancel) => (active ? cancels.push(cancel) : cancel()))

    // Resultado final de la descarga: sin esto, un fallo de red o de SHA
    // nunca se le mostraría al usuario
    onEvent<ModelDownloadResult>(EVENTS.llmDownloadComplete, (result) => {
      if (!active) return
      if (result.ok) {
        setNote(`Modelo ${result.id} descargado y verificado.`)
        setError(null)
      } else {
        setNote(null)
        setError(`No se pudo descargar el modelo ${result.id}: ${result.error ?? 'error desconocido'}`)
      }
      refresh()
    }).then((cancel) => (active ? cancels.push(cancel) : cancel()))

    return () => {
      active = false
      cancels.forEach((cancel) => cancel())
    }
  }, [refresh])

  async function run(action: () => Promise<void>) {
    setError(null)
    try {
      await action()
      refresh()
    } catch (e) {
      setError(message(e))
    }
  }

  return (
    <section className="models" aria-labelledby="modelo-compañero-titulo">
      <h2 id="modelo-compañero-titulo">Modelo de conversación (el compañero)</h2>
      <p className="hint">
        Con este modelo el compañero conversa sin internet. Se descarga una vez y se queda en tu
        computadora: más grande = conversa mejor, pero ocupa más memoria y responde más lento.
      </p>

      <ul>
        {models.map((model) => (
          <li key={model.id} data-testid={`llm-model-${model.id}`}>
            <div className="model-head">
              <strong>{model.name}</strong>
              <span className="hint">{model.size_mb.toFixed(0)} MB</span>
              {model.is_recommended && <span className="chip" data-state="listo">Recomendado</span>}
              {model.is_active && <span className="chip" data-state="listo">En uso</span>}
            </div>
            <p className="hint">{model.description}</p>

            {/* Bondades y debilidades: la decisión de descarga es informada */}
            <div className="tradeoffs">
              {model.pros.map((pro) => (
                <p key={pro} className="tradeoff" data-kind="pro">
                  <span className="sr-only">Bondade: </span>
                  <span className="tradeoff-mark" aria-hidden="true">+</span>
                  <span>{pro}</span>
                </p>
              ))}
              {model.cons.map((con) => (
                <p key={con} className="tradeoff" data-kind="con">
                  <span className="sr-only">Debilidad: </span>
                  <span className="tradeoff-mark" aria-hidden="true">−</span>
                  <span>{con}</span>
                </p>
              ))}
            </div>

            {model.is_downloading && (
              <div className="progress" aria-hidden="true" data-testid={`llm-download-progress-${model.id}`}>
                <div className="progress-fill" style={{ width: `${model.download_progress}%` }} />
              </div>
            )}

            <div className="model-actions">
              {model.is_downloaded ? (
                <>
                  {!model.is_active && (
                    <button type="button" onClick={() => run(() => selectLlmModel(model.id))}>
                      Usar
                    </button>
                  )}
                  <button type="button" className="btn-secondary" onClick={() => run(() => deleteLlmModel(model.id))}>
                    Borrar
                  </button>
                </>
              ) : model.is_downloading ? (
                <button type="button" className="btn-secondary" onClick={() => run(() => cancelLlmDownload(model.id))}>
                  Cancelar ({model.download_progress.toFixed(0)}%)
                </button>
              ) : (
                <button type="button" onClick={() => run(() => downloadLlmModel(model.id))}>
                  Descargar
                </button>
              )}
            </div>
          </li>
        ))}
      </ul>

      {note && (
        <p role="status" className="hint" data-testid="llm-models-note">
          {note}
        </p>
      )}

      {error && (
        <p role="alert" className="error" data-testid="llm-models-error">
          {error}
        </p>
      )}
    </section>
  )
}

function message(error: unknown): string {
  return error instanceof Error ? error.message : String(error)
}