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

let listenId = 0
const listeners = new Map()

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

    // La API JS de eventos usa estos comandos internos
    case 'plugin:event|listen':
      listenId += 1
      listeners.set(args.event, args.handler)
      return Promise.resolve(listenId)

    case 'plugin:event|unlisten':
      listeners.delete(args.event)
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

window.__TAURI__ = {
  core: { invoke: mockInvoke },
  events: {
    listen: (event, cb) => {
      listeners.set(event, cb)
      return Promise.resolve(() => listeners.delete(event))
    },
    emit: (event, payload) => {
      console.log('[Tauri Mock] emit:', event, payload)
      return Promise.resolve()
    },
  },
}

/** Dispara un evento como si lo emitiera el backend: window.__e2e_emit('audio-level', {...}) */
window.__e2e_emit = (event, payload) => {
  const handler = listeners.get(event)
  if (handler) handler({ id: 0, event, payload })
}