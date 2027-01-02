import { randomUUID } from 'node:crypto'
import { type Page, expect, test } from '@playwright/test'
import { type Backend, startBackend } from './backend.ts'
import { type Fake, MA_PASSWORD, startFakeMusicAssistant, startFakePlayer } from './fakes.ts'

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

async function logIn(page: Page, backend: Backend) {
  await page.goto(`${backend.url}/admin`)
  await page.getByLabel('Username').fill('admin')
  await page.getByLabel('Password').fill(PASSWORD)
  await page.getByRole('button', { name: 'Log in' }).click()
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

  test('choose the player: the search ends, a typed address that nothing answers', async ({ page }) => {
    await createAdmin(page, backend)
    await expect(page.getByText('Step 2 of 3')).toBeVisible()
    // The search listens for 5 seconds. A test network has no player, but a
    // home network may: either way, the search ends.
    await expect(
      page.getByText('No player found on the network').or(page.getByText('Players on your network')),
    ).toBeVisible({ timeout: 15_000 })
    await screenshot(page, 'player-step')
    // A local port nothing listens on: refused at once.
    await page.getByLabel('Address').fill('127.0.0.1')
    await page.getByLabel('Port').fill('9')
    await page.getByRole('button', { name: 'Test' }).click()
    await expect(page.getByRole('alert')).toHaveText('No player answers at 127.0.0.1.')
    await expectNoSidewaysScroll(page)
    await screenshot(page, 'player-no-answer')
  })

  test('a player that answers, then the optional Music Assistant step, skipped', async ({ page }) => {
    const player = await startFakePlayer()
    try {
      await logIn(page, backend)
      await page.getByLabel('Address').fill(player.host)
      await page.getByLabel('Port').fill(String(player.port))
      await page.getByRole('button', { name: 'Test' }).click()
      await page.getByRole('button', { name: 'Use this player' }).click()
      await expect(page.getByText('Step 3 of 3')).toBeVisible()
      await expect(page.getByRole('heading', { name: 'Connect Music Assistant' })).toBeVisible()
      // The search ends, with or without a Music Assistant on the network.
      await expect(
        page
          .getByText('No Music Assistant found on the network')
          .or(page.getByText('Music Assistant on your network')),
      ).toBeVisible({ timeout: 15_000 })
      await expectNoSidewaysScroll(page)
      await screenshot(page, 'music-assistant-step')
      await page.getByRole('button', { name: 'Skip' }).click()
      await expect(page.getByRole('heading', { name: 'Jukelight is set up' })).toBeVisible()
    } finally {
      await player.stop()
    }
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
    await page.getByRole('button', { name: 'Save', exact: true }).click()
    await expect(page.getByText('expected whole minutes from 0 to 1440')).toBeVisible()
    await screenshot(page, 'settings-refused')
    await grace.fill('5')
    await page.getByRole('button', { name: 'Save', exact: true }).click()
    await expect(page.getByText('Saved.')).toBeVisible()
  })

  test('connect Music Assistant by login, then disconnect', async ({ page }) => {
    const musicAssistant: Fake = await startFakeMusicAssistant()
    try {
      await logIn(page, backend)
      const section = page.locator('section', {
        has: page.getByRole('heading', { name: 'Music Assistant' }),
      })
      await expect(section.getByText("Music Assistant isn't connected.")).toBeVisible()
      await section.getByRole('button', { name: 'Connect Music Assistant' }).click()
      await section.getByLabel('Music Assistant address').fill(musicAssistant.url)
      await section.getByLabel('Music Assistant username').fill('jukelight')
      await section.getByLabel('Music Assistant password').fill('wrong-password')
      await section.getByRole('button', { name: 'Connect', exact: true }).click()
      await expect(section.getByText('Music Assistant refused the username or password.')).toBeVisible()
      await expect(section.getByLabel('Music Assistant password')).toHaveValue('')
      await screenshot(page, 'music-assistant-refused')

      await section.getByLabel('Music Assistant password').fill(MA_PASSWORD)
      await section.getByRole('button', { name: 'Connect', exact: true }).click()
      await expect(section.getByText('Token set')).toBeVisible()
      await expect(section.getByText(musicAssistant.url)).toBeVisible()
      await expectNoSidewaysScroll(page)
      await screenshot(page, 'music-assistant-connected')

      await section.getByRole('button', { name: 'Disconnect' }).click()
      await expect(section.getByText("Music Assistant isn't connected.")).toBeVisible()
    } finally {
      await musicAssistant.stop()
    }
  })

  test('the smart plug and the display agent', async ({ page }) => {
    await logIn(page, backend)
    const plug = page.locator('section', { has: page.getByRole('heading', { name: 'Smart plug' }) })
    await expect(plug.getByText('No plug is set.')).toBeVisible()
    // Jukelight tests a plug on port 80; nothing listens there on a test
    // machine, so the test finds nothing.
    await plug.getByLabel('Plug address').fill('127.0.0.1')
    await plug.getByRole('button', { name: 'Test' }).click()
    await expect(plug.getByText('Nothing answers at 127.0.0.1.')).toBeVisible()
    await plug.getByLabel('Plug password').fill('example-plug-password')
    await plug.getByRole('button', { name: 'Save the plug' }).click()
    await expect(plug.getByText('Password set')).toBeVisible()
    await expect(plug.getByLabel('Plug password')).toHaveValue('')

    const agent = page.locator('section', { has: page.getByRole('heading', { name: 'Display agent' }) })
    await agent.getByRole('button', { name: 'Create a token' }).click()
    const line = agent.getByLabel('The line for the host')
    await expect(line).toHaveValue(/^JUKELIGHT_AGENT_TOKEN=[0-9a-f]{64}$/)
    await expectNoSidewaysScroll(page)
    await screenshot(page, 'plug-and-agent')

    // The agent endpoint gives the plug only with that token.
    const token = (await line.inputValue()).split('=')[1]
    const answer = await fetch(`${backend.url.replace('127.0.0.1', 'localhost')}/api/v1/agent/plug`, {
      headers: { Authorization: `Bearer ${token}` },
    })
    expect(answer.status).toBe(200)
    expect(await answer.text()).toMatch(/^kind shelly\naddress 127\.0\.0\.1\npassword-base64 /)

    await page.reload()
    await expect(agent.getByText(/An agent token exists, created/)).toBeVisible()
    await expect(agent.getByLabel('The line for the host')).toHaveCount(0)
  })
})
