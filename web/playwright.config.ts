import { defineConfig } from '@playwright/test'

// End-to-end tests drive the real `rw` binary and the page it serves
// (Testing RW itself → Harnesses → "One corpus, every surface").
//
// Build first: `mise run e2e` builds the web app and a debug `rw` that embeds
// it, then runs these. Set RW_E2E_CHANNEL=chrome to use an installed Chrome
// instead of Playwright's own Chromium (`pnpm exec playwright install chromium`).
export default defineConfig({
  testDir: 'e2e',
  testMatch: /.*\.spec\.ts/,
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  retries: 0,
  reporter: process.env.CI ? [['list'], ['github']] : [['list']],
  timeout: 60_000,
  use: {
    browserName: 'chromium',
    channel: process.env.RW_E2E_CHANNEL || undefined,
    // Tall, so that the renderer draws every row of the corpus's files.
    viewport: { width: 1400, height: 3000 },
  },
})
