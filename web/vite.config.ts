import react from '@vitejs/plugin-react'
import { defineConfig } from 'vitest/config'

// The build output in dist/ is embedded in the rw binary by crates/rw-server (D-07).
export default defineConfig({
  plugins: [react()],
  test: {
    environment: 'jsdom',
    include: ['src/**/*.test.{ts,tsx}'],
  },
})
