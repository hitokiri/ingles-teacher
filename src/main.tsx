import React from 'react'
import ReactDOM from 'react-dom/client'
import App from './App'
import './index.css'

// En e2e el mock de Tauri se inyecta delante de este archivo (ver vite.config.ts)
if (import.meta.env.VITE_E2E_TEST) {
  console.log('[E2E] Backend Tauri simulado')
}

ReactDOM.createRoot(document.getElementById('root')!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
)