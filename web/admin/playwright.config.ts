import { defineConfig } from '@playwright/test'

/**
 * Screenshots of the admin app against the real backend binary, on a
 * desktop and a phone. Each group of tests starts its own backend with a
 * fresh data folder: the admin can be created only once per folder.
 *
 * Build first: `npm run build` here and in web/kiosk, then `cargo build`.
 */
export default defineConfig({
  testDir: './e2e',
  reporter: [['list']],
  use: {
    reducedMotion: 'reduce',
  },
  projects: [
    { name: 'desktop', use: { viewport: { width: 1280, height: 900 } } },
    { name: 'phone', use: { viewport: { width: 390, height: 844 }, deviceScaleFactor: 2 } },
  ],
})
