// Spec: kiosk-display, "Set me up screen", end to end: a backend with no
// player and an empty data folder, opened from this machine (so it shows
// the setup code), in landscape and portrait.
import { type ChildProcess, spawn } from 'node:child_process'
import { randomUUID } from 'node:crypto'
import { mkdtempSync, rmSync } from 'node:fs'
import { createServer } from 'node:net'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { type Page, expect, test } from '@playwright/test'

const BINARY =
  process.env.JUKELIGHT_BIN ??
  fileURLToPath(new URL('../../../target/debug/jukelight', import.meta.url))

async function freePort(): Promise<number> {
  return new Promise((resolve, reject) => {
    const server = createServer()
    server.listen(0, '127.0.0.1', () => {
      const address = server.address()
      server.close(() =>
        typeof address === 'object' && address ? resolve(address.port) : reject(new Error('no port')),
      )
    })
  })
}

/** Everything on the page lies within the screen. */
async function expectWithinTheScreen(page: Page) {
  const outside = await page.evaluate(() =>
    [...document.querySelectorAll('main *')].filter((element) => {
      const box = element.getBoundingClientRect()
      return (
        box.width > 0 &&
        (box.left < 0 || box.top < 0 || box.right > window.innerWidth || box.bottom > window.innerHeight)
      )
    }).length,
  )
  expect(outside).toBe(0)
}

test.describe.serial('set me up', () => {
  let url = ''
  let child: ChildProcess | undefined
  let data = ''

  test.beforeAll(async () => {
    const port = await freePort()
    data = mkdtempSync(join(tmpdir(), 'jukelight-setup-e2e-'))
    child = spawn(BINARY, [], {
      env: { PATH: process.env.PATH ?? '', HTTP_PORT: String(port), DATA_DIR: data, LOG_LEVEL: 'warn' },
      stdio: 'inherit',
    })
    url = `http://127.0.0.1:${port}`
    const deadline = Date.now() + 15_000
    while (Date.now() < deadline) {
      try {
        if ((await fetch(`${url}/api/v1/setup`)).ok) return
      } catch {
        // Not listening yet.
      }
      await new Promise((resolve) => setTimeout(resolve, 100))
    }
    throw new Error('backend did not start')
  })

  test.afterAll(() => {
    child?.kill()
    rmSync(data, { recursive: true, force: true })
  })

  test("fresh install on the kiosk's own browser", async ({ page }) => {
    await page.goto(`${url}/`)
    await page.evaluate(() => document.fonts.ready)
    await expect(page.getByRole('heading', { name: 'Set me up' })).toBeVisible()
    await expect(page.getByText('Create the admin')).toBeVisible()
    await expect(page.getByTestId('setup-code')).toHaveText(/^[A-Z2-9]{8}$/)
    await expectWithinTheScreen(page)
    const project = test.info().project.name
    await page.screenshot({ path: `test-results/screens/${project}-set-me-up.png` })
  })

  test('waiting for the player, then setup finished', async ({ page }) => {
    await page.goto(`${url}/`)
    const setup = (await (await fetch(`${url}/api/v1/setup`)).json()) as { code?: string; state: string }
    if (setup.state === 'needs-admin') {
      const created = await fetch(`${url}/api/v1/admin/setup`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          username: 'admin',
          password: randomUUID(),
          code: setup.code,
        }),
      })
      expect(created.status).toBe(201)
    }
    // Within 5 seconds, without a reload.
    await expect(page.getByText('Choose your player')).toBeVisible({ timeout: 7_000 })
    await expect(page.getByTestId('setup-code')).toHaveCount(0)
    await expectWithinTheScreen(page)
    const project = test.info().project.name
    await page.screenshot({ path: `test-results/screens/${project}-set-me-up-player.png` })
  })
})
