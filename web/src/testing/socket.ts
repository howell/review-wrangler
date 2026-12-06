// A WebSocket that goes nowhere. A test says when the server accepts it,
// says something on it, or drops it.
export class FakeSocket {
  /** Every socket the page has asked for, oldest first. */
  static asked: FakeSocket[] = []

  /** The newest socket the page asked for. */
  static get newest(): FakeSocket {
    const socket = FakeSocket.asked.at(-1)
    if (!socket) throw new Error('the page has asked for no socket')
    return socket
  }

  readonly url: string
  onopen: (() => void) | null = null
  onmessage: ((message: { data: unknown }) => void) | null = null
  onclose: (() => void) | null = null
  closed = false

  constructor(url: string | URL) {
    this.url = String(url)
    FakeSocket.asked.push(this)
  }

  /** What the page calls when it is done with the socket. */
  close(): void {
    this.drop()
  }

  /** The server accepts the socket. */
  accept(): void {
    this.onopen?.()
  }

  /** The server says something. */
  say(data: unknown): void {
    this.onmessage?.({ data })
  }

  /** The socket is lost, or was never accepted. */
  drop(): void {
    if (this.closed) return
    this.closed = true
    this.onclose?.()
  }
}
