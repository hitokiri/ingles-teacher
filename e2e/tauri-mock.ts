// @ts-nocheck
// Mock de la API de Tauri para las pruebas e2e (no hay backend Rust).
// Se inyecta delante de main.tsx cuando VITE_E2E_TEST=true (ver vite.config.ts).

console.log('[E2E Mock] Preparando la API de Tauri simulada')

/** Poner localStorage['__e2e_backend__'] = 'offline' para simular un backend caido. */
const backendMode = () => {
  try {
    return localStorage.getItem('__e2e_backend__') || 'online'
  } catch (_) {
    return 'online'
  }
}

// Como el plugin real: cada suscripcion tiene su propio id y el unlisten
// solo elimina ESA suscripcion (con React.StrictMode hay dos montajes y
// las cancelaciones llegan fuera de orden).
let listenId = 0
/** event -> Map(listenId -> handler) */
const listeners = new Map()

const subscribe = (event, handler) => {
  listenId += 1
  if (!listeners.has(event)) listeners.set(event, new Map())
  listeners.get(event).set(listenId, handler)
  return listenId
}

const unsubscribe = (event, id) => {
  listeners.get(event)?.delete(id)
}

const state = { recording: false }

const mockInvoke = (cmd, args) => {
  console.log('[Tauri Mock] invoke:', cmd, args)
  switch (cmd) {
    case 'health':
      if (backendMode() === 'offline') return Promise.reject(new Error('Backend no disponible'))
      return Promise.resolve({
        ok: true,
        version: '0.1.0-e2e',
        os: 'macos',
        arch: 'aarch64',
        audio: { stt: false, tts: false },
      })

    case 'start_listening':
      state.recording = true
      return Promise.resolve({
        recording: true,
        device: 'Micrófono simulado',
        sample_rate: 48000,
        channels: 1,
      })

    case 'stop_listening':
      state.recording = false
      return Promise.resolve(undefined)

    case 'audio_state':
      return Promise.resolve(state.recording)

    case 'recorded_seconds':
      return Promise.resolve(3.2)

    // Modelos de reconocimiento de voz (el picker los lista al montar)
    case 'list_models':
      return Promise.resolve([
        {
          id: 'tiny', name: 'Tiny', description: 'El mas rapido.', filename: 'ggml-tiny.en.bin',
          size_mb: 77.7, is_downloaded: false, is_downloading: false,
          download_progress: 0, is_active: false, is_recommended: false,
        },
        {
          id: 'small', name: 'Small', description: 'Buen equilibrio.', filename: 'ggml-small.en.bin',
          size_mb: 487.6, is_downloaded: true, is_downloading: false,
          download_progress: 0, is_active: true, is_recommended: true,
        },
      ])

    case 'transcribe_last':
      return Promise.resolve({ text: 'Hola, mundo.', segments: [] })

    // La API JS de eventos usa estos comandos internos
    case 'plugin:event|listen':
      return Promise.resolve(subscribe(args.event, args.handler))

    case 'plugin:event|unlisten':
      unsubscribe(args.event, args.eventId)
      return Promise.resolve(undefined)

    default:
      return Promise.resolve(undefined)
  }
}

window.__TAURI_INTERNALS__ = {
  invoke: mockInvoke,
  transformCallback: (cb) => cb,
  unregisterCallback: () => {},
}

// La API de eventos de Tauri desuscribe por esta via al cancelar un listen()
window.__TAURI_EVENT_PLUGIN_INTERNALS__ = {
  unregisterListener: () => {},
}

window.__TAURI__ = {
  core: { invoke: mockInvoke },
  events: {
    listen: (event, cb) => {
      const id = subscribe(event, cb)
      return Promise.resolve(() => unsubscribe(event, id))
    },
    emit: (event, payload) => {
      console.log('[Tauri Mock] emit:', event, payload)
      return Promise.resolve()
    },
  },
}

/** Dispara un evento como si lo emitiera el backend: window.__e2e_emit('audio-level', {...}) */
window.__e2e_emit = (event, payload) => {
  const handlers = listeners.get(event)
  if (!handlers) return
  // El plugin real entrega el evento a todas las suscripciones vivas
  for (const handler of handlers.values()) {
    handler({ id: 0, event, payload })
  }
}