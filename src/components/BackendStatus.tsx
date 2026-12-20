import { useEffect, useState } from 'react'
import { health, type Health } from '../lib/tauri'

type Status = 'cargando' | 'online' | 'offline'

/** Cada cuánto se re-consulta: un modelo puede descargarse con la app abierta. */
const REFRESH_MS = 5_000

/** Muestra si el backend Rust responde y qué motores de voz hay disponibles. */
export default function BackendStatus() {
  const [status, setStatus] = useState<Status>('cargando')
  const [info, setInfo] = useState<Health | null>(null)

  useEffect(() => {
    let alive = true
    const check = () => {
      health()
        .then((h) => {
          if (!alive) return
          setInfo(h)
          setStatus('online')
        })
        .catch(() => {
          if (alive) setStatus('offline')
        })
    }
    check()
    // La barra no debe congelarse: al descargar un modelo en Configuración
    // el estado se actualiza solo, sin reiniciar la app.
    const id = setInterval(check, REFRESH_MS)
    return () => {
      alive = false
      clearInterval(id)
    }
  }, [])

  const text =
    status === 'cargando'
      ? 'Conectando con el motor…'
      : status === 'offline'
        ? 'Backend no disponible (modo navegador)'
        : `Backend listo · v${info?.version} · STT ${info?.audio.stt ? 'listo' : 'sin modelo'} · TTS ${info?.audio.tts ? 'listo' : 'no disponible'}`

  return (
    <p role="status" data-testid="backend-status" data-state={status}>
      {text}
    </p>
  )
}