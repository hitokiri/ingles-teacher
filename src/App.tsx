import BackendStatus from './components/BackendStatus'
import MicTest from './components/MicTest'
import ModelPicker from './components/ModelPicker'
import PronunciationPractice from './components/PronunciationPractice'
import SettingsPanel from './components/SettingsPanel'
import Home from './pages/Home'

function App() {
  return (
    <div className="app">
      <header className="app-header">
        <h1>
          Inglés Teacher<span aria-hidden="true" className="wordmark-dot">.</span>
        </h1>
        <p className="tagline">Tu companero para practicar ingles</p>
        <BackendStatus />
      </header>
      <main>
        <ModelPicker />
        <MicTest />
        <PronunciationPractice />
        <SettingsPanel />
        <Home />
      </main>
    </div>
  )
}

export default App