import { expect, test } from '@playwright/test'
import type { Page } from '@playwright/test'

/** Abre el panel de configuración (modelos, micrófono y voz viven ahí). */
async function openSettings(page: Page) {
  await page.getByTestId('open-settings').click()
  await expect(page.getByTestId('settings-page')).toBeVisible()
}

test('la app arranca y muestra el nombre', async ({ page }) => {
  await page.goto('/')
  await expect(page.getByRole('heading', { level: 1, name: 'Inglés Teacher' })).toBeVisible()
})

test('el backend simulado responde', async ({ page }) => {
  await page.goto('/')
  const status = page.getByTestId('backend-status')
  await expect(status).toHaveAttribute('data-state', 'online')
  await expect(status).toContainText('v0.1.0-e2e')
})

test('avisa cuando el backend no esta disponible', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('__e2e_backend__', 'offline'))
  await page.goto('/')
  await expect(page.getByTestId('backend-status')).toHaveAttribute('data-state', 'offline')
})

test('muestra los modulos del plan', async ({ page }) => {
  await page.goto('/')
  await expect(page.getByTestId('module-stt')).toBeVisible()
  await expect(page.getByTestId('module-conversation')).toBeVisible()
  // La pronunciación ya está en progreso (Fase 1: score fonético)
  await expect(page.getByTestId('module-pronunciation')).toContainText('En progreso')
})

test('el generador rellena la palabra objetivo según el nivel', async ({ page }) => {
  await page.goto('/')

  await page.getByTestId('word-random').click()
  await expect(page.getByTestId('pron-target')).not.toHaveValue('')

  await page.getByTestId('word-level').selectOption('dificil')
  const primera = await page.getByTestId('pron-target').inputValue()
  await page.getByTestId('word-random').click()
  const segunda = await page.getByTestId('pron-target').inputValue()
  expect(segunda).not.toBe('')
  // La palabra generada se puede grabar y puntuar como cualquier otra
  await expect(page.getByTestId('pron-record')).toBeVisible()
  expect(primera).not.toBe(segunda)
})

test('la prueba de micrófono empieza y detiene la escucha', async ({ page }) => {
  await page.goto('/')
  await openSettings(page)

  const button = page.getByTestId('mic-toggle')
  await expect(button).toHaveText('Empezar a escuchar')
  // Estado inicial: sin grabación ninguna
  await expect(page.getByTestId('mic-info')).toHaveText('Detenido')

  await button.click()
  await expect(page.getByTestId('mic-info')).toContainText('Micrófono simulado · 48000 Hz · 1 canal(es)')
  await expect(button).toHaveText('Detener')

  await button.click()
  // El mock simuló 3.2 s grabadas: se muestran en vez del "Detenido"
  await expect(page.getByTestId('mic-info')).toHaveText('Grabado: 3.2 s')
  await expect(button).toHaveText('Empezar a escuchar')
})

test('el medidor refleja el nivel de audio que emite el backend', async ({ page }) => {
  await page.goto('/')
  await openSettings(page)
  await page.getByTestId('mic-toggle').click()
  await expect(page.getByTestId('mic-info')).toContainText('Micrófono simulado')

  await page.evaluate(() => window.__e2e_emit?.('audio-level', { level: 0.5, peak: 0.8 }))
  await expect(page.getByTestId('mic-level-text')).toHaveText('Nivel: 50%')
  await expect(page.getByTestId('mic-level')).toHaveAttribute('style', /width: 50%/)
})

test('el fin de turno del VAD detiene la escucha solo', async ({ page }) => {
  await page.goto('/')
  await openSettings(page)
  const button = page.getByTestId('mic-toggle')
  await button.click()
  await expect(button).toHaveText('Detener')

  await page.evaluate(() =>
    window.__e2e_emit?.('turn-complete', { reason: 'silence', speech_ms: 1500, total_ms: 3200 }),
  )

  await expect(button).toHaveText('Empezar a escuchar')
  await expect(page.getByTestId('turn-note')).toContainText('Hiciste una pausa')
  await expect(page.getByTestId('mic-info')).toContainText('Grabado: 3.2 s')
})

