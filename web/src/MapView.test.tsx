// The map view as the app shows it: the page for each place, moving between
// them, and what happens to text an author should not have written.
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { App } from './App.tsx'
import type {
  BrainParams,
  BrainStatus,
  Comment,
  CommentCreateParams,
  CommentResolveParams,
  CommentTextParams,
  Comments,
  MapView,
  PlacedComment,
  SubjectDiff,
} from './protocol/generated.ts'
import { call } from './rpc.ts'
import { HUNKS, aloneMap, deepMap, diff, map, written } from './testing/sample.ts'

vi.mock('./rpc.ts', async (original) => ({ ...(await original<typeof import('./rpc.ts')>()), call: vi.fn() }))

// The renderer draws into a shadow root with its own highlighter. Here a
// stand-in shows which hunks it was handed and draws the rows the page puts
// between the lines, which is what these tests ask.
vi.mock('@pierre/diffs/react', () => import('./testing/renderer.tsx'))

beforeEach(() => {
  window.location.hash = ''
})

afterEach(() => {
  cleanup()
  vi.mocked(call).mockReset()
})

/** A brain as the server keeps one: which hunks are accepted, and how closely each was read. */
function fakeBrain(over: SubjectDiff, accepted: Record<string, number> = {}, unmatched = 0) {
  const held = new Map(Object.entries(accepted))
  const status = (): BrainStatus => {
    const hunks = over.files.flatMap((file) =>
      file.hunks.map((hunk) => {
        const total = hunk.lines.length === 0 ? 1 : hunk.added + hunk.removed
        const scrutiny = held.get(hunk.id)
        return { id: hunk.id, total, accepted: scrutiny === undefined ? 0 : total, scrutiny }
      }),
    )
    return {
      subject: over.subject,
      reviewer: 'Ada',
      hunks,
      accepted: hunks.reduce((sum, hunk) => sum + hunk.accepted, 0),
      total: hunks.reduce((sum, hunk) => sum + hunk.total, 0),
      unmatched,
    }
  }
  return {
    status,
    accept(params: BrainParams) {
      for (const id of params.hunks) held.set(id, Math.max(held.get(id) ?? 0, params.scrutiny ?? 2))
      return status()
    },
    forget(params: BrainParams) {
      for (const id of params.hunks) held.delete(id)
      return status()
    },
  }
}

/** Comments as the server keeps them: a list that grows, and states that change. */
function fakeComments(over: SubjectDiff, held: PlacedComment[] = []) {
  const make = (body: string, anchors: Comment['anchors'], replyTo?: string): Comment => ({
    id: `c_${(held.length + 1).toString().padStart(16, '0')}`,
    author: 'Ada',
    body,
    anchors,
    replyTo,
    state: 'pending',
    createdAt: `2026-12-05T00:00:0${held.length}.000Z`,
  })
  const add = (comment: Comment) => {
    held.push({ comment, placed: true })
    return comment
  }
  return {
    list: (): Comments => ({ subject: over.subject, comments: [...held] }),
    create: (params: CommentCreateParams) => add(make(params.body, [params.anchor])),
    reply: (params: CommentTextParams) => add(make(params.body, [], params.id)),
    resolve(params: CommentResolveParams) {
      const found = held.find((placed) => placed.comment.id === params.id)!
      found.comment = { ...found.comment, state: params.resolved === false ? 'pending' : 'resolved' }
      return found.comment
    },
  }
}

/** Shows the app over a diff, what `map.get` answers for it, a brain and comments. */
async function show(
  answer: MapView = written,
  shownDiff: SubjectDiff = diff,
  brain = fakeBrain(shownDiff),
  comments = fakeComments(shownDiff),
) {
  vi.mocked(call).mockImplementation((method: string, params: unknown) => {
    if (method === 'map.get') return Promise.resolve(answer)
    if (method === 'brain.status') return Promise.resolve(brain.status())
    if (method === 'brain.accept') return Promise.resolve(brain.accept(params as BrainParams))
    if (method === 'brain.forget') return Promise.resolve(brain.forget(params as BrainParams))
    if (method === 'comments.list') return Promise.resolve(comments.list())
    if (method === 'comments.create') return Promise.resolve(comments.create(params as CommentCreateParams))
    if (method === 'comments.reply') return Promise.resolve(comments.reply(params as CommentTextParams))
    if (method === 'comments.resolve') return Promise.resolve(comments.resolve(params as CommentResolveParams))
    return Promise.resolve(shownDiff)
  })
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  render(
    <QueryClientProvider client={client}>
      <App />
    </QueryClientProvider>,
  )
  await screen.findByText('feature (7e0a93f) against its merge base 3bea1cb')
}

