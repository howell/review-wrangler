import { describe, expect, test } from 'vitest'
import { countLines, displayPath, fileToPatch, hasCarriageReturns, hasLines } from './patch.ts'
import type { DiffLine, FileDiff, Hunk } from './protocol/generated.ts'

const line = (kind: DiffLine['kind'], text: string): DiffLine => ({ kind, text })

function hunk(id: string, header: [number, number, number, number], lines: DiffLine[]): Hunk {
  const [oldStart, oldLines, newStart, newLines] = header
  return {
    id,
    oldStart,
    oldLines,
    newStart,
    newLines,
    added: lines.filter((l) => l.kind === 'added').length,
    removed: lines.filter((l) => l.kind === 'removed').length,
    lines,
  }
}

function file(overrides: Partial<FileDiff>): FileDiff {
  return {
    status: 'modified',
    oldPath: 'src/a.txt',
    newPath: 'src/a.txt',
    binary: false,
    hunks: [],
    ...overrides,
  }
}

describe('fileToPatch', () => {
  test('writes each hunk with its ID after the header', () => {
    const patch = fileToPatch(
      file({
        hunks: [
          hunk('h1_aaaa', [2, 3, 2, 4], [
            line('context', 'two\n'),
            line('removed', 'three\n'),
            line('added', 'THREE\n'),
            line('added', 'three and a half\n'),
            line('context', 'four\n'),
          ]),
          hunk('h1_bbbb', [20, 1, 21, 1], [line('removed', 'old\n'), line('added', 'new\n')]),
        ],
      }),
    )
    expect(patch).toBe(
      [
        'diff --git a/file b/file',
        '--- a/file',
        '+++ b/file',
        '@@ -2,3 +2,4 @@ h1_aaaa',
        ' two',
        '-three',
        '+THREE',
        '+three and a half',
        ' four',
        '@@ -20 +21 @@ h1_bbbb',
        '-old',
        '+new',
        '',
      ].join('\n'),
    )
  })

  test('names /dev/null for the side an added or deleted file lacks', () => {
    const added = fileToPatch(
      file({ status: 'added', oldPath: null, hunks: [hunk('h1_a', [0, 0, 1, 1], [line('added', 'new\n')])] }),
    )
    expect(added).toContain('--- /dev/null\n+++ b/file\n@@ -0,0 +1 @@ h1_a\n+new\n')

    const deleted = fileToPatch(
      file({ status: 'deleted', newPath: undefined, hunks: [hunk('h1_d', [1, 1, 0, 0], [line('removed', 'old\n')])] }),
    )
    expect(deleted).toContain('--- a/file\n+++ /dev/null\n@@ -1 +0,0 @@ h1_d\n-old\n')
  })

  test('marks a last line that has no newline', () => {
    const patch = fileToPatch(
      file({ hunks: [hunk('h1_n', [1, 2, 1, 2], [line('context', 'first\n'), line('removed', 'last\n'), line('added', 'last')])] }),
    )
    expect(patch.endsWith(' first\n-last\n+last\n\\ No newline at end of file\n')).toBe(true)
  })

  test('never puts a real path in the patch', () => {
    const awkward = 'dir with spaces/"quoted" b/name.txt'
    const patch = fileToPatch(
      file({ oldPath: awkward, newPath: awkward, hunks: [hunk('h1_p', [1, 1, 1, 1], [line('removed', 'a\n'), line('added', 'b\n')])] }),
    )
    expect(patch).not.toContain('quoted')
    expect(displayPath(file({ oldPath: awkward, newPath: awkward }))).toBe(awkward)
  })

  test('leaves out hunks that have no lines', () => {
    const rename = file({ status: 'renamed', oldPath: 'old.txt', newPath: 'new.txt', hunks: [hunk('h1_r', [0, 0, 0, 0], [])] })
    expect(hasLines(rename)).toBe(false)
    expect(fileToPatch(rename)).toBe('diff --git a/file b/file\n--- a/file\n+++ b/file\n')
  })
})

describe('summaries', () => {
  const files = [
    file({ hunks: [hunk('h1_1', [1, 1, 1, 2], [line('removed', 'a\n'), line('added', 'b\n'), line('added', 'c\n')])] }),
    file({ status: 'renamed', oldPath: 'x', newPath: 'y', hunks: [hunk('h1_2', [0, 0, 0, 0], [])] }),
  ]

  test('counts lines and hunks, including hunks with no lines', () => {
    expect(countLines(files)).toEqual({ added: 2, removed: 1, hunks: 2 })
  })

  test('shows the head path, or the base path of a deleted file', () => {
    expect(displayPath(file({ oldPath: 'old', newPath: 'new' }))).toBe('new')
    expect(displayPath(file({ status: 'deleted', oldPath: 'gone', newPath: null }))).toBe('gone')
  })

  test('notices CRLF only on changed lines', () => {
    const crlf = file({ hunks: [hunk('h1_c', [1, 1, 1, 1], [line('removed', 'a\n'), line('added', 'a\r\n')])] })
    const contextOnly = file({ hunks: [hunk('h1_c', [1, 2, 1, 2], [line('context', 'a\r\n'), line('removed', 'b\n'), line('added', 'c\n')])] })
    expect(hasCarriageReturns(crlf)).toBe(true)
    expect(hasCarriageReturns(contextOnly)).toBe(false)
  })
})