test('la descarga de un modelo muestra progreso, termina y se puede activar', async ({ page }) => {
  await page.goto('/')
  await openSettings(page)
  const tiny = page.getByTestId('model-tiny')
  await expect(tiny).toBeVisible()

  await tiny.getByRole('button', { name: 'Descargar' }).click()

  // Mientras descarga: boton de cancelar y barra de progreso
  await expect(tiny.getByRole('button', { name: /Cancelar/ })).toBeVisible()
  await expect(page.getByTestId('download-progress-tiny')).toBeVisible()

  // El mock termina en ~0.5 s: modelo descargado, aviso y acciones
  await expect(page.getByTestId('models-note')).toContainText('descargado y verificado', { timeout: 5000 })
  await expect(tiny.getByRole('button', { name: 'Borrar' })).toBeVisible()

  await tiny.getByRole('button', { name: 'Usar' }).click()
  await expect(tiny).toContainText('En uso')
})

test('un fallo de descarga se le muestra al usuario y permite reintentar', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('__e2e_download_fail__', '1'))
  await page.goto('/')
  await openSettings(page)
  const tiny = page.getByTestId('model-tiny')

  await tiny.getByRole('button', { name: 'Descargar' }).click()

  await expect(page.getByTestId('models-error')).toContainText('cayo la red', { timeout: 5000 })
  await expect(page.getByRole('alert')).toBeVisible()
  // El modelo vuelve al estado de reposo: se puede volver a intentar
  await expect(tiny.getByRole('button', { name: 'Descargar' })).toBeVisible()
})

test('cancelar una descarga la detiene y avisa', async ({ page }) => {
  await page.goto('/')
  await openSettings(page)
  const tiny = page.getByTestId('model-tiny')

  await tiny.getByRole('button', { name: 'Descargar' }).click()
  await expect(tiny.getByRole('button', { name: /Cancelar/ })).toBeVisible()

  await tiny.getByRole('button', { name: /Cancelar/ }).click()

  await expect(page.getByTestId('models-error')).toContainText('cancelada')
  await expect(tiny.getByRole('button', { name: 'Descargar' })).toBeVisible()
})

test('el catálogo de conversación muestra bondades y debilidades y se puede descargar', async ({ page }) => {
  await page.goto('/')
  await openSettings(page)
  const modelo = page.getByTestId('llm-model-qwen3.5-2b-q4-km')
  await expect(modelo).toBeVisible()
  // La decisión de descarga es informada: se ven las dos caras de cada modelo
  await expect(modelo).toContainText('Recomendado')
  await expect(modelo).toContainText('Rápido en Apple Silicon')
  await expect(modelo).toContainText('Vocabulario y matices más limitados')

  await modelo.getByRole('button', { name: 'Descargar' }).click()
  await expect(modelo.getByRole('button', { name: /Cancelar/ })).toBeVisible()

  // El mock termina en ~0.5 s: modelo descargado, aviso y acciones
  await expect(page.getByTestId('llm-models-note')).toContainText('descargado y verificado', { timeout: 5000 })
  await modelo.getByRole('button', { name: 'Usar' }).click()
  await expect(modelo).toContainText('En uso')
})

test('conversar: escribir, enviar y recibir la respuesta del compañero', async ({ page }) => {
  await page.goto('/')
  await page.getByTestId('open-conversation').click()
  await expect(page.getByTestId('conversation-page')).toBeVisible()

  await page.getByTestId('chat-input').fill('Hello!')
  await page.getByTestId('chat-send').click()

  await expect(page.getByTestId('chat-msg-0')).toContainText('Hello!')
  await expect(page.getByTestId('chat-msg-1')).toContainText('How was your day?', { timeout: 5000 })
  // El hardware y la velocidad con que respondió
  await expect(page.getByTestId('chat-msg-1')).toContainText('GPU (Metal)')
  // Se puede pedir que la lea en voz alta (la respuesta es el mensaje 1)
  await expect(page.getByTestId('chat-speak-1')).toBeVisible()
})

test('conversar: el fin de turno transcribe y responde sin pulsar nada', async ({ page }) => {
  await page.goto('/')

  // Hablar necesita el modelo de reconocimiento (vive en Configuración)
  await page.getByTestId('open-settings').click()
  await page.getByTestId('model-tiny').getByRole('button', { name: 'Descargar' }).click()
  await expect(page.getByTestId('models-note')).toContainText('descargado', { timeout: 5000 })
  await page.getByTestId('settings-back').click()

  await page.getByTestId('open-conversation').click()
  await page.getByTestId('chat-mic').click()
  await expect(page.getByTestId('chat-mic')).toHaveText('Detener')

  // El VAD simulado termina el turno por pausa
  await page.evaluate(() =>
    window.__e2e_emit?.('turn-complete', { reason: 'silence', speech_ms: 1200, total_ms: 3000 }),
  )

  // Lo «escuchado» por el mock se transcribe y el compañero responde solo
  await expect(page.getByTestId('chat-msg-0')).toContainText('Hola, mundo.')
  await expect(page.getByTestId('chat-msg-1')).toContainText('How was your day?', { timeout: 5000 })
  await expect(page.getByTestId('chat-mic')).toContainText('Hablar')
})

