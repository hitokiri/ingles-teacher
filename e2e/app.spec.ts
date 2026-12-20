import { expect, test } from '@playwright/test'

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
  await expect(page.getByTestId('module-pronunciation')).toContainText('Pendiente')
})

test('la prueba de micrófono empieza y detiene la escucha', async ({ page }) => {
  await page.goto('/')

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
  await page.getByTestId('mic-toggle').click()
  await expect(page.getByTestId('mic-info')).toContainText('Micrófono simulado')

  await page.evaluate(() => window.__e2e_emit?.('audio-level', { level: 0.5, peak: 0.8 }))
  await expect(page.getByTestId('mic-level-text')).toHaveText('Nivel: 50%')
  await expect(page.getByTestId('mic-level')).toHaveAttribute('style', /width: 50%/)
})

test('el fin de turno del VAD detiene la escucha solo', async ({ page }) => {
  await page.goto('/')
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