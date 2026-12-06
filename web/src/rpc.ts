// The local protocol: JSON-RPC 2.0 over HTTP (D-08; Specifications → Local protocol).
// The types come from the Rust definitions in crates/rw-protocol.
import type {
  BrainParams,
  BrainStatus,
  Comment,
  CommentCreateParams,
  CommentResolveParams,
  CommentTextParams,
  Comments,
  MapParams,
  MapReport,
  MapRevisions,
  MapView,
  RpcResponse,
  Subject,
  SubjectDiff,
  SubjectParams,
} from './protocol/generated.ts'

/** Each method's params and result. */
export interface Methods {
  'subject.resolve': { params: SubjectParams; result: Subject }
  'subject.hunks': { params: SubjectParams; result: SubjectDiff }
  'map.get': { params: SubjectParams; result: MapView }
  'map.revisions': { params: SubjectParams; result: MapRevisions }
  'map.validate': { params: MapParams; result: MapReport }
  'map.putDraft': { params: MapParams; result: MapReport }
  'brain.status': { params: SubjectParams; result: BrainStatus }
  'brain.accept': { params: BrainParams; result: BrainStatus }
  'brain.forget': { params: BrainParams; result: BrainStatus }
  'comments.list': { params: SubjectParams; result: Comments }
  'comments.create': { params: CommentCreateParams; result: Comment }
  'comments.update': { params: CommentTextParams; result: Comment }
  'comments.reply': { params: CommentTextParams; result: Comment }
  'comments.resolve': { params: CommentResolveParams; result: Comment }
}

/** The server answered, and the answer was an error. */
export class RpcFailure extends Error {
  readonly code: number

  constructor(code: number, message: string) {
    super(message)
    this.name = 'RpcFailure'
    this.code = code
  }
}

/** The server refused the request before reading it: 401 means this browser is not signed in. */
export class HttpFailure extends Error {
  readonly status: number

  constructor(status: number, message: string) {
    super(message)
    this.name = 'HttpFailure'
    this.status = status
  }
}

let nextId = 1

/** Calls one method on the server this page was loaded from. */
export async function call<M extends keyof Methods>(
  method: M,
  params: Methods[M]['params'],
  signal?: AbortSignal,
): Promise<Methods[M]['result']> {
  const response = await fetch('/rpc', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    credentials: 'same-origin',
    body: JSON.stringify({ jsonrpc: '2.0', id: nextId++, method, params }),
    signal,
  })
  if (!response.ok) {
    throw new HttpFailure(response.status, (await response.text()).trim())
  }
  const body = (await response.json()) as RpcResponse
  if (body.error) {
    throw new RpcFailure(body.error.code, body.error.message)
  }
  return body.result as Methods[M]['result']
}
