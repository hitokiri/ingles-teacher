import AxeBuilder from '@axe-core/playwright'
import { expect, test } from '@playwright/test'

test('la pantalla principal no tiene errores de accesibilidad', async ({ page }) => {
  await page.goto('/')
  await page.getByTestId('backend-status').waitFor()

  const results = await new AxeBuilder({ page }).analyze()
  expect(results.violations).toEqual([])
})