import { expect, test } from '@playwright/test'

test('la app arranca y muestra el nombre', async ({ page }) => {
  await page.goto('/')
  await expect(page.getByRole('heading', { level: 1, name: 'Strata' })).toBeVisible()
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