test('sin modelo de conversación la vista guía a Configuración', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('__e2e_no_llm__', '1'))
  await page.goto('/')
  await page.getByTestId('open-conversation').click()

  await expect(page.getByTestId('conversation-no-model')).toBeVisible()
  await page.getByTestId('conversation-open-settings').click()
  await expect(page.getByTestId('settings-page')).toBeVisible()
})

test('conversar: elegir un tema y conversar sobre él', async ({ page }) => {
  await page.goto('/')
  await page.getByTestId('open-conversation').click()

  await page.getByTestId('chat-topic-select').selectOption({ label: 'Viajes y vacaciones' })
  await page.getByTestId('chat-input').fill('I love traveling!')
  await page.getByTestId('chat-send').click()

  await expect(page.getByTestId('chat-msg-1')).toContainText('How was your day?', { timeout: 5000 })
  // El tema viaja con el turno hasta el backend (no se queda en la vista)
  expect(await page.evaluate(() => window.__e2e_last_chat_topic?.())).toBe('Viajes y vacaciones')
})

test('conversar: tema al azar y tema propio que se guarda', async ({ page }) => {
  await page.goto('/')
  await page.getByTestId('open-conversation').click()

  // 🎲 elige un tema sugerido: ya no es charla libre
  await page.getByTestId('chat-topic-random').click()
  const select = page.getByTestId('chat-topic-select')
  await expect(select).not.toHaveValue('')

  // Un tema propio: queda elegido y persiste en el navegador
  await page.getByTestId('chat-topic-new').fill('Mi equipo de fútbol')
  await page.getByTestId('chat-topic-add').click()
  await expect(select).toHaveValue('Mi equipo de fútbol')
  expect(await page.evaluate(() => localStorage.getItem('ingles-teacher.topics'))).toBe(
    '["Mi equipo de fútbol"]',
  )
})

test('grabar, parar y transcribir muestra el texto reconocido', async ({ page }) => {
  await page.goto('/')

  // La transcripcion necesita un modelo descargado; la prueba de micrófono
  // vive en esta misma vista, así que no hace salir ni entrar
  await openSettings(page)
  await page.getByTestId('model-tiny').getByRole('button', { name: 'Descargar' }).click()
  await expect(page.getByTestId('models-note')).toContainText('descargado', { timeout: 5000 })

  await page.getByTestId('mic-toggle').click()
  await expect(page.getByTestId('mic-toggle')).toHaveText('Detener')
  await page.getByTestId('mic-toggle').click()
  await expect(page.getByTestId('mic-toggle')).toHaveText('Empezar a escuchar')

  await page.getByTestId('mic-transcribe').click()
  await expect(page.getByTestId('transcription-text')).toContainText('Hola, mundo.')
})

test('transcribir sin modelo avisa del error', async ({ page }) => {
  await page.goto('/')
  await openSettings(page)

  await page.getByTestId('mic-toggle').click()
  await page.getByTestId('mic-toggle').click()
  await page.getByTestId('mic-transcribe').click()

  await expect(page.getByTestId('mic-error')).toContainText('modelo', { timeout: 5000 })
})

