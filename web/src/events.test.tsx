// Server events: what the page reads off the socket, how it keeps the socket
// open, and what it asks for again when told something changed.
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { act, cleanup, render, screen, waitFor } from '@testing-library/react'
import { afterEach, expect, test, vi } from 'vitest'
import { App } from './App.tsx'
import { EVENT_NAMES, RETRY_AFTER, eventsAddress, listen, readEvent, staleAfter, staleOnOpen } from './events.ts'
import type { BrainStatus, Comments, EventName } from './protocol/generated.ts'
import { call } from './rpc.ts'
import { diff, written } from './testing/sample.ts'
import { FakeSocket } from './testing/socket.ts'

vi.mock('./rpc.ts', async (original) => ({ ...(await original<typeof import('./rpc.ts')>()), call: vi.fn() }))
vi.mock('@pierre/diffs/react', () => ({ FileDiff: () => <pre data-testid="diff" /> }))

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.mocked(call).mockReset()
})

const sent = (method: string, more: object = {}) => JSON.stringify({ jsonrpc: '2.0', method, ...more })

test('an event is read from a JSON-RPC notification, and anything else is not one', () => {
  for (const name of EVENT_NAMES) expect(readEvent(sent(name))).toBe(name)
  // A later version may add params. They are ignored.
  expect(readEvent(sent('map.updated', { params: { change: 'x' } }))).toBe('map.updated')
  for (const other of [
    sent('job.progress'),
    sent('toString'),
    sent('__proto__'),
    JSON.stringify({ jsonrpc: '1.0', method: 'map.updated' }),
    JSON.stringify({ method: 'map.updated' }),
    JSON.stringify(['map.updated']),
    JSON.stringify('map.updated'),
    'null',
    'map.updated',
    '',
    '{',
  ]) {
    expect(readEvent(other), other).toBeUndefined()
  }
  // Only text is read.
  expect(readEvent(new ArrayBuffer(4))).toBeUndefined()
  expect(readEvent({ jsonrpc: '2.0', method: 'map.updated' })).toBeUndefined()
})

test('each event makes its own queries out of date, and a new map makes all of them', () => {
  expect(staleAfter('map.updated')).toEqual(['subject.hunks', 'map.get', 'brain.status', 'comments.list'])
  expect(staleAfter('brain.updated')).toEqual(['brain.status'])
  expect(staleAfter('comments.updated')).toEqual(['comments.list'])
  // The first time the socket opens the diff is left alone. After a loss, nothing is.
  expect(staleOnOpen(false)).toEqual(['map.get', 'brain.status', 'comments.list'])
  expect(staleOnOpen(true)).toEqual(['subject.hunks', 'map.get', 'brain.status', 'comments.list'])
})

test('the socket is on the page’s own host', () => {
  expect(eventsAddress({ protocol: 'http:', host: '127.0.0.1:4100' })).toBe('ws://127.0.0.1:4100/events')
  expect(eventsAddress({ protocol: 'https:', host: 'localhost:8443' })).toBe('wss://localhost:8443/events')
})

/** A listener that writes down what it is told. */
function listening() {
  const told: string[] = []
  const stop = listen(
    {
      onOpen: (again) => told.push(again ? 'open again' : 'open'),
      onEvent: (event) => told.push(event),
      onLost: () => told.push('lost'),
    },
    'ws://rw.test/events',
  )
  return { told, stop }
}

test('a listener hears what the server says, and nothing the page does not know', () => {
  const { told, stop } = listening()
  const socket = FakeSocket.newest
  expect(socket.url).toBe('ws://rw.test/events')
  expect(told).toEqual([])
  socket.accept()
  socket.say(sent('map.updated'))
  socket.say(sent('job.progress'))
  socket.say('not JSON')
  socket.say(sent('comments.updated'))
  expect(told).toEqual(['open', 'map.updated', 'comments.updated'])
  stop()
  expect(socket.closed).toBe(true)
  // Stopping is not losing: nothing more is told, and nothing is tried again.
  expect(told).toEqual(['open', 'map.updated', 'comments.updated'])
})

test('a lost socket is opened again, after a wait that grows and then starts over', () => {
  vi.useFakeTimers()
  const { told, stop } = listening()
  FakeSocket.newest.accept()
  FakeSocket.newest.drop()
  expect(told).toEqual(['open', 'lost'])
  expect(FakeSocket.asked).toHaveLength(1)

  // Each try that fails waits longer than the last, up to the longest.
  for (const [index, wait] of [...RETRY_AFTER, RETRY_AFTER.at(-1)!].entries()) {
    vi.advanceTimersByTime(wait - 1)
    expect(FakeSocket.asked, `before try ${index + 1}`).toHaveLength(index + 1)
    vi.advanceTimersByTime(1)
    expect(FakeSocket.asked, `try ${index + 1}`).toHaveLength(index + 2)
    FakeSocket.newest.drop()
  }
  expect(told.filter((each) => each === 'lost')).toHaveLength(RETRY_AFTER.length + 2)

  // It comes back: the page is told it is open again, and the wait starts over.
  vi.advanceTimersByTime(RETRY_AFTER.at(-1)!)
  const back = FakeSocket.newest
  back.accept()
  expect(told.at(-1)).toBe('open again')
  back.say(sent('brain.updated'))
  expect(told.at(-1)).toBe('brain.updated')
  back.drop()
  const before = FakeSocket.asked.length
  vi.advanceTimersByTime(RETRY_AFTER[0])
  expect(FakeSocket.asked).toHaveLength(before + 1)

  // Stopped while waiting: no more tries.
  FakeSocket.newest.drop()
  stop()
  vi.advanceTimersByTime(RETRY_AFTER.at(-1)! * 2)
  expect(FakeSocket.asked).toHaveLength(before + 1)
})

