import { useState } from 'react'
import BackendStatus from './components/BackendStatus'
import MicTest from './components/MicTest'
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
          <button
            type="button"
            className="btn-secondary"
            onClick={() => setShowSettings(true)}
            data-testid="open-settings"
          >
            ⚙️ Configuración
          </button>
        </div>
        <BackendStatus />
      </header>
      <main>
        {showSettings ? (
          <Settings onBack={() => setShowSettings(false)} />
        ) : (
          <>
            <MicTest />
            <PronunciationPractice />
            <Home />
          </>
        )}
      </main>
    </div>
  )
}

export default App