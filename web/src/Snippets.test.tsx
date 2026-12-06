// Each of RW's five snippet kinds has a view. Every other kind, and anything
// a view cannot draw, is shown as the snippet's fallback text.
import { cleanup, render, screen, within } from '@testing-library/react'
import { afterEach, expect, test, vi } from 'vitest'
import { SnippetView, viewFor } from './Snippets.tsx'
import type { Snippet } from './protocol/generated.ts'
import { HUNKS, diff } from './testing/sample.ts'

// The renderer draws into a shadow root. Here a stand-in shows which hunks it was handed.
vi.mock('@pierre/diffs/react', () => ({
  FileDiff: ({ fileDiff }: { fileDiff: { hunks: { hunkContext?: string }[] } }) => (
    <pre data-testid="diff">{fileDiff.hunks.map((hunk) => hunk.hunkContext).join(' ')}</pre>
  ),
}))

afterEach(cleanup)

const anchor = { file: 'src/retry.rs', side: 'head' as const, blobSha: 'blob', range: [30, 31] as [number, number], quote: 'new retry\nnewer retry' }

function snippet(overrides: Partial<Snippet> & Pick<Snippet, 'kind'>): Snippet {
  return {
    id: 's',
    kindVersion: 1,
    provider: 'rw',
    anchors: [],
    fallback: { text: 'the fallback text' },
    trust: 'derived',
    visibility: 'shareable',
    ...overrides,
  }
}

/** Draws a snippet and returns the element that holds it. */
function draw(drawn: Snippet): HTMLElement {
  render(<SnippetView snippet={drawn} diff={diff} />)
  return screen.getByRole('complementary')
}

test('rw/diff draws the hunk it names, from the diff the page holds', () => {
  const view = draw(snippet({ kind: 'rw/diff', data: { hunk: HUNKS.fetchLimit } }))
  expect(view.getAttribute('aria-label')).toBe('Snippet: rw/diff')
  expect(within(view).getByTestId('diff').textContent).toBe(HUNKS.fetchLimit)
  // Only that hunk of the file, and its own text in place of the fallback.
  expect(within(view).getByRole('region', { name: 'src/fetch.rs' })).toBeDefined()
  expect(view.textContent).toContain('Derived, not run')
  expect(view.textContent).not.toContain('the fallback text')
})

test('rw/context shows the lines its anchors quote, and its note', () => {
  const view = draw(snippet({ kind: 'rw/context', anchors: [anchor], data: { note: 'The loop the call runs in.' } }))
  expect(view.textContent).toContain('The loop the call runs in.')
  expect(view.textContent).toContain('src/retry.rs:30–31 at head')
  expect(view.querySelector('pre')?.textContent).toBe('new retry\nnewer retry')
  // The note is optional: the anchors are the code.
  cleanup()
  expect(draw(snippet({ kind: 'rw/context', anchors: [anchor] })).querySelector('pre')?.textContent).toBe(
    'new retry\nnewer retry',
  )
})

test('rw/test names the test and says it has not been run', () => {
  const view = draw(
    snippet({ kind: 'rw/test', anchors: [anchor], data: { name: 'retries_three_times', command: 'cargo test retries' } }),
  )
  expect(view.textContent).toContain('Test retries_three_times. RW has not run it.')
  expect(view.textContent).toContain('It is run with cargo test retries')
  expect(view.querySelector('pre')?.textContent).toBe('new retry\nnewer retry')
})

test('rw/example shows the example as its author wrote it', () => {
  const view = draw(
    snippet({ kind: 'rw/example', trust: 'illustrative', data: { title: 'A fetch that fails twice', text: 'fetch(url)\n  // third try' } }),
  )
  expect(view.textContent).toContain('Illustrative, not run')
  expect(view.querySelector('figcaption')?.textContent).toBe('A fetch that fails twice')
  expect(view.querySelector('pre')?.textContent).toBe('fetch(url)\n  // third try')
})

