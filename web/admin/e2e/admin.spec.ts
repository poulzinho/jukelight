import { randomUUID } from 'node:crypto'
import { type Page, expect, test } from '@playwright/test'
import { type Backend, startBackend } from './backend.ts'

// Made at run time, from the system's random numbers.
const PASSWORD = randomUUID()

async function screenshot(page: Page, name: string) {
  const project = test.info().project.name
  await page.screenshot({ path: `test-results/screens/${project}-${name}.png`, fullPage: true })
}

/** Nothing reaches past the screen's width. */
async function expectNoSidewaysScroll(page: Page) {
  const overflow = await page.evaluate(
    () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
  )
  expect(overflow).toBeLessThanOrEqual(0)
}

async function createAdmin(page: Page, backend: Backend) {
  await page.goto(`${backend.url}/admin`)
  await expect(page.getByRole('heading', { name: 'Create the admin' })).toBeVisible()
  await page.getByLabel('Password').fill(PASSWORD)
  await page.getByRole('button', { name: 'Create the admin' }).click()
}

test.describe.serial('fresh install: the wizard', () => {
  let backend: Backend
  test.beforeAll(async () => {
    // No player anywhere: the wizard's both steps.
    backend = await startBackend()
  })
  test.afterAll(() => backend.stop())

  test('create the admin (the code filled in on this machine)', async ({ page }) => {
    await page.goto(`${backend.url}/admin`)
    await expect(page.getByText('Step 1 of 3')).toBeVisible()
    await expect(page.getByText('Jukelight filled in the setup code')).toBeVisible()
    await expectNoSidewaysScroll(page)
    await screenshot(page, 'create-admin')
  })

  test('choose the player: none found, a typed address that nothing answers', async ({ page }) => {
    await createAdmin(page, backend)
    await expect(page.getByText('Step 2 of 3')).toBeVisible()
    // The search listens for 5 seconds; a test network has no player.
    await expect(page.getByText('No player found on the network')).toBeVisible({ timeout: 15_000 })
    await screenshot(page, 'player-step')
    // A local port nothing listens on: refused at once.
    await page.getByLabel('Address').fill('127.0.0.1')
    await page.getByLabel('Port').fill('9')
    await page.getByRole('button', { name: 'Test' }).click()
    await expect(page.getByRole('alert')).toHaveText('No player answers at 127.0.0.1.')
    await expectNoSidewaysScroll(page)
    await screenshot(page, 'player-no-answer')
  })
})

test.describe.serial('settings', () => {
  let backend: Backend
  test.beforeAll(async () => {
    // A fake player counts as set: after the admin, the settings.
    backend = await startBackend({
      JUKELIGHT_DEVICE: 'fake:playing-with-queue',
      SPEAKER_NAMES: '{"Example Portable Speaker": "Kitchen"}',
      PLAYER_OUTPUT_NAME: 'Example Speaker',
    })
  })
  test.afterAll(() => backend.stop())

  test('the settings page', async ({ page }) => {
    await createAdmin(page, backend)
    await expect(page.getByRole('heading', { name: 'Settings' })).toBeVisible()
    await expect(page.getByLabel('Grace period')).toHaveValue('10')
    await expect(page.getByLabel('Your name')).toHaveValue('Kitchen')
    await expect(page.getByText('Jukelight runs with a fake player')).toBeVisible()
    await expectNoSidewaysScroll(page)
    await screenshot(page, 'settings')
  })

  test('a refused value, then a saved one', async ({ page }) => {
    await page.goto(`${backend.url}/admin`)
    await page.getByLabel('Username').fill('admin')
    await page.getByLabel('Password').fill(PASSWORD)
    await page.getByRole('button', { name: 'Log in' }).click()
    const grace = page.getByLabel('Grace period')
    await grace.fill('2000')
    await page.getByRole('button', { name: 'Save' }).click()
    await expect(page.getByText('expected whole minutes from 0 to 1440')).toBeVisible()
    await screenshot(page, 'settings-refused')
    await grace.fill('5')
    await page.getByRole('button', { name: 'Save' }).click()
    await expect(page.getByText('Saved.')).toBeVisible()
  })
})
