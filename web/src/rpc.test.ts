import { afterEach, expect, test, vi } from 'vitest'
import { HttpFailure, RpcFailure, call } from './rpc.ts'

afterEach(() => vi.unstubAllGlobals())

function respondWith(status: number, body: string) {
  const fetch = vi.fn(async (_url: string, _init?: RequestInit) => new Response(body, { status }))
  vi.stubGlobal('fetch', fetch)
  return fetch
}

test('posts a JSON-RPC request to the server the page came from', async () => {
  const subject = { kind: 'worktree' }
  const fetch = respondWith(200, JSON.stringify({ jsonrpc: '2.0', id: 1, result: subject }))

  await expect(call('subject.resolve', { base: 'main' })).resolves.toEqual(subject)

  expect(fetch).toHaveBeenCalledOnce()
  const [url, init] = fetch.mock.calls[0]!
  expect(url).toBe('/rpc')
  expect(init?.method).toBe('POST')
  expect(init?.credentials).toBe('same-origin')
  expect(new Headers(init?.headers).get('Content-Type')).toBe('application/json')
  const sent = JSON.parse(String(init?.body))
  expect(sent).toMatchObject({ jsonrpc: '2.0', method: 'subject.resolve', params: { base: 'main' } })
  expect(typeof sent.id).toBe('number')
})

test('a JSON-RPC error becomes an RpcFailure with its code and message', async () => {
  respondWith(
    200,
    JSON.stringify({ jsonrpc: '2.0', id: 1, error: { code: -32000, message: 'no branch or revision named `x`' } }),
  )
  const failure = await call('subject.hunks', {}).catch((error: unknown) => error)
  expect(failure).toBeInstanceOf(RpcFailure)
  expect((failure as RpcFailure).code).toBe(-32000)
  expect((failure as RpcFailure).message).toBe('no branch or revision named `x`')
})

test('a refusal before the protocol becomes an HttpFailure with its status', async () => {
  respondWith(401, 'Not signed in. Open the link that `rw serve` printed; it works once.\n')
  const failure = await call('subject.hunks', {}).catch((error: unknown) => error)
  expect(failure).toBeInstanceOf(HttpFailure)
  expect((failure as HttpFailure).status).toBe(401)
  expect((failure as HttpFailure).message).toContain('Not signed in')
})