/** The heading of the map page the reader is on. */
const heading = () => document.getElementById('map-page-heading')?.textContent
const outline = () => screen.getByRole('navigation', { name: 'Map outline' })
/** The hunk IDs the renderer was handed, in page order. */
const drawn = () => screen.queryAllByTestId('diff').flatMap((diff) => (diff.textContent ?? '').split(' ')).filter(Boolean)
const press = (key: string) => fireEvent.keyDown(document.body, { key })

test('a map somebody wrote opens at its overview', async () => {
  await show()
  expect(heading()).toBe('Retry failed fetches')
  expect(screen.getByText(/Map by example-agent \(example-model\), Ada/).textContent).toContain(
    'revision m1_000102030405060708090a0b0c0d0e0f',
  )
  // Prose is text: a marker is a button that names what it cites, backticks are code.
  expect(screen.getByRole('button', { name: 'Citation 1: src/fetch.rs:10 at head' })).toBeDefined()
  expect(screen.getByText('housekeeping').tagName).toBe('CODE')
  expect(screen.getByRole('heading', { name: 'Claims' }).parentElement?.textContent).toContain(
    'A fetch is tried three times (untested, from the map)',
  )
  expect(screen.getByText(/5 hunks: 4 in 2 chapters, 1 unmapped\./)).toBeDefined()

  expect(within(outline()).getAllByRole('button').map((button) => button.textContent)).toEqual([
    'Overview',
    '1 Retry logic',
    '1.1 The call site',
    '1.2 The limit',
    '2 Notes',
    'Unmapped (1)',
  ])
  expect(within(outline()).getByRole('button', { name: 'Overview' }).getAttribute('aria-current')).toBe('true')
  // A chapter card says what it holds.
  const cards = screen.getByRole('heading', { name: 'Chapters' }).parentElement!
  const card = within(cards).getByRole('button', { name: '1 Retry logic' }).closest('li')
  expect(card?.textContent).toContain('2 files · +6 −3 · 3 hunks')
  expect(card?.textContent).toContain('high risk')
  expect(drawn()).toEqual([])
})

test('each level shows its own page, down to the hunks of a sketch', async () => {
  await show()
  fireEvent.click(within(outline()).getByRole('button', { name: '1 Retry logic' }))
  expect(heading()).toBe('1 Retry logic')
  expect(window.location.hash).toBe('#/node/retry')
  expect(screen.getByRole('heading', { name: 'Chapters' })).toBeDefined()
  // One button for each level this map has, and one for the source, which is not a level.
  const levels = screen.getByRole('navigation', { name: 'Zoom level' })
  expect(within(levels).getAllByRole('button').map((button) => [button.textContent, button.getAttribute('aria-pressed')])).toEqual([
    ['0 Overview', 'false'],
    ['Level 1', 'true'],
    ['Level 2', 'false'],
    ['Source', 'false'],
  ])

  fireEvent.click(screen.getByRole('button', { name: 'Deeper: 1.1 The call site' }))
  expect(heading()).toBe('1.1 The call site')
  // A leaf lists its hunks, and a snippet shows its fallback with how far to trust it.
  const hunks = screen.getByRole('list', { name: 'Hunks' })
  expect(within(hunks).getAllByRole('listitem').map((item) => item.textContent)).toEqual([
    `src/fetch.rs lines 10–11 +2 −1 ${HUNKS.fetchCall}`,
    `src/retry.rs lines 30–31 +2 −1 ${HUNKS.retry}`,
  ])
  const snippet = screen.getByRole('complementary', { name: 'Snippet: rw/example' })
  expect(snippet.textContent).toContain('Illustrative, not run')
  expect(snippet.textContent).toContain('fetch(url) now asks up to three times.')

  fireEvent.click(screen.getByRole('button', { name: 'Deeper: source of 1.1 The call site' }))
  expect(heading()).toBe('Source of 1.1 The call site')
  expect(window.location.hash).toBe('#/node/retry-call/source')
  expect(drawn()).toEqual([HUNKS.fetchCall, HUNKS.retry])
  // The file is there with only this sketch's hunk of it.
  expect(within(screen.getByRole('region', { name: 'src/fetch.rs' })).getByTestId('diff').textContent).toBe(HUNKS.fetchCall)
})

