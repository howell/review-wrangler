import { expect, test } from 'vitest'
import { anchorForHunk } from './Comments.tsx'
import type { FileDiff, Hunk } from './protocol/generated.ts'

const line = (kind: 'context' | 'added' | 'removed', oldLine: number | undefined, newLine: number | undefined, text: string) => ({
  kind,
  oldLine,
  newLine,
  text,
})

function fileWith(hunk: Hunk, overrides: Partial<FileDiff> = {}): FileDiff {
  return {
    status: 'modified',
    oldPath: 'a.rs',
    newPath: 'a.rs',
    oldBlob: 'old',
    newBlob: 'new',
    binary: false,
    hunks: [hunk],
    ...overrides,
  }
}

const hunk = (lines: Hunk['lines']): Hunk => ({
  id: 'h1_00000000000000000000000000000001',
  oldStart: 1,
  oldLines: lines.filter((each) => each.kind !== 'added').length,
  newStart: 1,
  newLines: lines.filter((each) => each.kind !== 'removed').length,
  added: lines.filter((each) => each.kind === 'added').length,
  removed: lines.filter((each) => each.kind === 'removed').length,
  lines,
})

test('a hunk that adds lines is anchored at head, from its first added line to its last', () => {
  const edited = hunk([
    line('context', 1, 1, 'one\n'),
    line('removed', 2, undefined, 'two\n'),
    line('added', undefined, 2, 'TWO\n'),
    line('context', 3, 3, 'three\n'),
    line('added', undefined, 4, 'four\r\n'),
    line('context', 4, 5, 'five\n'),
  ])
  // The unchanged line between the two edits is part of the span, and of the quote.
  expect(anchorForHunk(fileWith(edited), edited)).toEqual({
    file: 'a.rs',
    side: 'head',
    blobSha: 'new',
    range: [2, 4],
    quote: 'TWO\nthree\nfour',
  })
})

test('a hunk that only removes is anchored at base', () => {
  const removal = hunk([
    line('context', 1, 1, 'one\n'),
    line('removed', 2, undefined, 'two\n'),
    line('removed', 3, undefined, 'three'),
  ])
  expect(anchorForHunk(fileWith(removal, { status: 'deleted', newPath: undefined, newBlob: undefined }), removal)).toEqual({
    file: 'a.rs',
    side: 'base',
    blobSha: 'old',
    range: [2, 3],
    quote: 'two\nthree',
  })
})

test('a hunk with no lines, or in a file whose name is not exact, has no anchor', () => {
  const none = hunk([])
  expect(anchorForHunk(fileWith(none), none)).toBeUndefined()
  const edited = hunk([line('added', undefined, 1, 'x\n')])
  expect(anchorForHunk(fileWith(edited, { pathLossy: true }), edited)).toBeUndefined()
})
