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

/** Poner localStorage['__e2e_download_fail__'] = '1' para simular una descarga rota. */
const downloadFails = () => {
  try {
    return localStorage.getItem('__e2e_download_fail__') === '1'
  } catch (_) {
    return false
  }
}

/** Poner localStorage['__e2e_heard__'] = 'sink' para cambiar lo que "se escucha". */
const heardText = () => {
  try {
    return localStorage.getItem('__e2e_heard__') || 'Hola, mundo.'
  } catch (_) {
    return 'Hola, mundo.'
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

/** Entrega un evento a todas las suscripciones vivas, como haria el backend. */
const dispatch = (event, payload) => {
  const handlers = listeners.get(event)
  if (!handlers) return
  for (const handler of handlers.values()) {
    handler({ id: 0, event, payload })
  }
}

// Catalogo espejo del catalogo Rust (models/mod.rs)
const catalog = [
  { id: 'tiny', name: 'Tiny', description: 'El mas rapido.', filename: 'ggml-tiny.en.bin', size_mb: 77.7, is_recommended: false },
  { id: 'small', name: 'Small', description: 'Buen equilibrio.', filename: 'ggml-small.en.bin', size_mb: 487.6, is_recommended: true },
]

// Catalogo espejo del catalogo de conversacion (models/llm.rs)
const llmCatalog = [
  {
    id: 'qwen3.5-2b-ud-q2-k-xl',
    name: 'Qwen3.5 2B · Q2_K_XL (el más ligero)',
    description: 'Lo mínimo para conversar: para máquinas con poca memoria o poco disco.',
    pros: ['Pesa lo mínimo (~0.9 GB) y funciona en casi cualquier equipo'],
    cons: ['Calidad claramente menor: más errores y vocabulario pobre'],
    filename: 'Qwen3.5-2B-UD-Q2_K_XL.gguf',
    size_mb: 921.8,
    is_recommended: false,
  },
  {
    id: 'qwen3.5-2b-q4-km',
    name: 'Qwen3.5 2B · Q4_K_M',
    description: 'El equilibrio probado en la app: conversa fluido sin internet.',
    pros: [
      'Rápido en Apple Silicon (medido: ~46 tokens/s en un M4 Pro)',
      'Ligero en memoria: cómodo en equipos con 8 GB de RAM',
    ],
    cons: ['Vocabulario y matices más limitados que el 4B'],
    filename: 'Qwen3.5-2B-Q4_K_M.gguf',
    size_mb: 1221.5,
    is_recommended: true,
  },
  {
    id: 'qwen3.5-2b-q8-0',
    name: 'Qwen3.5 2B · Q8_0',
    description: 'Casi la calidad completa del 2B: el mismo cerebro, menos compresión.',
    pros: ['Respuestas más estables, con menos errores gramaticales'],
    cons: ['Pesa ~1.9 GB y va algo más lento'],
    filename: 'Qwen3.5-2B-Q8_0.gguf',
    size_mb: 1918.8,
    is_recommended: false,
  },
  {
    id: 'qwen3.5-4b-q4-km',
    name: 'Qwen3.5 4B · Q4_K_M',
    description: 'El más capaz: conversaciones más ricas y mejor contexto.',
    pros: ['Mejor vocabulario, gramática y comprensión de lo que dices'],
    cons: ['Pide 16 GB de RAM (o más) para ir cómodo', 'La descarga pesa ~2.6 GB'],
    filename: 'Qwen3.5-4B-Q4_K_M.gguf',
    size_mb: 2614.0,
    is_recommended: false,
  },
]

const state = {
  recording: false,
  downloaded: [],
  active: null,
  // Modelos de conversacion (el companero): estado aparte del de voz
  llmDownloaded: [],
  llmActive: null,
  // Ultimo tema mandado al companero (lo leen las pruebas de temas)
  lastChatTopic: null,
}

/** Descargas simuladas: id -> { timer, progress } */
const downloads = new Map()

// Lo usan los dos catalogos (voz y conversacion); solo cambian los eventos
// que emite y la lista donde se anota lo descargado
const startDownload = (id, kind = 'voice') => {
  const llm = kind === 'llm'
  const events = llm
    ? { progress: 'llm-download-progress', complete: 'llm-download-complete', updated: 'llm-models-updated' }
    : { progress: 'model-download-progress', complete: 'model-download-complete', updated: 'models-updated' }
  const already = llm ? state.llmDownloaded : state.downloaded
  if (already.includes(id)) return Promise.reject(new Error('El modelo ya esta descargado'))
  if (downloads.has(id)) return Promise.reject(new Error('El modelo ya se esta descargando'))

  let progress = 0
  const timer = setInterval(() => {
    progress += 25
    const handle = downloads.get(id)
    if (handle) handle.progress = progress
    const fails = downloadFails()

    if (fails && progress >= 50) {
      clearInterval(timer)
      downloads.delete(id)
      dispatch(events.complete, { id, ok: false, error: 'simulada: cayo la red' })
      dispatch(events.updated)
      return
    }
    if (progress >= 100) {
      clearInterval(timer)
      downloads.delete(id)
      // Se relea el estado: borrar otro modelo reemplaza el arreglo entero
      const target = llm ? state.llmDownloaded : state.downloaded
      target.push(id)
      dispatch(events.progress, { id, downloaded: 100, total: 100, percentage: 100 })
      dispatch(events.complete, { id, ok: true })
      dispatch(events.updated)
      return
    }
    dispatch(events.progress, { id, downloaded: progress, total: 100, percentage: progress })
  }, 120)

  downloads.set(id, { timer, progress: 0 })
  return Promise.resolve(undefined)
}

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
        // Espejo del backend real: STT listo solo con modelo descargado
        audio: { stt: state.downloaded.length > 0, tts: true },
      })

    case 'start_listening':
      state.recording = true
      return Promise.resolve({
        recording: true,
        device: 'Micrófono simulado',
        sample_rate: 48000,
        channels: 1,
      })

    case 'list_input_devices':
      // Micrófonos típicos de una MacBook, como los devolvería el backend
      return Promise.resolve([
        { name: 'MacBook Pro Microphone', is_default: true },
        { name: 'External Mic', is_default: false },
      ])

    case 'stop_listening':
      state.recording = false
      return Promise.resolve(undefined)

    case 'audio_state':
      return Promise.resolve(state.recording)

    case 'recorded_seconds':
      return Promise.resolve(3.2)

    case 'list_models':
      return Promise.resolve(
        catalog.map((model) => ({
          ...model,
          is_downloaded: state.downloaded.includes(model.id),
          is_downloading: downloads.has(model.id),
          download_progress: downloads.get(model.id)?.progress ?? 0,
          is_active: state.active === model.id,
        })),
      )

    case 'download_model':
      return startDownload(args.id)

    case 'cancel_download': {
      const handle = downloads.get(args.id)
      if (!handle) return Promise.reject(new Error('No hay ninguna descarga en curso'))
      clearInterval(handle.timer)
      downloads.delete(args.id)
      dispatch('model-download-complete', { id: args.id, ok: false, error: 'Descarga cancelada' })
      dispatch('models-updated')
      return Promise.resolve(undefined)
    }

    case 'select_model':
      if (!state.downloaded.includes(args.id)) {
        return Promise.reject(new Error('El modelo no esta descargado'))
      }
      state.active = args.id
      return Promise.resolve(undefined)

    case 'delete_model':
      state.downloaded = state.downloaded.filter((m) => m !== args.id)
      if (state.active === args.id) state.active = null
      return Promise.resolve(undefined)

    case 'list_llm_models':
      return Promise.resolve(
        llmCatalog.map((model) => ({
          ...model,
          is_downloaded: state.llmDownloaded.includes(model.id),
          is_downloading: downloads.has(model.id),
          download_progress: downloads.get(model.id)?.progress ?? 0,
          is_active: state.llmActive === model.id,
        })),
      )

    case 'download_llm_model':
      return startDownload(args.id, 'llm')

    case 'cancel_llm_download': {
      const handle = downloads.get(args.id)
      if (!handle) return Promise.reject(new Error('No hay ninguna descarga en curso'))
      clearInterval(handle.timer)
      downloads.delete(args.id)
      dispatch('llm-download-complete', { id: args.id, ok: false, error: 'Descarga cancelada' })
      dispatch('llm-models-updated')
      return Promise.resolve(undefined)
    }

    case 'select_llm_model':
      if (!state.llmDownloaded.includes(args.id)) {
        return Promise.reject(new Error('El modelo no esta descargado'))
      }
      state.llmActive = args.id
      return Promise.resolve(undefined)

    case 'delete_llm_model':
      state.llmDownloaded = state.llmDownloaded.filter((m) => m !== args.id)
      if (state.llmActive === args.id) state.llmActive = null
      return Promise.resolve(undefined)

    case 'llm_status': {
      // Poner localStorage['__e2e_no_llm__'] = '1' para simular sin modelo
      const noModel = localStorage.getItem('__e2e_no_llm__') === '1'
      return Promise.resolve({
        available: !noModel,
        path: noModel ? null : '/modelos/e2e/Qwen3.5-2B-Q4_K_M.gguf',
        dir: '/modelos/e2e',
      })
    }

    case 'llm_chat':
      // El worker real tarda ~1 s y el modelo responde; el mock contesta al
      // instante y siempre igual (determinista para las pruebas). Anota el
      // tema para verificar que llega del todo
      state.lastChatTopic = args.topic ?? null
      return Promise.resolve({
        text: "Hi! I'm doing great, thanks. How was your day?",
        device: 'GPU (Metal)',
        tokens_per_second: 46.3,
      })

    case 'speak':
      // La síntesis real habla en voz alta; en e2e solo se verifica el contrato
      return Promise.resolve(undefined)

    case 'transcribe_last':
      if (state.downloaded.length === 0) {
        return Promise.reject(
          new Error('Falta el modelo de reconocimiento de voz: descárgalo en Configuración → Modelos'),
        )
      }
      return Promise.resolve({ text: heardText(), segments: [] })

    case 'score_pronunciation': {
      // Espejo del contrato Rust (pronounce/score.rs), determinista para
      // el ejemplo del plan: think -> sink sale 62 'review' con confusion Tipica
      const target = (args.target || '').trim()
      const heard = (args.heard || '').trim()
      if (!target) {
        return Promise.reject(new Error('Escribe la palabra o frase que quieres practicar'))
      }
      if (!heard) {
        return Promise.reject(new Error('No oí tu voz; graba de nuevo y pronuncia la palabra completa'))
      }
      return Promise.resolve({
        target: args.target,
        heard: args.heard,
        score: 62,
        verdict: 'review',
        words: [
          {
            expected: target.toLowerCase(),
            heard: heard.toLowerCase(),
            score: 62,
            expected_ipa: 'ˈθɪŋk',
            heard_ipa: 'ˈsɪŋk',
            heard_in_dict: true,
          },
        ],
        issues: [
          {
            expected: 'TH',
            expected_display: 'θ',
            expected_sound: 'la «th» sorda de «think» (lengua entre los dientes)',
            heard: 'S',
            heard_display: 's',
            heard_sound: 'la «s» de «sun»',
            kind: 'substituted',
            tip: 'Pon la punta de la lengua entre los dientes y sopla sin voz',
            typical: true,
          },
        ],
      })
    }

    case 'speak_reference':
      // La síntesis real habla en voz alta; en e2e solo se verifica el contrato
      return Promise.resolve(undefined)

    case 'list_tts_voices':
      // Voces inglesas típicas de macOS, como las devolvería el backend
      return Promise.resolve(['Samantha', 'Alex', 'Daniel', 'Ava'])

    case 'get_last_recording': {
      // WAV PCM16 de 0.1 s de silencio a 16 kHz, como entregaría el backend
      const rate = 16000
      const n = rate / 10
      const bytes = new Uint8Array(44 + n * 2)
      const dv = new DataView(bytes.buffer)
      const ascii = (offset, text) => {
        for (let i = 0; i < text.length; i += 1) dv.setUint8(offset + i, text.charCodeAt(i))
      }
      ascii(0, 'RIFF')
      dv.setUint32(4, 36 + n * 2, true)
      ascii(8, 'WAVE')
      ascii(12, 'fmt ')
      dv.setUint32(16, 16, true)
      dv.setUint16(20, 1, true)
      dv.setUint16(22, 1, true)
      dv.setUint32(24, rate, true)
      dv.setUint32(28, rate * 2, true)
      dv.setUint16(32, 2, true)
      dv.setUint16(34, 16, true)
      ascii(36, 'data')
      dv.setUint32(40, n * 2, true)
      let binary = ''
      for (let i = 0; i < bytes.length; i += 1) binary += String.fromCharCode(bytes[i])
      return Promise.resolve(btoa(binary))
    }

    case 'analyze_prosody': {
      // Espejo del contrato Rust (prosody/mod.rs), determinista:
      // contorno bajante (entonacion de afirmacion)
      const contour = Array.from({ length: 24 }, (_, i) => [
        Number(((i / 23) * 1.4).toFixed(2)),
        Number((220 - (i / 23) * 80).toFixed(1)),
      ])
      return Promise.resolve({
        voiced_fraction: 0.92,
        mean_f0: 181,
        f0_std: 23.5,
        f0_range: [142, 218],
        contour,
        contour_shape: 'falling',
        words_per_minute: 128,
        notes: [
          'La voz baja al final: asi se dicen las afirmaciones en ingles.',
          'Ritmo: 128 palabras por minuto de voz.',
        ],
      })
    }

    case 'alignment_status': {
      // El modelo de alineación se da por instalado en las pruebas e2e
      return Promise.resolve({ available: true, dir: '/modelos/e2e' })
    }

    case 'align_pronunciation': {
      // El backend real cubre todo el texto; el mock deja la última letra
      // fuera a propósito para probar la red de seguridad de la UI
      const target: string = String(args.target ?? '')
      const chars = [...target.toLowerCase()].filter((c) => /[a-z]/.test(c))
      const spans = chars.slice(0, Math.max(chars.length - 1, 0)).map((c, i) => ({
        label: c.charCodeAt(0),
        start_ms: 40 + i * 80,
        end_ms: 40 + (i + 1) * 80,
        // La «i» (tercera letra) suena lejos de lo esperado
        gop: c === 'i' ? -5.2 : -0.6,
      }))
      return Promise.resolve({ chars, spans })
    }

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
window.__e2e_emit = (event, payload) => dispatch(event, payload)

/** El ultimo tema que la interfaz mando al companero (null si nunca hubo). */
window.__e2e_last_chat_topic = () => state.lastChatTopic
