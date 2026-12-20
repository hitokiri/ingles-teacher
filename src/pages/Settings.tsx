import LlmModelPicker from '../components/LlmModelPicker'
import MicSelect from '../components/MicSelect'
import MicTest from '../components/MicTest'
import ModelPicker from '../components/ModelPicker'
import SettingsPanel from '../components/SettingsPanel'

/**
 * Panel de configuración (patrón del proyecto hermano matematicas-teacher):
 * una vista aparte —no tarjetas sueltas en la página principal— con todo lo
 * que se configura: micrófono, voz de referencia, modelos de reconocimiento
 * y el modelo de conversación (el compañero).
 */
export default function Settings({ onBack }: { onBack: () => void }) {
  return (
    <div className="settings-page" data-testid="settings-page">
      <div className="settings-page-header">
        <h2 id="configuracion-titulo">Configuración</h2>
        <button type="button" className="btn-secondary" onClick={onBack} data-testid="settings-back">
          ← Volver
        </button>
      </div>

      <section className="settings" aria-labelledby="audio-titulo">
        <h3 id="audio-titulo">Audio</h3>
        <p className="hint">Con qué micrófono practicar. El audio sigue siendo solo de esta computadora.</p>
        <MicSelect />
        {/* La prueba vive junto al selector: elegir y comprobar en el mismo lugar */}
        <MicTest />
      </section>

      <SettingsPanel />

      <ModelPicker />

      <LlmModelPicker />
    </div>
  )
}