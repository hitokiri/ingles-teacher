import { useEffect, useState } from 'react'
import { listInputDevices } from '../lib/tauri'
import { loadSettings, saveSettings } from '../lib/settings'

/**
 * Selección de micrófono para la Configuración.
 *
 * Lista los dispositivos de entrada del sistema (comando `list_input_devices`)
 * y guarda el elegido; la grabación lo usa en la próxima toma. Sin elección,
 * se usa el default del sistema.
 */
export default function MicSelect() {
  const [devices, setDevices] = useState<string[]>([])
  const [selected, setSelected] = useState<string>(() => loadSettings().inputDevice ?? '')
  const [error, setError] = useState<string | null>(null)

  useEffect(() => {
    listInputDevices()
      .then((list) => setDevices(list.map((device) => device.name)))
      .catch((e: unknown) => setError(e instanceof Error ? e.message : String(e)))
  }, [])

  function change(value: string) {
    setSelected(value)
    const current = loadSettings()
    saveSettings({ ...current, inputDevice: value || null })
  }

  return (
    <div className="settings-grid">
      <label className="settings-field">
        <span>Micrófono</span>
        <select
          value={selected}
          onChange={(event) => change(event.target.value)}
          disabled={error !== null || devices.length === 0}
          data-testid="settings-mic"
        >
          <option value="">Predeterminado del sistema</option>
          {devices.map((name) => (
            <option key={name} value={name}>
              {name}
            </option>
          ))}
        </select>
        <span className="hint">Se aplica a la próxima grabación.</span>
      </label>

      {error && (
        <p className="error" role="alert" data-testid="settings-mic-error">
          {error}
        </p>
      )}
    </div>
  )
}