import { expect, test } from 'vitest'
import { describeHunkWithoutLines, describeNoLines, describeSubject, modeFacts, statusLabel } from './describe.ts'
import type { FileDiff, Subject } from './protocol/generated.ts'

const commit = (id: string, name?: string) => ({ id, kind: 'commit' as const, tree: `tree-of-${id}`, name })

test('describes each kind of subject', () => {
  const worktree: Subject = {
    kind: 'worktree',
    base: commit('4cca5290000', 'main'),
    head: { id: '0995132ffff', kind: 'tree', tree: '0995132ffff' },
  }
  expect(describeSubject(worktree)).toBe('Working tree against HEAD (main, 4cca529)')

  const unborn: Subject = { ...worktree, base: { id: '4b825dc', kind: 'tree', tree: '4b825dc' } }
  expect(describeSubject(unborn)).toBe('Working tree of a repository with no commits yet')

  const branch: Subject = { kind: 'branch', base: commit('3bea1cb0000'), head: commit('7e0a93f0000', 'feature') }
  expect(describeSubject(branch)).toBe('feature (7e0a93f) against its merge base 3bea1cb')

  const pr: Subject = { kind: 'pr', pr: 7, base: commit('3bea1cb0000'), head: commit('87073e00000', 'refs/rw/pr/7/head') }
  expect(describeSubject(pr)).toBe('Pull request 7 (87073e0) against its merge base 3bea1cb')

  const snapshot: Subject = {
    kind: 'snapshot',
    snapshot: 3,
    base: commit('4cca5290000'),
    head: commit('9d1e2f30000', 'snapshot:3'),
  }
  expect(describeSubject(snapshot)).toBe(
    'Snapshot 3 of the working tree (9d1e2f3) against the HEAD it was taken from (4cca529)',
  )
  const first: Subject = { ...snapshot, base: { id: '4b825dc', kind: 'tree', tree: '4b825dc' } }
  expect(describeSubject(first)).toBe('Snapshot 3 of the working tree (9d1e2f3), taken before the first commit')
})

test('says why a file has no lines to show', () => {
  const file = (overrides: Partial<FileDiff>): FileDiff => ({
    status: 'modified',
    oldPath: 'a',
    newPath: 'a',
    oldMode: '100644',
    newMode: '100644',
    binary: false,
    hunks: [],
    ...overrides,
  })
  expect(describeNoLines(file({ binary: true }))).toBe('Binary file')
  expect(describeNoLines(file({ tooLarge: true }))).toBe(
    'Too large to diff line by line: over 500,000 lines or 50 MiB',
  )
  expect(describeNoLines(file({ status: 'renamed' }))).toBe('Renamed without changes')
  expect(describeNoLines(file({ status: 'copied' }))).toBe('Copied without changes')
  expect(describeNoLines(file({ status: 'added', oldMode: null }))).toBe('Empty file added')
  expect(describeNoLines(file({ status: 'deleted', newMode: null }))).toBe('Empty file deleted')
  // A change of mode is a hunk of its own, and is described from that hunk.
  expect(describeNoLines(file({ status: 'renamed', newMode: '100755' }))).toBe('Renamed, content unchanged')
  expect(describeNoLines(file({ status: 'copied', newMode: '100755' }))).toBe('Copied, content unchanged')
  const hunk = { id: 'h1_0', oldStart: 0, oldLines: 0, newStart: 0, newLines: 0, removed: 0, added: 0, lines: [] }
  const renamed = file({ status: 'renamed', newMode: '100755' })
  expect(describeHunkWithoutLines(renamed, hunk)).toBe('Renamed, content unchanged')
  expect(describeHunkWithoutLines(renamed, { ...hunk, modeChange: { old: '100644', new: '100755' } })).toBe(
    'Mode changed from 100644 to 100755',
  )

  const a = '1111111111111111111111111111111111111111'
  const b = '2222222222222222222222222222222222222222'
  const submodule = { oldMode: '160000', newMode: '160000', oldBlob: a, newBlob: b }
  expect(describeNoLines(file(submodule))).toBe('Submodule moved from commit 1111111 to 2222222')
  expect(describeNoLines(file({ ...submodule, status: 'added', oldMode: null, oldBlob: null }))).toBe(
    'Submodule added at commit 2222222',
  )
  expect(describeNoLines(file({ ...submodule, status: 'deleted', newMode: null, newBlob: null }))).toBe(
    'Submodule removed; it was at commit 1111111',
  )
})

test('states what a diff of lines cannot: modes and types', () => {
  const file = (overrides: Partial<FileDiff>): FileDiff => ({
    status: 'modified',
    oldMode: '100644',
    newMode: '100644',
    binary: false,
    hunks: [],
    ...overrides,
  })
  expect(modeFacts(file({}))).toEqual([])
  expect(modeFacts(file({ newMode: '100755' }))).toEqual(['mode 100644 → 100755, now executable'])
  expect(modeFacts(file({ oldMode: '100755' }))).toEqual(['mode 100755 → 100644, no longer executable'])
  expect(modeFacts(file({ status: 'added', oldMode: null, newMode: '100755' }))).toEqual(['executable (mode 100755)'])
  expect(modeFacts(file({ status: 'added', oldMode: null }))).toEqual([])
  expect(modeFacts(file({ status: 'added', oldMode: null, newMode: '120000' }))).toEqual([
    'a symbolic link (mode 120000)',
    'the line shown is where the link points',
  ])
  expect(modeFacts(file({ status: 'deleted', oldMode: '120000', newMode: null }))).toEqual([
    'was a symbolic link (mode 120000)',
    'the line shown is where the link points',
  ])
  expect(modeFacts(file({ oldMode: '120000', newMode: '120000' }))).toEqual([
    'a symbolic link (mode 120000)',
    'the line shown is where the link points',
  ])
  expect(modeFacts(file({ status: 'added', oldMode: null, newMode: '160000' }))).toEqual(['a submodule (mode 160000)'])
})

test('labels a rename or copy with its similarity', () => {
  const file: FileDiff = { status: 'renamed', similarity: 68, binary: false, hunks: [] }
  expect(statusLabel(file)).toBe('Renamed, 68% similar')
  expect(statusLabel({ ...file, status: 'copied', similarity: 100 })).toBe('Copied, 100% similar')
  expect(statusLabel({ ...file, status: 'added' })).toBe('Added')
})
