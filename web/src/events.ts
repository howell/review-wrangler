// Server events: the page is told when what it shows has changed (D-08;
// Specifications → Local protocol).
//
// The server sends JSON-RPC notifications over a WebSocket at /events. An
// event names what changed and carries nothing else: the page asks again
// through /rpc, so everything it shows comes by one checked path.
import type { EventName } from './protocol/generated.ts'

/** The events this page knows. */
export const EVENT_NAMES: readonly EventName[] = ['map.updated', 'brain.updated', 'comments.updated']

/** The event a message holds, or undefined when it is not one this page knows. */
export function readEvent(data: unknown): EventName | undefined {
  if (typeof data !== 'string') return undefined
  let parsed: unknown
  try {
    parsed = JSON.parse(data)
  } catch {
    return undefined
  }
  if (typeof parsed !== 'object' || parsed === null) return undefined
  const { jsonrpc, method } = parsed as { jsonrpc?: unknown; method?: unknown }
  if (jsonrpc !== '2.0') return undefined
  return EVENT_NAMES.find((name) => name === method)
}

/** Every query the page keeps, by the method it calls. */
const EVERYTHING = ['subject.hunks', 'map.get', 'brain.status', 'comments.list'] as const

/** The queries an event makes out of date. */
export function staleAfter(event: EventName): readonly string[] {
  switch (event) {
    // A new map often comes with new commits, and decides where comments are
    // placed, so everything is asked for again.
    case 'map.updated':
      return EVERYTHING
    case 'brain.updated':
      return ['brain.status']
    case 'comments.updated':
      return ['comments.list']
  }
}

/**
 * The queries to ask again when the socket opens. The server tells a socket
 * what changes after it opened, so whatever changed before is not known.
 * The first time, that is the moment between the page's first answers and
 * the socket, and the diff is left alone: no event is about the diff. After
 * a loss it may be a long time, and everything is asked for again.
 */
export function staleOnOpen(again: boolean): readonly string[] {
  return again ? EVERYTHING : EVERYTHING.filter((method) => method !== 'subject.hunks')
}

/** What a listener is told. */
export interface Listening {
  /** The socket opened: for the first time, or again after it was lost. */
  onOpen(again: boolean): void
  onEvent(event: EventName): void
  /** The socket was lost, or could not be opened. It is tried again. */
  onLost(): void
}

/** How long to wait before each new try, in milliseconds. The last repeats. */
export const RETRY_AFTER = [1_000, 2_000, 5_000, 10_000, 30_000] as const

/** Where the server's socket is, for the page's own address. */
export function eventsAddress(location: Pick<Location, 'protocol' | 'host'> = window.location): string {
  return `${location.protocol === 'https:' ? 'wss' : 'ws'}://${location.host}/events`
}

/**
 * Listens for the server's events until the returned function is called.
 * A socket that is lost is opened again, after a wait that grows.
 */
export function listen(handlers: Listening, address: string = eventsAddress()): () => void {
  let stopped = false
  let socket: WebSocket | undefined
  let timer: ReturnType<typeof setTimeout> | undefined
  let failures = 0
  let openedBefore = false

  const lost = () => {
    if (stopped) return
    socket = undefined
    handlers.onLost()
    const wait = RETRY_AFTER[Math.min(failures, RETRY_AFTER.length - 1)]
    failures += 1
    timer = setTimeout(open, wait)
  }

  const open = () => {
    if (stopped) return
    let current: WebSocket
    try {
      current = new WebSocket(address)
    } catch {
      // A browser that will not open the socket at all says so here.
      lost()
      return
    }
    socket = current
    current.onopen = () => {
      if (stopped || socket !== current) return
      failures = 0
      handlers.onOpen(openedBefore)
      openedBefore = true
    }
    current.onmessage = (message: MessageEvent<unknown>) => {
      if (stopped || socket !== current) return
      const event = readEvent(message.data)
      if (event) handlers.onEvent(event)
    }
    // A socket that fails to open closes too, so this is every way of losing it.
    current.onclose = () => {
      if (socket === current) lost()
    }
  }

  open()
  return () => {
    stopped = true
    clearTimeout(timer)
    socket?.close()
  }
}