test('the source of a chapter is the source of each of its sketches, in map order', async () => {
  window.location.hash = '#/node/retry/source'
  await show()
  expect(heading()).toBe('Source of 1 Retry logic')
  expect(screen.getAllByRole('heading', { level: 3 }).map((part) => part.textContent)).toEqual([
    '1.1 The call site',
    '1.2 The limit',
  ])
  expect(drawn()).toEqual([HUNKS.fetchCall, HUNKS.retry, HUNKS.fetchLimit])
})

test('every hunk is drawn exactly once across the map, Unmapped included', async () => {
  window.location.hash = '#/node/root/source'
  await show()
  expect(heading()).toBe('Source of Retry failed fetches')
  const all = diff.files.flatMap((file) => file.hunks.map((hunk) => hunk.id))
  expect([...drawn()].sort()).toEqual([...all].sort())
  expect(drawn()).toEqual([HUNKS.fetchCall, HUNKS.retry, HUNKS.fetchLimit, HUNKS.notes, HUNKS.stray])
})

test('the keyboard moves through the map', async () => {
  await show()
  const steps: [string, string][] = [
    ['d', '1 Retry logic'],
    ['n', '2 Notes'],
    ['n', 'Unmapped'],
    ['p', '2 Notes'],
    ['d', 'Source of 2 Notes'],
    ['p', 'Source of 1.2 The limit'],
    ['u', '1.2 The limit'],
    ['u', '1 Retry logic'],
    ['2', '1.1 The call site'],
    // `s` is the source of where the reader is, and its words again.
    ['s', 'Source of 1.1 The call site'],
    ['s', '1.1 The call site'],
    // This map has no level 3, so the digit leads nowhere.
    ['3', '1.1 The call site'],
    ['s', 'Source of 1.1 The call site'],
    ['0', 'Retry failed fetches'],
    ['1', '1 Retry logic'],
  ]
  for (const [key, expected] of steps) {
    press(key)
    expect(heading(), `after ${key}`).toBe(expected)
  }
  // A key held with a modifier, or typed into a field, is not a move.
  fireEvent.keyDown(document.body, { key: 'n', ctrlKey: true })
  expect(heading()).toBe('1 Retry logic')
})

test('a map three levels deep is read level by level, and a chapter takes the risk of the nearest one above it', async () => {
  window.location.hash = '#/node/retry-call'
  await show({ ...written, map: deepMap })
  expect(within(outline()).getAllByRole('button').map((button) => button.textContent)).toEqual([
    'Overview',
    '1 Retry logic',
    '1.1 The call site',
    '1.1.1 The request',
    '1.1.2 The helper',
    '1.2 The limit',
    '2 Notes',
    'Unmapped (1)',
  ])
  // A chapter at level 2 that holds chapters shows a card for each, and no hunks of its own.
  expect(heading()).toBe('1.1 The call site')
  const cards = screen.getByRole('heading', { name: 'Chapters' }).parentElement!
  expect(within(cards).getAllByRole('listitem').map((card) => within(card).getByRole('button').textContent)).toEqual([
    '1.1.1 The request',
    '1.1.2 The helper',
  ])
  expect(screen.queryByRole('list', { name: 'Hunks' })).toBeNull()
  const levels = screen.getByRole('navigation', { name: 'Zoom level' })
  expect(within(levels).getAllByRole('button').map((button) => [button.textContent, button.getAttribute('aria-pressed')])).toEqual([
    ['0 Overview', 'false'],
    ['Level 1', 'false'],
    ['Level 2', 'true'],
    ['Level 3', 'false'],
    ['Source', 'false'],
  ])

  const steps: [string, string][] = [
    ['3', '1.1.1 The request'],
    ['n', '1.1.2 The helper'],
    ['d', 'Source of 1.1.2 The helper'],
    ['2', '1.1 The call site'],
    ['s', 'Source of 1.1 The call site'],
  ]
  for (const [key, expected] of steps) {
    press(key)
    expect(heading(), `after ${key}`).toBe(expected)
  }
  // The source of a chapter that holds chapters: each leaf under it beneath its heading, in map order.
  expect(screen.getAllByRole('heading', { level: 3 }).map((part) => part.textContent)).toEqual([
    '1.1.1 The request',
    '1.1.2 The helper',
  ])
  expect(drawn()).toEqual([HUNKS.fetchCall, HUNKS.retry])
  expect(screen.getByRole('navigation', { name: 'Breadcrumbs' }).textContent).toBe(
    'Overview1 Retry logic1.1 The call siteSource',
  )
  // Neither leaf nor "The call site" has a risk of its own. "Retry logic", two levels up, is high risk.
  await waitFor(() => expect(screen.getAllByRole('button', { name: 'Accept with care all here' })).toHaveLength(2))
  expect(screen.queryByRole('button', { name: 'Accept all here' })).toBeNull()
})

