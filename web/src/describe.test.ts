import { expect, test } from 'vitest'
import { describeNoLines, describeSubject, statusLabel } from './describe.ts'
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
  expect(describeNoLines(file({ status: 'renamed' }))).toBe('Renamed without changes')
  expect(describeNoLines(file({ status: 'copied' }))).toBe('Copied without changes')
  expect(describeNoLines(file({ status: 'added', oldMode: null }))).toBe('Empty file added')
  expect(describeNoLines(file({ status: 'deleted', newMode: null }))).toBe('Empty file deleted')
  expect(describeNoLines(file({ newMode: '100755' }))).toBe('Mode changed from 100644 to 100755')
  expect(describeNoLines(file({ oldMode: '160000', newMode: '160000' }))).toBe('Submodule moved to another commit')
})

test('labels a rename or copy with its similarity', () => {
  const file: FileDiff = { status: 'renamed', similarity: 68, binary: false, hunks: [] }
  expect(statusLabel(file)).toBe('Renamed, 68% similar')
  expect(statusLabel({ ...file, status: 'copied', similarity: 100 })).toBe('Copied, 100% similar')
  expect(statusLabel({ ...file, status: 'added' })).toBe('Added')
})
