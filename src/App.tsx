import BackendStatus from './components/BackendStatus'
import MicTest from './components/MicTest'
import Home from './pages/Home'

function App() {
  return (
    <div className="app">
      <header className="app-header">
        <h1>Inglés Teacher</h1>
        <p className="tagline">Tu companero para practicar ingles</p>
        <BackendStatus />
      </header>
      <main>
        <MicTest />
        <Home />
      </main>
    </div>
  )
}

export default App