test('a map that is the overview alone lists its hunks on the overview, and its source is one key away', async () => {
  await show({ ...written, map: aloneMap })
  expect(heading()).toBe('Retry failed fetches')
  expect(within(outline()).getAllByRole('button').map((button) => button.textContent)).toEqual(['Overview', 'Unmapped (1)'])
  // The hunks it covers are where the cards would be, and what it leaves out has its card beneath.
  expect(within(screen.getByRole('list', { name: 'Hunks' })).getAllByRole('listitem')).toHaveLength(4)
  expect(screen.queryByRole('heading', { name: 'Chapters' })).toBeNull()
  const left = screen.getByRole('heading', { name: 'Not covered' }).parentElement!
  expect(within(left).getByRole('button', { name: 'Unmapped' })).toBeDefined()
  expect(screen.getByText(/5 hunks: 4 in the overview, 1 unmapped\./)).toBeDefined()

  press('s')
  expect(heading()).toBe('Source of Retry failed fetches')
  expect(screen.getAllByRole('heading', { level: 3 }).map((part) => part.textContent)).toEqual(['Overview', 'Unmapped'])
  expect(drawn()).toEqual([HUNKS.notes, HUNKS.fetchCall, HUNKS.fetchLimit, HUNKS.retry, HUNKS.stray])
  // `a` accepts what the page shows: the overview's own hunks and the unmapped one, each once.
  await waitFor(() => expect(progress()).toBe('Accepted at source: 0 of 15'))
  press('a')
  await waitFor(() => expect(progress()).toBe('Accepted at source: 15 of 15'))
})

test('f switches to the files in their own order, each hunk labelled with its place', async () => {
  await show()
  press('f')
  expect(window.location.hash).toBe('#/files')
  expect(screen.queryByRole('navigation', { name: 'Map outline' })).toBeNull()
  expect(screen.getAllByRole('region').map((region) => region.getAttribute('aria-label'))).toEqual([
    'docs/notes.md',
    'src/fetch.rs',
    'src/retry.rs',
    'stray.txt',
  ])
  // Each hunk says its place on its own row, where it is accepted.
  const placesIn = (file: string) =>
    within(screen.getByRole('region', { name: file }))
      .getAllByRole('group', { name: /^Hunk of / })
      .map((hunk) => hunk.querySelector('.hunk-place')?.textContent)
  expect(placesIn('src/fetch.rs')).toEqual(['in 1.1 The call site', 'in 1.2 The limit'])
  expect(placesIn('stray.txt')).toEqual(['in Unmapped'])
  expect(screen.getByRole('button', { name: 'Files' }).getAttribute('aria-pressed')).toBe('true')

  press('f')
  expect(heading()).toBe('Retry failed fetches')
})

test('the starting map opens as files, with the map one step away', async () => {
  const starting: MapView = {
    subject: diff.subject,
    source: 'starting',
    revision: 'm1_ffffffffffffffffffffffffffffffff',
    map: {
      ...map,
      provenance: { ...map.provenance, authors: [{ kind: 'rw' }] },
      root: { ...map.root, body: [], cites: [], children: [] },
      unmapped: diff.files.flatMap((file) => file.hunks.map((hunk) => hunk.id)),
      claims: [],
    },
  }
  await show(starting)
  expect(screen.getByRole('note').textContent).toContain('Nobody has written a map of this change yet')
  expect(screen.getAllByTestId('diff')).toHaveLength(4)

  fireEvent.click(screen.getByRole('button', { name: 'Map' }))
  expect(document.querySelector('.map-byline')?.textContent).toContain('RW computed this one from the diff')
  expect(within(outline()).getAllByRole('button').map((button) => button.textContent)).toEqual(['Overview', 'Unmapped (5)'])
})

