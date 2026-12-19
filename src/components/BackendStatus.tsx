import { useEffect, useState } from 'react'
import { health, type Health } from '../lib/tauri'

type Status = 'cargando' | 'online' | 'offline'

/** Muestra si el backend Rust responde y que motores de voz hay cargados. */
export default function BackendStatus() {
  const [status, setStatus] = useState<Status>('cargando')
  const [info, setInfo] = useState<Health | null>(null)

  useEffect(() => {
    let alive = true
    health()
      .then((h) => {
        if (!alive) return
        setInfo(h)
        setStatus('online')
      })
      .catch(() => {
        if (alive) setStatus('offline')
      })
    return () => {
      alive = false
    }
  }, [])

  const text =
    status === 'cargando'
      ? 'Conectando con el motor…'
      : status === 'offline'
        ? 'Backend no disponible (modo navegador)'
        : `Backend listo · v${info?.version} · STT ${info?.audio.stt ? 'listo' : 'sin cargar'} · TTS ${info?.audio.tts ? 'listo' : 'sin cargar'}`

  return (
    <p role="status" data-testid="backend-status" data-state={status}>
      {text}
    </p>
  )
}