import BackendStatus from './components/BackendStatus'
import Home from './pages/Home'

function App() {
  return (
    <div className="app">
      <header className="app-header">
        <h1>Strata</h1>
        <p className="tagline">Tu companero para practicar ingles</p>
        <BackendStatus />
      </header>
      <main>
        <Home />
      </main>
    </div>
  )
}

export default App