test('a subject with no map shows its files and no way to a map', async () => {
  await show({ subject: diff.subject, source: 'none', reason: 'the working tree has no map' })
  expect(screen.queryByRole('button', { name: 'Map' })).toBeNull()
  expect(screen.getAllByTestId('diff')).toHaveLength(4)
  press('d')
  expect(screen.queryByRole('navigation', { name: 'Map outline' })).toBeNull()
})

test('a map for other trees than the diff is not laid over it', async () => {
  const moved: SubjectDiff = { ...diff, subject: { ...diff.subject, head: { ...diff.subject.head, tree: 'a-newer-tree' } } }
  await show(written, moved)
  expect(screen.queryByRole('button', { name: 'Map' })).toBeNull()
  expect(screen.getAllByTestId('diff')).toHaveLength(4)
})

test('a map that no longer passes says so, with the first problems', async () => {
  const failing: MapView = {
    ...written,
    report: {
      valid: false,
      subject: diff.subject,
      warnings: [],
      problems: [{ rule: 3, code: 'other-text', at: '/root/cites/0/quote', message: 'the quote is not the text of line 10' }],
    },
  }
  await show(failing)
  const alert = screen.getByRole('alert')
  expect(alert.textContent).toContain('no longer passes RW’s checks: 1 problem')
  expect(alert.textContent).toContain('Rule 3: the quote is not the text of line 10')
})

test('what a map says is drawn as text, whatever it holds', async () => {
  const hostile: MapView = {
    ...written,
    map: {
      ...map,
      root: {
        ...map.root,
        title: 'Fine‮<img src=x onerror=alert(1)>',
        body: [{ prose: '<script>alert(1)</script> [[c1]] and [[c9]] \u001b[2J' }],
        cites: [{ file: 'a\rb.rs', side: 'head', blobSha: 'blob', range: [1, 2], quote: 'one\r\ntwo\u0000' }],
      },
    },
  }
  await show(hostile)
  expect(document.querySelector('img, script')).toBeNull()
  // The override that would reorder the title is shown, not obeyed.
  expect(heading()).toBe('Fine<U+202E><img src=x onerror=alert(1)>')
  const prose = screen.getByText(/<script>alert\(1\)<\/script>/)
  expect(prose.textContent).toContain('␛[2J')
  // A marker with no citation stays as it was written.
  expect(prose.textContent).toContain('[[c9]]')
  const marker = screen.getByRole('button', { name: /^Citation 1:/ })
  expect(marker.getAttribute('aria-label')).toBe('Citation 1: a␍b.rs:1–2 at head')
  fireEvent.click(marker)
  // A quote keeps its lines; anything else in it is a symbol.
  expect(document.querySelector('.quote')?.textContent).toBe('one\ntwo␀')
})

// --- Accepting ---------------------------------------------------------------

const progress = () => screen.getByText(/^Accepted at source:/).textContent
/** The calls made to change the brain, as `method hunks scrutiny`. */
const changes = () =>
  vi
    .mocked(call)
    .mock.calls.filter(([method]) => method === 'brain.accept' || method === 'brain.forget')
    .map(([method, params]) => {
      const { hunks, scrutiny } = params as BrainParams
      return `${method} ${hunks.map((id) => id.slice(-1)).join(',')}${scrutiny === undefined ? '' : ` at ${scrutiny}`}`
    })

test('progress counts lines accepted at source, and the outline shows where they are', async () => {
  await show(written, diff, fakeBrain(diff, { [HUNKS.fetchCall]: 2, [HUNKS.notes]: 2 }))
  // Five hunks of three changed lines each.
  await waitFor(() => expect(progress()).toBe('Accepted at source: 6 of 15'))
  const counts = within(outline())
    .getAllByRole('listitem')
    .map((item) => item.querySelector('.accepted-count')?.textContent ?? '')
  expect(counts).toEqual(['', '3 of 9 accepted', '3 of 6 accepted', '0 of 3 accepted', '3 of 3 accepted', '0 of 3 accepted'])
  // Nothing is accepted from the overview: accepting is done where the source is.
  expect(screen.queryByRole('button', { name: /^Accept/ })).toBeNull()
})

