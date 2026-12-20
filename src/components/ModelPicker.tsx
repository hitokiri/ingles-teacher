import { useCallback, useEffect, useState } from 'react'
import {
  EVENTS,
  cancelDownload,
  deleteModel,
  downloadModel,
  listModels,
  onEvent,
  selectModel,
  type ModelDownloadResult,
  type ModelInfo,
  type ModelProgress,
} from '../lib/tauri'

/**
 * Catalogo de modelos de reconocimiento de voz.
 * El usuario decide cual descargar: se le muestra el tamaño y para que sirve cada uno.
 */
export default function ModelPicker() {
  const [models, setModels] = useState<ModelInfo[]>([])
  const [error, setError] = useState<string | null>(null)
  const [note, setNote] = useState<string | null>(null)

  const refresh = useCallback(() => {
    listModels()
      .then(setModels)
      .catch((e: unknown) => setError(message(e)))
  }, [])

  useEffect(() => {
    refresh()

    let active = true
    const cancels: Array<() => void> = []

    onEvent(EVENTS.modelsUpdated, () => {
      if (active) refresh()
    }).then((cancel) => (active ? cancels.push(cancel) : cancel()))

    onEvent<ModelProgress>(EVENTS.modelDownloadProgress, (progress) => {
      if (!active) return
      setModels((current) =>
        current.map((model) =>
          model.id === progress.id ? { ...model, download_progress: progress.percentage } : model,
        ),
      )
    }).then((cancel) => (active ? cancels.push(cancel) : cancel()))

    // Resultado final de la descarga: sin esto, un fallo de red o de SHA
    // nunca se le mostraría al usuario
    onEvent<ModelDownloadResult>(EVENTS.modelDownloadComplete, (result) => {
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
    <section className="models" aria-labelledby="modelos-titulo">
      <h2 id="modelos-titulo">Modelo de reconocimiento de voz</h2>
      <p className="hint">
        Se descarga una vez y se queda en tu computadora. Cuanto más grande, más preciso y más lento.
      </p>

      <ul>
        {models.map((model) => (
          <li key={model.id} data-testid={`model-${model.id}`}>
            <div className="model-head">
              <strong>{model.name}</strong>
              <span className="hint">{model.size_mb.toFixed(0)} MB</span>
              {model.is_recommended && <span className="chip" data-state="listo">Recomendado</span>}
              {model.is_active && <span className="chip" data-state="listo">En uso</span>}
            </div>
            <p className="hint">{model.description}</p>

            {model.is_downloading && (
              <div className="progress" aria-hidden="true" data-testid={`download-progress-${model.id}`}>
                <div className="progress-fill" style={{ width: `${model.download_progress}%` }} />
              </div>
            )}

            <div className="model-actions">
              {model.is_downloaded ? (
                <>
                  {!model.is_active && (
                    <button type="button" onClick={() => run(() => selectModel(model.id))}>
                      Usar
                    </button>
                  )}
                  <button type="button" className="btn-secondary" onClick={() => run(() => deleteModel(model.id))}>
                    Borrar
                  </button>
                </>
              ) : model.is_downloading ? (
                <button type="button" className="btn-secondary" onClick={() => run(() => cancelDownload(model.id))}>
                  Cancelar ({model.download_progress.toFixed(0)}%)
                </button>
              ) : (
                <button type="button" onClick={() => run(() => downloadModel(model.id))}>
                  Descargar
                </button>
              )}
            </div>
          </li>
        ))}
      </ul>

      {note && (
        <p role="status" className="hint" data-testid="models-note">
          {note}
        </p>
      )}

      {error && (
        <p role="alert" className="error" data-testid="models-error">
          {error}
        </p>
      )}
    </section>
  )
}

function message(error: unknown): string {
  return error instanceof Error ? error.message : String(error)
}