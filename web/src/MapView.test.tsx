// The map view as the app shows it: the page for each place, moving between
// them, and what happens to text an author should not have written.
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { cleanup, fireEvent, render, screen, within } from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { App } from './App.tsx'
import type { MapView, SubjectDiff } from './protocol/generated.ts'
import { call } from './rpc.ts'
import { HUNKS, diff, map, written } from './testing/sample.ts'

vi.mock('./rpc.ts', async (original) => ({ ...(await original<typeof import('./rpc.ts')>()), call: vi.fn() }))

// The renderer draws into a shadow root with its own highlighter. Here a
// stand-in shows which hunks it was handed, which is what these tests ask.
vi.mock('@pierre/diffs/react', () => ({
  FileDiff: ({ fileDiff }: { fileDiff: { hunks: { hunkContext?: string }[] } }) => (
    <pre data-testid="diff">{fileDiff.hunks.map((hunk) => hunk.hunkContext).join(' ')}</pre>
  ),
}))

beforeEach(() => {
  window.location.hash = ''
})

afterEach(() => {
  cleanup()
  vi.mocked(call).mockReset()
})

/** Shows the app over a diff and what `map.get` answers for it. */
async function show(answer: MapView = written, shownDiff: SubjectDiff = diff) {
  vi.mocked(call).mockImplementation((method: string) =>
    Promise.resolve(method === 'map.get' ? answer : shownDiff),
  )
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
  expect(screen.getByRole('heading', { name: 'Sketches' })).toBeDefined()
  expect(screen.getByRole('button', { name: /^1 Chapter$/ }).getAttribute('aria-pressed')).toBe('true')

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
    ['3', 'Source of 1.1 The call site'],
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
  const fetch = screen.getByRole('region', { name: 'src/fetch.rs' })
  expect(within(fetch).getByText(/in 1\.1 The call site/)).toBeDefined()
  expect(within(fetch).getByText(/in 1\.2 The limit/)).toBeDefined()
  expect(within(screen.getByRole('region', { name: 'stray.txt' })).getByText(/in Unmapped/)).toBeDefined()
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
