import react from '@vitejs/plugin-react'
import { defineConfig } from 'vitest/config'

// The build output in dist/app/ is embedded in the rw binary by crates/rw-server (D-07).
export default defineConfig({
  plugins: [react()],
  build: {
    outDir: 'dist/app',
    emptyOutDir: true,
  },
  test: {
    environment: 'jsdom',
    include: ['src/**/*.test.{ts,tsx}'],
  },
})
