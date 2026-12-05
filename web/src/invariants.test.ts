// Invariants of what the page is handed to draw, checked on generated input
// (Testing RW itself → Invariants). fast-check looks for a counterexample to
// each statement.
import fc from 'fast-check'
import { expect, test } from 'vitest'
import { showHidden, splitTerminator } from './display.ts'
import type { DiffLine, FileDiff } from './protocol/generated.ts'
import { toRendererDiff } from './renderer.ts'

/**
 * Whether a code point is one the page must never draw as itself. Written out
 * from the specification's ranges, not taken from display.ts.
 */
function mustBeShown(code: number): boolean {
  if (code === 0x09) return false
  if (code <= 0x1f || (code >= 0x7f && code <= 0x9f)) return true
  if ([0x061c, 0x200e, 0x200f, 0x200b, 0x2060, 0xfeff, 0x2028, 0x2029].includes(code)) return true
  return (code >= 0x202a && code <= 0x202e) || (code >= 0x2066 && code <= 0x2069)
}

const codes = (text: string) => [...text].map((character) => character.codePointAt(0) ?? 0)

/** Text with the troublesome characters far more common than in real files. */
const awkward = fc.string({
  unit: fc.oneof(
    { weight: 6, arbitrary: fc.string({ unit: 'binary', minLength: 1, maxLength: 1 }) },
    {
      weight: 3,
      arbitrary: fc.constantFrom('\r', '\0', '\x1b', '\x7f', '\u009b', '‮', '⁦', '​', ' ', '﻿', '\t'),
    },
  ),
  maxLength: 40,
})

/** Lines that look like the patch syntax the renderer parses. */
const patchLike = fc.constantFrom(
  '@@ -1,3 +1,4 @@',
  'diff --git a/x b/x',
  '--- a/x',
  '+++ b/x',
  '\\ No newline at end of file',
  '-- ',
  'index 0000000..1111111 100644',
  '',
  ' ',
  '+',
  '-',
)

/** A line's text without its terminator. It never holds a line feed. */
const body = fc
  .oneof({ weight: 3, arbitrary: awkward }, { weight: 2, arbitrary: patchLike }, { weight: 2, arbitrary: fc.string({ maxLength: 30 }) })
  .map((text) => text.replaceAll('\n', ' '))

const terminator = fc.constantFrom('\n', '\n', '\n', '\r\n')

test('whatever a line holds, the page is handed nothing it must not draw', () => {
  fc.assert(
    fc.property(awkward, (text) => {
      const shown = showHidden(text)
      expect(codes(shown.text).some(mustBeShown)).toBe(false)
      expect(shown.hidden).toBe(codes(text).filter(mustBeShown).length)
    }),
    { numRuns: 500 },
  )
})

test('text with nothing to hide is handed over unchanged', () => {
  fc.assert(
    fc.property(fc.string({ unit: 'grapheme', maxLength: 40 }), (text) => {
      fc.pre(!codes(text).some(mustBeShown))
      expect(showHidden(text)).toEqual({ text, hidden: 0 })
    }),
  )
})

test('no content can make the renderer see other lines than RW gave it', () => {
  // One hunk: some context, some removed lines, some added lines, more context.
  const lines = fc.record({
    before: fc.array(fc.tuple(body, terminator), { maxLength: 3 }),
    removed: fc.array(fc.tuple(body, terminator), { maxLength: 4 }),
    added: fc.array(fc.tuple(body, terminator), { maxLength: 4 }),
    after: fc.array(fc.tuple(body, terminator), { maxLength: 3 }),
  })
  fc.assert(
    fc.property(lines, ({ before, removed, added, after }) => {
      fc.pre(removed.length + added.length > 0)
      const text = ([content, end]: [string, string]) => content + end
      let oldLine = 1
      let newLine = 1
      const hunkLines: DiffLine[] = [
        ...before.map((line) => ({ kind: 'context' as const, text: text(line), oldLine: oldLine++, newLine: newLine++ })),
        ...removed.map((line) => ({ kind: 'removed' as const, text: text(line), oldLine: oldLine++ })),
        ...added.map((line) => ({ kind: 'added' as const, text: text(line), newLine: newLine++ })),
        ...after.map((line) => ({ kind: 'context' as const, text: text(line), oldLine: oldLine++, newLine: newLine++ })),
      ]
      const oldLines = oldLine - 1
      const newLines = newLine - 1
      const file: FileDiff = {
        status: 'modified',
        oldPath: 'f',
        newPath: 'f',
        binary: false,
        hunks: [
          {
            id: 'h1_00000000000000000000000000000000',
            oldStart: oldLines === 0 ? 0 : 1,
            oldLines,
            newStart: newLines === 0 ? 0 : 1,
            newLines,
            removed: removed.length,
            added: added.length,
            lines: hunkLines,
          },
        ],
      }

      const rendered = toRendererDiff(file)
      expect(rendered).toBeDefined()
      expect(rendered!.hunks).toHaveLength(1)
      const drawn = (line: DiffLine) => showHidden(splitTerminator(line.text).body).text
      const strip = (line: string) => line.replace(/\n$/, '')
      expect(rendered!.deletionLines.map(strip)).toEqual(hunkLines.filter((line) => line.kind !== 'added').map(drawn))
      expect(rendered!.additionLines.map(strip)).toEqual(hunkLines.filter((line) => line.kind !== 'removed').map(drawn))
    }),
    { numRuns: 500 },
  )
})
