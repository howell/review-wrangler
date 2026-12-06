// Run before every test file. The page opens a WebSocket for the server's
// events, and a test has no server: it gets a socket that goes nowhere, and
// drives it when events are what it is about.
import { afterEach, vi } from 'vitest'
import { FakeSocket } from './socket.ts'

vi.stubGlobal('WebSocket', FakeSocket)

afterEach(() => {
  FakeSocket.asked = []
})
