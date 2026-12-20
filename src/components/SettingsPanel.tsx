import { useEffect, useState } from 'react'
import { listTtsVoices } from '../lib/tauri'
import { DEFAULT_SETTINGS, RATE_MAX, RATE_MIN, loadSettings, saveSettings, type AppSettings } from '../lib/settings'

/**
 * Sección de configuración de la aplicación.
 *
 * Hoy agrupa lo que afecta cómo suena la práctica: la voz del audio de
 * referencia y su ritmo. Las preferencias se guardan al instante (localStorage)
 * y las consume PronunciationPractice al pedir la síntesis.
 */
export default function SettingsPanel() {
  const [settings, setSettings] = useState<AppSettings>(() => loadSettings())
  const [voices, setVoices] = useState<string[]>([])
  const [unavailable, setUnavailable] = useState<string | null>(null)

  useEffect(() => {
    listTtsVoices()
      .then(setVoices)
      .catch((e: unknown) => setUnavailable(e instanceof Error ? e.message : String(e)))
  }, [])

  function update(patch: Partial<AppSettings>) {
    setSettings((current) => {
      const next = { ...current, ...patch }
      saveSettings(next)
      return next
    })
  }

  return (
    <section className="settings" aria-labelledby="configuracion-titulo">
      <h2 id="configuracion-titulo">Configuración</h2>
      <p className="hint">
        Cómo suena el audio de referencia («Escuchar cómo se dice»). Se guarda solo en esta computadora.
      </p>

      {unavailable ? (
        <p className="hint" role="status" data-testid="settings-unavailable">
          El audio de referencia no está disponible por ahora: {unavailable}
        </p>
      ) : (
        <div className="settings-grid">
          <label className="settings-field">
            <span>Voz</span>
            <select
              value={settings.voice ?? ''}
              onChange={(event) => update({ voice: event.target.value || null })}
              data-testid="settings-voice"
            >
              <option value="">Automática (la mejor del sistema)</option>
              {voices.map((voice) => (
                <option key={voice} value={voice}>
                  {voice}
                </option>
              ))}
            </select>
          </label>

          <label className="settings-field">
            <span>
              Velocidad: <strong data-testid="settings-rate-value">{settings.rate} ppm</strong>
            </span>
            <input
              type="range"
              min={RATE_MIN}
              max={RATE_MAX}
              step={5}
              value={settings.rate}
              onChange={(event) => update({ rate: Number(event.target.value) })}
              data-testid="settings-rate"
            />
            <span className="hint">
              Más lento = más fácil separar los fonemas. Default: {DEFAULT_SETTINGS.rate} ppm.
            </span>
          </label>
        </div>
      )}
    </section>
  )
}