test('la práctica de pronunciación puntúa lo grabado', async ({ page }) => {
  // El mock "escucha" sink (lo configurable con __e2e_heard__)
  await page.addInitScript(() => localStorage.setItem('__e2e_heard__', 'sink'))
  await page.goto('/')

  // La transcripcion necesita un modelo descargado (vive en Configuración)
  await openSettings(page)
  await page.getByTestId('model-tiny').getByRole('button', { name: 'Descargar' }).click()
  await expect(page.getByTestId('models-note')).toContainText('descargado', { timeout: 5000 })
  await page.getByTestId('settings-back').click()

  await page.getByTestId('pron-target').fill('think')
  await page.getByTestId('pron-record').click()
  await expect(page.getByTestId('pron-record')).toHaveText('Detener')
  await page.getByTestId('pron-record').click()
  await expect(page.getByTestId('pron-record')).toHaveText('Grabar')

  await page.getByTestId('pron-practice').click()

  await expect(page.getByTestId('pron-score')).toContainText('62')
  await expect(page.getByTestId('pron-verdict')).toContainText('Repásala')
  await expect(page.getByTestId('pron-heard')).toContainText('sink')
  // El problema típico es->en con su consejo, en IPA
  await expect(page.getByTestId('pron-issues')).toContainText('θ')
  await expect(page.getByTestId('pron-issues')).toContainText('típico en hispanohablantes')
  // La frase explícita para quien no lee la fonética
  await expect(page.getByTestId('pron-issues')).toContainText('Dijiste la «s» de «sun» en vez de')
  await expect(page.getByTestId('pron-issues')).toContainText('Cómo arreglarlo:')
})

test('la práctica de pronunciación no puntúa sin palabra ni audio', async ({ page }) => {
  await page.goto('/')

  const practice = page.getByTestId('pron-practice')
  await expect(practice).toBeDisabled()

  await page.getByTestId('pron-target').fill('think')
  // Con palabra pero sin grabación todavía, sigue deshabilitado
  await expect(practice).toBeDisabled()
  // Sin toma grabada tampoco hay prosodia que analizar
  await expect(page.getByTestId('prosody-run')).toBeDisabled()
  // Y sin toma grabada tampoco hay nada que alinear
  await expect(page.getByTestId('align-run')).toBeDisabled()
  // El estado de grabación se ve: nunca un botón candado sin explicación
  await expect(page.getByTestId('pron-recording-state')).toHaveText('Sin grabación todavía')
})

test('la prosodia de la toma muestra contorno, métricas y notas', async ({ page }) => {
  await page.goto('/')

  await page.getByTestId('pron-record').click()
  await expect(page.getByTestId('pron-record')).toHaveText('Detener')
  await page.getByTestId('pron-record').click()
  await expect(page.getByTestId('pron-record')).toHaveText('Grabar')

  await page.getByTestId('prosody-run').click()

  await expect(page.getByTestId('prosody-panel')).toBeVisible()
  await expect(page.getByTestId('prosody-sparkline')).toBeVisible()
  const metrics = page.getByTestId('prosody-metrics')
  await expect(metrics).toContainText('bajando')
  await expect(metrics).toContainText('181 Hz')
  await expect(metrics).toContainText('92%')
  await expect(metrics).toContainText('128 ppm')
  await expect(page.getByTestId('prosody-notes')).toContainText('La voz baja al final')
})

test('la alineación letra a letra marca las flojas y la cola que falta', async ({ page }) => {
  await page.goto('/')

  await page.getByTestId('pron-target').fill('think')
  await page.getByTestId('pron-record').click()
  await expect(page.getByTestId('pron-record')).toHaveText('Detener')
  await page.getByTestId('pron-record').click()
  await expect(page.getByTestId('pron-record')).toHaveText('Grabar')

  await page.getByTestId('align-run').click()

  await expect(page.getByTestId('alignment-panel')).toBeVisible()
  // El mock alinea t-h-i-n y deja la k fuera; la i suena lejos
  await expect(page.getByTestId('alignment-chars')).toContainText('think'.slice(0, 4))
  const chars = page.locator('[data-testid^="align-char-"]')
  await expect(chars).toHaveCount(4)
  await expect(chars.nth(2)).toHaveClass('weak')
  await expect(page.getByTestId('alignment-weak')).toContainText('Una letra sonó lejos')
  await expect(page.getByTestId('alignment-missing')).toContainText('k')
})

