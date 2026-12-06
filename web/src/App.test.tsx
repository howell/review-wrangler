import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { cleanup, render, screen, within } from '@testing-library/react'
import { afterEach, expect, test, vi } from 'vitest'
import { App } from './App.tsx'
import type { SubjectDiff } from './protocol/generated.ts'
import { HttpFailure, RpcFailure, call } from './rpc.ts'

vi.mock('./rpc.ts', async (original) => ({ ...(await original<typeof import('./rpc.ts')>()), call: vi.fn() }))

// The renderer draws into a shadow root with its own highlighter. Here a
// stand-in shows which hunks it was handed.
vi.mock('@pierre/diffs/react', () => ({
  FileDiff: ({ fileDiff }: { fileDiff: { name: string; hunks: { hunkContext?: string }[] } }) => (
    <pre data-testid="diff">{fileDiff.hunks.map((hunk) => hunk.hunkContext).join(' ')}</pre>
  ),
}))

afterEach(() => {
  cleanup()
  vi.mocked(call).mockReset()
})

/** Answers every method the way the server does for a subject with no map, such as the working tree. */
function answerWith(shown: SubjectDiff) {
  vi.mocked(call).mockImplementation((method: string) =>
    Promise.resolve(method === 'map.get' ? { subject: shown.subject, source: 'none' } : shown),
  )
}

function show() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  render(
    <QueryClientProvider client={client}>
      <App />
    </QueryClientProvider>,
  )
}

const diff: SubjectDiff = {
  hunkFormat: 'h1',
  subject: {
    kind: 'worktree',
    base: { id: '4cca5291111', kind: 'commit', tree: 'aaaa', name: 'main' },
    head: { id: '0995132ffff', kind: 'tree', tree: '0995132ffff' },
  },
  files: [
    {
      status: 'modified',
      oldPath: 'src/app.rs',
      newPath: 'src/app.rs',
      oldMode: '100644',
      newMode: '100644',
      binary: false,
      hunks: [
        {
          id: 'h1_00000000000000000000000000000001',
          oldStart: 1,
          oldLines: 1,
          newStart: 1,
          newLines: 2,
          removed: 1,
          added: 2,
          lines: [
            { kind: 'removed', oldLine: 1, text: 'old\n' },
            { kind: 'added', newLine: 1, text: 'new\n' },
            { kind: 'added', newLine: 2, text: 'newer\n' },
          ],
        },
      ],
    },
    {
      status: 'renamed',
      oldPath: 'docs/old.md',
      newPath: 'docs/new.md',
      similarity: 100,
      binary: false,
      hunks: [
        { id: 'h1_00000000000000000000000000000002', oldStart: 0, oldLines: 0, newStart: 0, newLines: 0, removed: 0, added: 0, lines: [] },
      ],
    },
  ],
}

test('shows the subject, the totals and every file', async () => {
  answerWith(diff)
  show()

  expect(screen.getByRole('status').textContent).toBe('Loading the diff…')
  expect(await screen.findByText('Working tree against HEAD (main, 4cca529)')).toBeDefined()
  expect(call).toHaveBeenCalledWith('subject.hunks', {}, expect.anything())
  expect(screen.getByText(/2 files, 2 hunks/).textContent).toBe('2 files, 2 hunks, +2 −1')

  const modified = screen.getByRole('region', { name: 'src/app.rs' })
  expect(within(modified).getByText('Modified')).toBeDefined()
  // The renderer was handed RW's hunk, by ID.
  expect(within(modified).getByTestId('diff').textContent).toBe('h1_00000000000000000000000000000001')

  const renamed = screen.getByRole('region', { name: 'docs/new.md' })
  expect(within(renamed).getByText('Renamed, 100% similar')).toBeDefined()
  expect(within(renamed).getByText('docs/old.md')).toBeDefined()
  // A hunk with no lines is still shown, with its ID, so nothing is skipped silently.
  expect(within(renamed).getByText(/Renamed without changes/)).toBeDefined()
  expect(within(renamed).getByText('h1_00000000000000000000000000000002')).toBeDefined()
  expect(within(renamed).queryByTestId('diff')).toBeNull()
})

test('says so when there are no changes', async () => {
  answerWith({ ...diff, files: [] })
  show()
  expect(await screen.findByText('No changes.')).toBeDefined()
  expect(screen.getByText(/0 files, 0 hunks/)).toBeDefined()
})

test('shows the server\'s own message when a request fails', async () => {
  vi.mocked(call).mockRejectedValue(new RpcFailure(-32000, 'no branch or revision named `gone`'))
  show()
  expect((await screen.findByRole('alert')).textContent).toBe('no branch or revision named `gone`')
})

test('tells a browser that is not signed in what to do', async () => {
  vi.mocked(call).mockRejectedValue(new HttpFailure(401, 'Not signed in.'))
  show()
  expect((await screen.findByRole('alert')).textContent).toContain('Open the link that rw serve printed')
})
