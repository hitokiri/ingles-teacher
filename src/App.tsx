import { useState } from 'react'
import BackendStatus from './components/BackendStatus'
import Conversation from './pages/Conversation'
import PronunciationPractice from './components/PronunciationPractice'
import Settings from './pages/Settings'
import Home from './pages/Home'

function App() {
  const [showSettings, setShowSettings] = useState(false)
  const [showConversation, setShowConversation] = useState(false)
  const inAnotherView = showSettings || showConversation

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
          {/* Estando dentro de una vista aparte los botones del encabezado
              sobran: cada una tiene su propio botón de volver */}
          {!inAnotherView && (
            <div className="app-header-actions">
              <button
                type="button"
                onClick={() => setShowConversation(true)}
                data-testid="open-conversation"
              >
                💬 Conversar
              </button>
              <button
                type="button"
                className="btn-secondary"
                onClick={() => setShowSettings(true)}
                data-testid="open-settings"
              >
                ⚙️ Configuración
              </button>
            </div>
          )}
        </div>
        <BackendStatus />
      </header>
      <main>
        {/* La práctica se OCULTA, no se desmonta: entrar a Configuración o a
            la conversación no debe borrar la palabra escrita, la toma grabada
            ni los resultados */}
        <div hidden={inAnotherView}>
          <PronunciationPractice />
          <Home />
        </div>
        {/* La charla tampoco se desmonta: el historial sobrevive a volver y
            entrar, igual que la toma de la práctica */}
        <div hidden={!showConversation}>
          <Conversation
            onBack={() => setShowConversation(false)}
            onOpenSettings={() => {
              setShowConversation(false)
              setShowSettings(true)
            }}
          />
        </div>
        {showSettings && <Settings onBack={() => setShowSettings(false)} />}
      </main>
    </div>
  )
}

export default App