test('en veredicto de fallo se ofrece escuchar el modelo y la propia toma', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('__e2e_heard__', 'sink'))
  await page.goto('/')

  await openSettings(page)
  await page.getByTestId('model-tiny').getByRole('button', { name: 'Descargar' }).click()
  await expect(page.getByTestId('models-note')).toContainText('descargado', { timeout: 5000 })
  await page.getByTestId('settings-back').click()

  await page.getByTestId('pron-target').fill('think')
  await page.getByTestId('pron-record').click()
  await expect(page.getByTestId('pron-record')).toHaveText('Detener')
  await page.getByTestId('pron-record').click()
  await expect(page.getByTestId('pron-record')).toHaveText('Grabar')

  await page.getByTestId('pron-practice').click()
  await expect(page.getByTestId('pron-score')).toContainText('62')

  // El mock puntúa 62 (repasar): las dos escuchas aparecen
  await expect(page.getByTestId('pron-speak-model')).toBeVisible()
  await expect(page.getByTestId('pron-speak-own')).toBeVisible()

  await page.getByTestId('pron-speak-model').click()
  await expect(page.getByTestId('pron-speak-model')).toHaveText('Escuchar cómo se dice', { timeout: 5000 })

  await page.getByTestId('pron-speak-own').click()
  // El WAV simulado dura 0.1 s: al terminar el botón vuelve y no hay error
  await expect(page.getByTestId('pron-speak-own')).toHaveText('Escuchar cómo lo dijiste', { timeout: 5000 })
  await expect(page.getByTestId('pron-error')).toHaveCount(0)
})

test('la configuración de voz y ritmo se ve, cambia y persiste', async ({ page }) => {
  await page.goto('/')
  await openSettings(page)

  // El panel pregunta al backend por las voces del sistema
  const voice = page.getByTestId('settings-voice')
  await expect(voice).toBeVisible()
  await expect(voice.locator('option')).toHaveCount(5) // automática + 4 del mock
  await expect(voice).toHaveValue('')

  // Elegir voz y subir el ritmo: se guarda al instante
  await voice.selectOption('Alex')
  const slider = page.getByTestId('settings-rate')
  await slider.focus()
  await slider.press('ArrowRight')
  await expect(page.getByTestId('settings-rate-value')).toHaveText('155 ppm')

  const stored = await page.evaluate(() => localStorage.getItem('ingles-teacher.settings'))
  expect(JSON.parse(stored ?? '{}')).toEqual({ voice: 'Alex', rate: 155, inputDevice: null })

  // Tras recargar, la configuración sigue ahí
  await page.reload()
  await openSettings(page)
  await expect(page.getByTestId('settings-voice')).toHaveValue('Alex')
  await expect(page.getByTestId('settings-rate-value')).toHaveText('155 ppm')
})

test('la configuración se abre desde el encabezado, es una vista aparte y vuelve', async ({ page }) => {
  await page.goto('/')

  // Lo que se lleva escrito no se reinicia al ir a configuración
  await page.getByTestId('pron-target').fill('three')

  // En la página principal no viven las tarjetas de configuración
  await expect(page.getByTestId('settings-page')).toHaveCount(0)
  await expect(page.getByTestId('model-tiny')).toHaveCount(0)

  await openSettings(page)
  // Estando dentro, el botón del encabezado desaparece: la vista tiene su volver
  await expect(page.getByTestId('open-settings')).toHaveCount(0)
  // Las secciones: audio (micrófono), voz, modelos y modelo de conversación
  await expect(page.getByTestId('settings-mic')).toBeVisible()
  await expect(page.getByTestId('settings-voice')).toBeVisible()
  await expect(page.getByTestId('model-tiny')).toBeVisible()
  // La práctica queda oculta mientras configuración está abierta
  await expect(page.getByTestId('pron-target')).toBeHidden()

  await page.getByTestId('settings-back').click()
  await expect(page.getByTestId('settings-page')).toHaveCount(0)
  // La página principal queda con la práctica y el mapa de módulos
  await expect(page.getByTestId('pron-target')).toBeVisible()
  await expect(page.getByTestId('pron-target')).toHaveValue('three')
  await expect(page.getByTestId('mic-toggle')).toHaveCount(0)
})

test('el micrófono elegido en configuración se lista y persiste', async ({ page }) => {
  await page.goto('/')
  await openSettings(page)

  const mic = page.getByTestId('settings-mic')
  await expect(mic).toBeVisible()
  // Predeterminado + 2 del mock
  await expect(mic.locator('option')).toHaveCount(3)
  await expect(mic).toHaveValue('')

  await mic.selectOption('External Mic')
  const stored = await page.evaluate(() => localStorage.getItem('ingles-teacher.settings'))
  expect(JSON.parse(stored ?? '{}')).toEqual({ voice: null, rate: 150, inputDevice: 'External Mic' })

  // La elección sobrevive a un recargar
  await page.reload()
  await openSettings(page)
  await expect(page.getByTestId('settings-mic')).toHaveValue('External Mic')
})
