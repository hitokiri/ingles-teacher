import { useState } from 'react'
import BackendStatus from './components/BackendStatus'
import PronunciationPractice from './components/PronunciationPractice'
import Settings from './pages/Settings'
import Home from './pages/Home'

function App() {
  const [showSettings, setShowSettings] = useState(false)

  return (
    <div className="app">
      <header className="app-header">
        <div className="app-header-row">
          <div>
            <h1>
              Inglés Teacher<span aria-hidden="true" className="wordmark-dot">.</span>
            </h1>
            <p className="tagline">Tu companero para practicar ingles</p>
          </div>
          {/* Estando dentro de configuración el botón sobra: esa vista
              tiene su propio botón de volver */}
          {!showSettings && (
            <button
              type="button"
              className="btn-secondary"
              onClick={() => setShowSettings(true)}
              data-testid="open-settings"
            >
              ⚙️ Configuración
            </button>
          )}
        </div>
        <BackendStatus />
      </header>
      <main>
        {/* La práctica se OCULTA, no se desmonta: abrir Configuración no
            debe borrar la palabra escrita, la toma grabada ni los resultados */}
        <div hidden={showSettings}>
          <PronunciationPractice />
          <Home />
        </div>
        {showSettings && <Settings onBack={() => setShowSettings(false)} />}
      </main>
    </div>
  )
}

export default App