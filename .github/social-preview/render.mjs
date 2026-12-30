// Renders Jukelight's social preview (social-preview.png, 1280 × 640 px):
// a screenshot of the real kiosk playing the Open Goldberg Variations, set
// in card.html. Needs the backend built (`npm run build` in web/kiosk, then
// `cargo build`) and the kiosk's dependencies installed (`npm ci`).
//
// Usage, from the repository's root: node .github/social-preview/render.mjs
import { spawn } from 'node:child_process'
import { createServer } from 'node:net'
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const here = dirname(fileURLToPath(import.meta.url))
const root = join(here, '..', '..')
const kiosk = join(root, 'web', 'kiosk')
const { chromium } = createRequire(join(kiosk, 'package.json'))('playwright')

const PORT = 18_990
const base = `http://127.0.0.1:${PORT}`

// The album: J. S. Bach, Goldberg Variations, BWV 988, played by Kimiko
// Ishizaka (Open Goldberg Variations, 2012; CC0). Titles from MusicBrainz.
const work = 'Johann Sebastian Bach: Goldberg Variations, BWV 988: '
const performer = ['Kimiko Ishizaka']
const upNext = [
  'Variatio 1 a 1 Clav.',
  'Variatio 2 a 1 Clav.',
  'Variatio 3 a 1 Clav. Canone all Unisuono',
  'Variatio 4 a 1 Clav.',
  'Variatio 5 a 1 ovvero 2 Clav.',
]

/** Fails if something already listens on the port: it isn't our backend. */
async function assertPortFree() {
  await new Promise((resolve, reject) => {
    const server = createServer()
    server.once('error', () => reject(new Error(`port ${PORT} is in use; stop what listens there`)))
    server.listen(PORT, '0.0.0.0', () => server.close(resolve))
  })
}

async function waitForBackend(backend) {
  const deadline = Date.now() + 15_000
  while (Date.now() < deadline) {
    if (backend.exitCode !== null) throw new Error(`the backend stopped (exit code ${backend.exitCode})`)
    try {
      const response = await fetch(`${base}/api/v1/player`)
      // Ready once the fake player is online and playing.
      if (response.ok) {
        const player = await response.json()
        if (player.online && player.state === 'playing') return player
      }
    } catch {
      // Not listening yet.
    }
    await new Promise((resolve) => setTimeout(resolve, 100))
  }
  throw new Error('the fake player did not start playing')
}

await assertPortFree()
const workDir = mkdtempSync(join(tmpdir(), 'jukelight-social-preview-'))
// The backend's settings database, removed with the rest of the folder.
const dataDir = join(workDir, 'data')
mkdirSync(dataDir)
// The backend listens on all interfaces, as it always does, for the few
// seconds the rendering takes. The fake "classical" scenario of the e2e tests: example player and
// speakers; the album replaces its track, queue and art below.
const backend = spawn(join(root, 'target', 'debug', 'jukelight'), [], {
  env: {
    ...process.env,
    JUKELIGHT_DEVICE: 'fake:classical',
    PLAYER_OUTPUT_NAME: 'Example Speaker',
    HTTP_PORT: String(PORT),
    LOG_LEVEL: 'warn',
    BRAND_ASSETS_DIR: workDir,
    DATA_DIR: dataDir,
  },
  stdio: 'inherit',
})
let browser
try {
  browser = await chromium.launch()
  const player = await waitForBackend(backend)
  player.track = { title: `${work}Aria`, artists: performer, album: 'Open Goldberg Variations' }
  player.position = { elapsed: 100, duration: 299, observedAt: Date.now() }
  player.queue = upNext.map((title) => ({ title: work + title, artists: performer, artUrl: player.artUrl }))
  const body = JSON.stringify(player)
  const cover = readFileSync(join(here, 'open-goldberg-variations.jpg'))

  // 1. The kiosk, at 1920 × 1080.
  const page = await browser.newPage({ viewport: { width: 1920, height: 1080 }, reducedMotion: 'reduce' })
  // An event stream that stays open and sends nothing: the snapshot above
  // stays, and the kiosk shows no "Reconnecting" badge.
  await page.addInitScript(() => {
    window.EventSource = class extends EventTarget {
      readyState = 1
      constructor() {
        super()
        setTimeout(() => {
          const open = new Event('open')
          this.onopen?.(open)
          this.dispatchEvent(open)
        })
      }
      close() {}
    }
  })
  await page.route('**/api/v1/player', (route) => route.fulfill({ contentType: 'application/json', body }))
  // The backdrop, as the backend makes it: small and blurred; the kiosk
  // only stretches it.
  const backdrop = Buffer.from(
    await page.evaluate(async (src) => {
      const image = new Image()
      image.src = src
      await image.decode()
      const canvas = document.createElement('canvas')
      canvas.width = canvas.height = 128
      const context = canvas.getContext('2d')
      context.filter = 'blur(6px)'
      context.drawImage(image, -16, -16, 160, 160)
      return canvas.toDataURL('image/jpeg', 0.9).split(',')[1]
    }, `data:image/jpeg;base64,${cover.toString('base64')}`),
    'base64',
  )
  await page.route('**/api/v1/art/**', (route) =>
    route.fulfill({
      contentType: 'image/jpeg',
      body: route.request().url().includes('size=backdrop') ? backdrop : cover,
    }),
  )
  await page.goto(`${base}/`)
  await page.waitForTimeout(3000)
  await page.screenshot({ path: join(workDir, 'kiosk.png') })

  // 2. The card.
  const icon = readFileSync(join(kiosk, 'public', 'favicon.svg'), 'utf8')
    .replace(/@media \(prefers-color-scheme: light\) \{[\s\S]*?\n {4}\}\n/, '')
    .replace('width="64" height="64"', 'width="72" height="72"')
  writeFileSync(
    join(workDir, 'card.html'),
    readFileSync(join(here, 'card.html'), 'utf8').replace('<!-- ICON -->', icon),
  )
  copyFileSync(
    join(kiosk, 'node_modules', '@fontsource-variable', 'figtree', 'files', 'figtree-latin-wght-normal.woff2'),
    join(workDir, 'figtree.woff2'),
  )
  const card = await browser.newPage({ viewport: { width: 1280, height: 640 } })
  await card.goto(`file://${join(workDir, 'card.html')}`)
  await card.evaluate(() => document.fonts.ready)
  await card.screenshot({ path: join(here, 'social-preview.png') })
  console.log(`wrote ${join(here, 'social-preview.png')}`)
} finally {
  try {
    await browser?.close()
  } finally {
    backend.kill()
    rmSync(workDir, { recursive: true, force: true })
  }
}