test('a hunk is accepted where its source is shown, as closely as its chapter calls for', async () => {
  window.location.hash = '#/node/retry-call/source'
  await show()
  await waitFor(() => expect(progress()).toBe('Accepted at source: 0 of 15'))
  const fetch = screen.getByRole('group', { name: /^Hunk of src\/fetch\.rs, / })
  expect(fetch.textContent).toContain('not accepted')

  // "Retry logic" is high risk, so accepting here is accepting with care.
  fireEvent.click(within(fetch).getByRole('button', { name: 'Accept' }))
  await waitFor(() => expect(progress()).toBe('Accepted at source: 3 of 15'))
  expect(changes()).toEqual(['brain.accept 1 at 3'])
  expect(fetch.textContent).toContain('accepted, read with care')

  // Everything this page shows, then forget one hunk of it.
  fireEvent.click(screen.getByRole('button', { name: 'Accept with care all here' }))
  await waitFor(() => expect(progress()).toBe('Accepted at source: 6 of 15'))
  fireEvent.click(within(fetch).getByRole('button', { name: 'Forget' }))
  await waitFor(() => expect(progress()).toBe('Accepted at source: 3 of 15'))
  expect(changes()).toEqual(['brain.accept 1 at 3', 'brain.accept 1,3 at 3', 'brain.forget 1'])
})

test('a accepts what the source shows, and nothing anywhere else', async () => {
  await show()
  await waitFor(() => expect(progress()).toBe('Accepted at source: 0 of 15'))
  press('a')
  press('d')
  press('a')
  expect(changes()).toEqual([])

  window.history.pushState(null, '', '#/node/docs/source')
  fireEvent(window, new PopStateEvent('popstate'))
  await waitFor(() => expect(heading()).toBe('Source of 2 Notes'))
  press('a')
  // "Notes" is low risk: read is enough.
  await waitFor(() => expect(changes()).toEqual(['brain.accept 4 at 2']))
  await waitFor(() => expect(progress()).toBe('Accepted at source: 3 of 15'))
})

test('breadcrumbs show the way down to a page, and each but the last leads back', async () => {
  window.location.hash = '#/node/retry-call/source'
  await show()
  const crumbs = () =>
    within(screen.getByRole('navigation', { name: 'Breadcrumbs' }))
      .getAllByRole('listitem')
      .map((item) => item.textContent)
  expect(crumbs()).toEqual(['Overview', '1 Retry logic', '1.1 The call site', 'Source'])
  // Where the reader is, is said and is not a way to anywhere.
  const trail = screen.getByRole('navigation', { name: 'Breadcrumbs' })
  expect(within(trail).queryByRole('button', { name: 'Source' })).toBeNull()
  expect(trail.querySelector('[aria-current="page"]')?.textContent).toBe('Source')

  fireEvent.click(within(trail).getByRole('button', { name: '1 Retry logic' }))
  expect(heading()).toBe('1 Retry logic')
  expect(crumbs()).toEqual(['Overview', '1 Retry logic'])

  // The overview is where they start, so it shows none.
  fireEvent.click(within(screen.getByRole('navigation', { name: 'Breadcrumbs' })).getByRole('button', { name: 'Overview' }))
  expect(heading()).toBe('Retry failed fetches')
  expect(screen.queryByRole('navigation', { name: 'Breadcrumbs' })).toBeNull()
})

test('a on a place with several parts sends its changes one at a time', async () => {
  window.location.hash = '#/node/retry/source'
  await show()
  await waitFor(() => expect(progress()).toBe('Accepted at source: 0 of 15'))
  expect(heading()).toBe('Source of 1 Retry logic')

  // A server that takes a moment over each change, and counts how many it
  // has in hand at once.
  const answer = vi.mocked(call).getMockImplementation() as unknown as (method: string, params: unknown) => Promise<never>
  let inHand = 0
  let most = 0
  vi.mocked(call).mockImplementation(async (method: string, params: unknown) => {
    if (method !== 'brain.accept') return answer(method, params)
    inHand += 1
    most = Math.max(most, inHand)
    await new Promise((done) => setTimeout(done, 5))
    inHand -= 1
    return answer(method, params)
  })

  // "Retry logic" has two sketches, so `a` makes two changes.
  press('a')
  await waitFor(() => expect(changes()).toEqual(['brain.accept 1,3 at 3', 'brain.accept 2 at 3']))
  await waitFor(() => expect(progress()).toBe('Accepted at source: 9 of 15'))
  expect(most).toBe(1)
})

