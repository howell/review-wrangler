import react from '@vitejs/plugin-react'
import { defineConfig } from 'vitest/config'

// For work on the page itself: start `rw serve --port 4100`, then run
//   RW_DEV_SERVER=http://127.0.0.1:4100 pnpm dev
// and open rw's sign-in link with its address replaced by this dev server's.
// The proxy presents itself to rw as rw's own origin, which rw's guard requires.
const rw = process.env.RW_DEV_SERVER
const toRw = rw ? { target: rw, changeOrigin: true, headers: { origin: rw } } : undefined

// The build output in dist/app/ is embedded in the rw binary by crates/rw-server (D-07).
export default defineConfig({
  plugins: [react()],
  build: {
    outDir: 'dist/app',
    emptyOutDir: true,
    // The syntax highlighter's grammars are large and loaded only when a file needs them.
    chunkSizeWarningLimit: 1500,
  },
  server: toRw ? { proxy: { '/rpc': toRw, '/auth': toRw, '/events': { ...toRw, ws: true } } } : undefined,
  test: {
    environment: 'jsdom',
    include: ['src/**/*.test.{ts,tsx}'],
    setupFiles: ['src/testing/setup.ts'],
  },
})