test('a socket the page has given up on is not listened to', () => {
  vi.useFakeTimers()
  const { told, stop } = listening()
  const first = FakeSocket.newest
  first.accept()
  first.drop()
  vi.advanceTimersByTime(RETRY_AFTER[0])
  const second = FakeSocket.newest
  second.accept()
  first.say(sent('map.updated'))
  expect(told).toEqual(['open', 'lost', 'open again'])
  stop()
  second.say(sent('map.updated'))
  expect(told).toEqual(['open', 'lost', 'open again'])
})

// --- In the page --------------------------------------------------------------

const brain: BrainStatus = {
  subject: diff.subject,
  reviewer: 'Ada',
  hunks: diff.files.flatMap((file) => file.hunks.map((hunk) => ({ id: hunk.id, total: 3, accepted: 0 }))),
  accepted: 0,
  total: 15,
  unmatched: 0,
}
const comments: Comments = { subject: diff.subject, comments: [] }

/** Shows the page over a written map, and counts what it asks the server for. */
async function show() {
  vi.mocked(call).mockImplementation((method: string) =>
    Promise.resolve(
      method === 'map.get' ? written : method === 'brain.status' ? brain : method === 'comments.list' ? comments : diff,
    ),
  )
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  render(
    <QueryClientProvider client={client}>
      <App />
    </QueryClientProvider>,
  )
  await screen.findByText(/^Accepted at source:/)
  await settled()
}

/** How many times each method has been called. */
function asked(): Record<string, number> {
  const counts: Record<string, number> = {}
  for (const [method] of vi.mocked(call).mock.calls) counts[method] = (counts[method] ?? 0) + 1
  return counts
}

/** Waits until the page has nothing more to ask. */
async function settled() {
  let before = -1
  await waitFor(() => {
    const now = vi.mocked(call).mock.calls.length
    const same = now === before
    before = now
    expect(same).toBe(true)
  })
}

async function says(event: EventName) {
  act(() => FakeSocket.newest.say(sent(event)))
  await settled()
}

test('the page asks again for what an event makes out of date, and for nothing else', async () => {
  await show()
  expect(FakeSocket.newest.url).toBe(`ws://${window.location.host}/events`)
  expect(asked()).toEqual({ 'subject.hunks': 1, 'map.get': 1, 'brain.status': 1, 'comments.list': 1 })

  // The socket opens a moment after the first answers: all but the diff are asked for again.
  act(() => FakeSocket.newest.accept())
  await settled()
  expect(asked()).toEqual({ 'subject.hunks': 1, 'map.get': 2, 'brain.status': 2, 'comments.list': 2 })

  await says('brain.updated')
  expect(asked()).toEqual({ 'subject.hunks': 1, 'map.get': 2, 'brain.status': 3, 'comments.list': 2 })
  await says('comments.updated')
  expect(asked()).toEqual({ 'subject.hunks': 1, 'map.get': 2, 'brain.status': 3, 'comments.list': 3 })
  await says('map.updated')
  expect(asked()).toEqual({ 'subject.hunks': 2, 'map.get': 3, 'brain.status': 4, 'comments.list': 4 })

  // What is not an event changes nothing.
  act(() => FakeSocket.newest.say(sent('job.progress')))
  await settled()
  expect(asked()).toEqual({ 'subject.hunks': 2, 'map.get': 3, 'brain.status': 4, 'comments.list': 4 })
})

test('the page shows what an event brought', async () => {
  await show()
  act(() => FakeSocket.newest.accept())
  await settled()
  expect(screen.getByText('Accepted at source: 0 of 15')).toBeDefined()

  // Lines are accepted somewhere else, such as with `rw brain accept` in a terminal.
  const after: BrainStatus = { ...brain, accepted: 6 }
  vi.mocked(call).mockImplementation((method: string) =>
    Promise.resolve(
      method === 'map.get' ? written : method === 'brain.status' ? after : method === 'comments.list' ? comments : diff,
    ),
  )
  act(() => FakeSocket.newest.say(sent('brain.updated')))
  expect(await screen.findByText('Accepted at source: 6 of 15')).toBeDefined()
})

test('the page says when it is not connected, and catches up when it is again', async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true })
  await show()
  const notice = () => screen.queryByText(/^Not connected to rw\./)
  // Not said while the socket is first being opened.
  expect(notice()).toBeNull()
  act(() => FakeSocket.newest.accept())
  await settled()
  expect(notice()).toBeNull()

  act(() => FakeSocket.newest.drop())
  expect(notice()?.getAttribute('role')).toBe('status')
  const before = asked()

  // The next try is accepted. Whatever changed in between is not known, so everything is asked for again.
  act(() => vi.advanceTimersByTime(RETRY_AFTER[0]))
  expect(FakeSocket.asked).toHaveLength(2)
  expect(notice()).not.toBeNull()
  act(() => FakeSocket.newest.accept())
  expect(notice()).toBeNull()
  await settled()
  expect(asked()).toEqual({
    'subject.hunks': before['subject.hunks']! + 1,
    'map.get': before['map.get']! + 1,
    'brain.status': before['brain.status']! + 1,
    'comments.list': before['comments.list']! + 1,
  })
})

test('a page that is closed stops listening', async () => {
  await show()
  const socket = FakeSocket.newest
  expect(socket.closed).toBe(false)
  cleanup()
  expect(socket.closed).toBe(true)
})