test('what was read less closely than its chapter calls for stays accepted and is marked', async () => {
  window.location.hash = '#/node/retry/source'
  await show(written, diff, fakeBrain(diff, { [HUNKS.fetchCall]: 1, [HUNKS.fetchLimit]: 3 }))
  await waitFor(() => expect(progress()).toBe('Accepted at source: 6 of 15'))
  const states = screen
    .getAllByRole('group', { name: /^Hunk of src\/fetch\.rs, / })
    .map((hunk) => hunk.querySelector('.hunk-state')?.textContent)
  expect(states).toEqual(['accepted, skimmed: this chapter calls for more', 'accepted, read with care'])
})

test('accepted lines that this revision no longer has are counted, not dropped', async () => {
  await show(written, diff, fakeBrain(diff, {}, 2))
  await waitFor(() =>
    expect(screen.getByText(/2 lines or hunks you accepted are not in this revision/)).toBeDefined(),
  )
})

test('a subject with no brain is never asked for one', async () => {
  await show({ subject: diff.subject, source: 'none', reason: 'the working tree has no map' })
  expect(screen.queryByText(/^Accepted at source:/)).toBeNull()
  expect(screen.queryByRole('button', { name: 'Accept' })).toBeNull()
  expect(vi.mocked(call).mock.calls.map(([method]) => method).sort()).toEqual(['map.get', 'subject.hunks'])
})

// --- Comments ----------------------------------------------------------------

/** The calls that changed a comment, as `method` and its params. */
const commentCalls = () =>
  vi
    .mocked(call)
    .mock.calls.filter(([method]) => method.startsWith('comments.') && method !== 'comments.list')
    .map(([method, params]) => [method, params])

test('a comment on a hunk is about its changed lines, and is shown at them', async () => {
  window.location.hash = '#/node/retry-call/source'
  await show()
  const fetch = await screen.findByRole('group', { name: /^Hunk of src\/fetch\.rs, / })
  fireEvent.click(within(fetch).getByRole('button', { name: 'Comment' }))
  const box = within(fetch).getByRole('textbox', { name: 'Comment' })
  // Typing is typing: the letters that move through the map do not move it here.
  fireEvent.keyDown(box, { key: 'n' })
  fireEvent.keyDown(box, { key: 'u' })
  expect(heading()).toBe('Source of 1.1 The call site')
  fireEvent.change(box, { target: { value: 'Why three?' } })
  fireEvent.click(within(fetch).getByRole('button', { name: 'Save' }))

  const comments = await screen.findByRole('list', { name: 'Comments on src/fetch.rs, new line 11' })
  expect(within(comments).getByRole('listitem').textContent).toContain('Adasrc/fetch.rs:10–11 at headWhy three?')
  // The anchor is the hunk's added lines as the file has them after the change.
  expect(commentCalls()).toEqual([
    [
      'comments.create',
      {
        body: 'Why three?',
        anchor: {
          file: 'src/fetch.rs',
          side: 'head',
          blobSha: 'new blob of src/fetch.rs',
          range: [10, 11],
          quote: 'new call\nnewer call',
        },
      },
    ],
  ])

  // Answer it, then resolve it.
  fireEvent.click(within(comments).getByRole('button', { name: 'Reply' }))
  fireEvent.change(within(comments).getByRole('textbox', { name: 'Reply' }), { target: { value: 'Because of the limit.' } })
  fireEvent.click(within(comments).getByRole('button', { name: 'Save' }))
  await waitFor(() => expect(within(comments).getByRole('listitem').textContent).toContain('Because of the limit.'))
  fireEvent.click(within(comments).getByRole('button', { name: 'Resolve' }))
  await waitFor(() => expect(within(comments).getByRole('button', { name: 'Reopen' })).toBeDefined())
  expect(commentCalls().map(([method]) => method)).toEqual(['comments.create', 'comments.reply', 'comments.resolve'])
  // The comment is on this file's page only.
  expect(screen.queryByRole('list', { name: /^Comments on src\/retry\.rs/ })).toBeNull()
})