test('rw/finding says which tool said what, and that RW only reports it', () => {
  const view = draw(
    snippet({
      kind: 'rw/finding',
      trust: 'reported',
      anchors: [anchor],
      data: { tool: 'example-lint', rule: 'magic-number', severity: 'warning', message: 'The limit is a bare number.' },
    }),
  )
  expect(view.textContent).toContain('Reported by another system')
  expect(view.textContent).toContain('example-lint')
  expect(view.textContent).toContain('magic-number')
  expect(view.querySelector('.severity-warning')?.textContent).toBe('warning')
  expect(view.textContent).toContain('The limit is a bare number.')
})

test('a kind RW has no view for shows its fallback, and says why', () => {
  const view = draw(
    snippet({
      kind: 'linear/issue',
      provider: 'linear',
      trust: 'reported',
      data: { title: 'never drawn' },
      fallback: { text: 'LIN-123: Fetches should retry', url: 'https://example.com/LIN-123' },
    }),
  )
  expect(view.textContent).toContain('LIN-123: Fetches should retry')
  expect(view.textContent).toContain('from linear')
  expect(view.textContent).toContain('RW has no view for this kind')
  expect(view.textContent).not.toContain('never drawn')
  expect(within(view).getByRole('link').getAttribute('href')).toBe('https://example.com/LIN-123')
})

test('a view that cannot draw what a snippet holds falls back to its text', () => {
  const cases: Snippet[] = [
    // A hunk the diff does not have is not drawn from anywhere else.
    snippet({ kind: 'rw/diff', data: { hunk: 'h1_ffffffffffffffffffffffffffffffff' } }),
    snippet({ kind: 'rw/diff', data: { hunk: 7 } }),
    snippet({ kind: 'rw/diff' }),
    snippet({ kind: 'rw/context', anchors: [{ node: 'retry' }] }),
    // Data that is not an object at all, as a stranger's map could hold.
    snippet({ kind: 'rw/test', data: 'a name' as never }),
    snippet({ kind: 'rw/example', data: { text: ['not', 'text'] } }),
    snippet({ kind: 'rw/finding', data: { tool: 'x' } }),
    // A version of a kind RW does not know is a kind it does not know.
    snippet({ kind: 'rw/example', kindVersion: 2, data: { text: 'x' } }),
  ]
  for (const each of cases) {
    const view = draw(each)
    expect(view.textContent, JSON.stringify(each)).toContain('the fallback text')
    cleanup()
  }
})

test('kinds are looked up by name and version, and by nothing inherited', () => {
  expect(viewFor(snippet({ kind: 'rw/diff' }))).toBeDefined()
  expect(viewFor(snippet({ kind: 'rw/diff', kindVersion: 2 }))).toBeUndefined()
  expect(viewFor(snippet({ kind: 'constructor' }))).toBeUndefined()
  expect(viewFor(snippet({ kind: '__proto__' }))).toBeUndefined()
})

test('whatever a snippet holds is drawn as text', () => {
  const view = draw(
    snippet({
      kind: 'rw/finding',
      trust: 'reported',
      anchors: [{ ...anchor, file: 'a‮b.rs', quote: '<img src=x onerror=alert(1)>' }],
      data: { tool: '<b>tool</b>', rule: '\u001b[2J', severity: 'error', message: '<script>alert(1)</script>\nsecond line' },
    }),
  )
  expect(view.querySelector('img, script, b')).toBeNull()
  expect(view.textContent).toContain('<b>tool</b>')
  expect(view.textContent).toContain('␛[2J')
  expect(view.textContent).toContain('a<U+202E>b.rs')
  expect(view.querySelector('.snippet-text')?.textContent).toBe('<script>alert(1)</script>\nsecond line')
  // A link that is not a web address is not made into one.
  cleanup()
  const other = draw(snippet({ kind: 'acme/widget', fallback: { text: 'x', url: 'javascript:alert(1)' } }))
  expect(within(other).queryByRole('link')).toBeNull()
})
