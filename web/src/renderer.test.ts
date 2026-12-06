// The renderer must draw exactly RW's hunks (D-12). These tests hand every
// golden diff in fixtures/ to the renderer's parser and compare hunk by hunk.
import { existsSync, readFileSync, readdirSync } from 'node:fs'
import { resolve } from 'node:path'
import { describe, expect, test } from 'vitest'
import { showHidden, splitTerminator } from './display.ts'
import { hasLines } from './patch.ts'
import type { SubjectDiff } from './protocol/generated.ts'
import { toRendererDiff } from './renderer.ts'

// Vitest runs with web/ as its working directory.
const fixtures = `${resolve(process.cwd(), '../fixtures')}/`

const goldens = readdirSync(fixtures, { withFileTypes: true })
  // Only the scripted fixtures have golden files; `real/` holds a manifest.
  .filter((entry) => entry.isDirectory() && existsSync(`${fixtures}${entry.name}/golden/`))
  .flatMap((entry) => {
    const directory = `${fixtures}${entry.name}/golden/`
    return readdirSync(directory).map((name) => ({
      label: `${entry.name}/${name}`,
      diff: JSON.parse(readFileSync(`${directory}${name}`, 'utf8')) as SubjectDiff,
    }))
  })

test('the golden corpus was found', () => {
  expect(goldens.length).toBeGreaterThanOrEqual(10)
})

for (const { label, diff } of goldens) {
  describe(label, () => {
    for (const file of diff.files.filter(hasLines)) {
      const path = file.newPath ?? file.oldPath ?? ''

      test(`${path} keeps its hunks`, () => {
        const rendered = toRendererDiff(file)
        expect(rendered).toBeDefined()
        expect(rendered!.name).toBe(path)

        // The renderer draws the hunks that have lines. A change of mode is a
        // hunk with none, which the page states in words beside the diff.
        const expected = file.hunks
          .filter((hunk) => hunk.lines.length > 0)
          .map((hunk) => ({
            oldStart: hunk.oldStart,
            oldLines: hunk.oldLines,
            newStart: hunk.newStart,
            newLines: hunk.newLines,
            removed: hunk.removed,
            added: hunk.added,
            id: hunk.id,
          }))
        const actual = rendered!.hunks.map((hunk) => ({
          oldStart: hunk.deletionStart,
          oldLines: hunk.deletionCount,
          newStart: hunk.additionStart,
          newLines: hunk.additionCount,
          removed: hunk.deletionLines,
          added: hunk.additionLines,
          id: hunk.hunkContext,
        }))
        expect(actual).toEqual(expected)
      })

      test(`${path} keeps its lines in order`, () => {
        const rendered = toRendererDiff(file)!
        // The renderer stores each side's lines once, context included. It is
        // handed each line without its terminator and with the characters a
        // browser would not draw made visible. (That the page then draws
        // exactly this is checked in a real browser, in e2e/.)
        const strip = (text: string) => text.replace(/\n$/, '')
        const drawn = (text: string) => showHidden(splitTerminator(text).body).text
        const old = file.hunks.flatMap((hunk) =>
          hunk.lines.filter((line) => line.kind !== 'added').map((line) => drawn(line.text)),
        )
        const now = file.hunks.flatMap((hunk) =>
          hunk.lines.filter((line) => line.kind !== 'removed').map((line) => drawn(line.text)),
        )
        expect(rendered.deletionLines.map(strip)).toEqual(old)
        expect(rendered.additionLines.map(strip)).toEqual(now)
      })
    }
  })
}