test('a comment on a chapter is written and read on that chapter', async () => {
  window.location.hash = '#/node/retry'
  await show()
  const section = await screen.findByRole('region', { name: 'Comments on this chapter' })
  fireEvent.click(within(section).getByRole('button', { name: 'Comment on this chapter' }))
  fireEvent.change(within(section).getByRole('textbox'), { target: { value: 'Say what happens on failure.' } })
  fireEvent.click(within(section).getByRole('button', { name: 'Save' }))
  await waitFor(() => expect(section.textContent).toContain('Say what happens on failure.'))
  expect(commentCalls()).toEqual([
    ['comments.create', { body: 'Say what happens on failure.', anchor: { node: 'retry' } }],
  ])
  // Another chapter does not show it.
  press('n')
  expect(screen.getByRole('region', { name: 'Comments on this chapter' }).textContent).not.toContain('failure')
})

test('a comment is written without leaving the keyboard, which ends up where it began', async () => {
  window.location.hash = '#/node/retry'
  await show()
  const section = await screen.findByRole('region', { name: 'Comments on this chapter' })
  const opener = () => within(section).getByRole('button', { name: 'Comment on this chapter' })
  fireEvent.click(opener())
  const box = () => within(section).getByRole('textbox')
  expect(document.activeElement).toBe(box())

  // Escape leaves the box, and the keyboard is back on the button that opened it.
  fireEvent.change(box(), { target: { value: 'Half a thought' } })
  fireEvent.keyDown(box(), { key: 'Escape' })
  expect(within(section).queryByRole('textbox')).toBeNull()
  expect(document.activeElement).toBe(opener())
  expect(commentCalls()).toEqual([])

  // What was typed is still there. Enter alone is a new line; with Ctrl it saves.
  fireEvent.click(opener())
  expect((box() as HTMLTextAreaElement).value).toBe('Half a thought')
  fireEvent.keyDown(box(), { key: 'Enter' })
  expect(commentCalls()).toEqual([])
  fireEvent.keyDown(box(), { key: 'Enter', ctrlKey: true })
  expect(document.activeElement).toBe(opener())
  await waitFor(() => expect(section.textContent).toContain('Half a thought'))
  expect(commentCalls()).toEqual([['comments.create', { body: 'Half a thought', anchor: { node: 'retry' } }]])

  // The same with ⌘, in a reply. An empty box saves nothing.
  fireEvent.click(within(section).getByRole('button', { name: 'Reply' }))
  fireEvent.keyDown(within(section).getByRole('textbox', { name: 'Reply' }), { key: 'Enter', metaKey: true })
  expect(commentCalls().map(([method]) => method)).toEqual(['comments.create'])
  fireEvent.change(within(section).getByRole('textbox', { name: 'Reply' }), { target: { value: 'And the other half.' } })
  fireEvent.keyDown(within(section).getByRole('textbox', { name: 'Reply' }), { key: 'Enter', metaKey: true })
  expect(document.activeElement).toBe(within(section).getByRole('button', { name: 'Reply' }))
  await waitFor(() => expect(section.textContent).toContain('And the other half.'))
  expect(commentCalls().map(([method]) => method)).toEqual(['comments.create', 'comments.reply'])
})

test('comments about an earlier revision are kept, and the overview lists them', async () => {
  const earlier: PlacedComment = {
    placed: false,
    comment: {
      id: 'c_00000000000000aa',
      author: 'Ada',
      body: 'This line <b>was</b> wrong.\nStill is?',
      anchors: [{ file: 'src/fetch.rs', side: 'head', blobSha: 'an older blob', range: [10, 10], quote: 'older call' }],
      state: 'pending',
      createdAt: '2026-12-04T00:00:00.000Z',
    },
  }
  await show(written, diff, fakeBrain(diff), fakeComments(diff, [earlier]))
  const list = await screen.findByRole('list', { name: 'Comments about an earlier revision' })
  expect(list.textContent).toContain('written about an earlier revision')
  // A comment's words are text, with their line break kept.
  expect(list.querySelector('.comment-body')?.textContent).toBe('This line <b>was</b> wrong.\nStill is?')
  expect(list.querySelector('b')).toBeNull()
  expect(screen.getByText(/1 open comment\./).textContent).toContain('rw comments export')
  // It is not shown as if it were about today's lines.
  window.history.pushState(null, '', '#/node/retry-call/source')
  fireEvent(window, new PopStateEvent('popstate'))
  await waitFor(() => expect(heading()).toBe('Source of 1.1 The call site'))
  expect(screen.queryByRole('list', { name: /^Comments on src\/fetch\.rs/ })).toBeNull()
})
