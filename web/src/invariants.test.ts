// Invariants of what the page is handed to draw, checked on generated input
// (Testing RW itself → Invariants). fast-check looks for a counterexample to
// each statement.
import fc from 'fast-check'
import { expect, test } from 'vitest'
import { showHidden, splitTerminator } from './display.ts'
import { filesHolding, leaves, outline, parseProse, placeOfEachHunk } from './mapModel.ts'
import { type Position, deeper, deepestLevel, fromHash, next, previous, toHash, toLevel, toggleSource, trail, up } from './navigation.ts'
import type { DiffLine, FileDiff, MapNode, RwMap, SubjectDiff } from './protocol/generated.ts'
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

// --- Maps --------------------------------------------------------------------

/** A change of some files, and a map that places its hunks in any shape the format allows. */
const mappedChange = fc
  .record({
    // How many hunks each file has.
    files: fc.array(fc.integer({ min: 1, max: 4 }), { minLength: 1, maxLength: 5 }),
    // For each hunk in turn, where it goes: unmapped, or down a path of chapters, one to
    // five levels deep. A map is as deep as its change needs (D-19).
    placing: fc.array(
      fc.record({
        unmapped: fc.boolean(),
        path: fc.array(fc.integer({ min: 0, max: 2 }), { minLength: 1, maxLength: 5 }),
      }),
      { minLength: 20, maxLength: 20 },
    ),
    // One map in six is the overview alone: the root covers what is not unmapped.
    alone: fc.integer({ min: 0, max: 5 }).map((roll) => roll === 0),
    ids: fc.array(fc.string({ maxLength: 12 }), { minLength: 16, maxLength: 16 }),
  })
  .map(({ files, placing, alone, ids }) => {
    let count = 0
    const hunkId = () => `h1_${(count++).toString(16).padStart(32, '0')}`
    const diff: SubjectDiff = {
      hunkFormat: 'h1',
      subject: { kind: 'branch', base: { id: 'b', kind: 'commit', tree: 'bt' }, head: { id: 'h', kind: 'commit', tree: 'ht' } },
      files: files.map((hunks, index) => ({
        status: 'modified' as const,
        oldPath: `f${index}`,
        newPath: `f${index}`,
        binary: false,
        hunks: Array.from({ length: hunks }, () => ({
          id: hunkId(),
          oldStart: 1,
          oldLines: 0,
          newStart: 1,
          newLines: 1,
          removed: 0,
          added: 1,
          lines: [{ kind: 'added' as const, newLine: 1, text: 'x\n' }],
        })),
      })),
    }
    // Node IDs may be any text, awkward ones included, as long as they differ.
    let made = 0
    const node = (level: number): MapNode => {
      const index = made++
      return {
        id: `${ids[index % ids.length] ?? ''}#${index}`, level, kind: 'chapter', title: `node ${index}`, body: [], cites: [], covers: [], children: [],
      }
    }
    // The chapters made so far, by the path that leads to each, and the hunks sent down that path.
    interface Made {
      node: MapNode
      under: Map<number, Made>
      sent: string[]
    }
    const root: Made = {
      node: { id: 'root#', level: 0, kind: 'summary', title: 'root', body: [], cites: [], covers: [], children: [] },
      under: new Map(),
      sent: [],
    }
    const unmapped: string[] = []
    diff.files.flatMap((file) => file.hunks).forEach((hunk, index) => {
      const { unmapped: out, path } = placing[index % placing.length]!
      if (out) return void unmapped.push(hunk.id)
      let at = root
      for (const step of alone ? [] : path) {
        let below = at.under.get(step)
        if (!below) at.under.set(step, (below = { node: node(at.node.level + 1), under: new Map(), sent: [] }))
        at = below
      }
      at.sent.push(hunk.id)
    })
    // Only a leaf covers hunks: what was sent to a chapter that holds chapters goes on to the first leaf under it.
    const finish = (at: Made, inherited: string[]): MapNode => {
      const mine = [...inherited, ...at.sent]
      const below = [...at.under.entries()].sort(([a], [b]) => a - b).map(([, each]) => each)
      if (below.length === 0) at.node.covers = mine
      else at.node.children = below.map((each, index) => finish(each, index === 0 ? mine : []))
      return at.node
    }
    const map: RwMap = {
      format: 'rw-map/0',
      hunkFormat: 'h1',
      subject: { baseTree: 'bt', headTree: 'ht', base: 'b', head: 'h' },
      provenance: { authors: [{ kind: 'person', name: 'Ada' }], rwVersion: '0', createdAt: 't' },
      root: finish(root, []),
      unmapped,
      claims: [],
    }
    return { diff, map }
  })

test('the generated maps are of every shape: deep ones, shallow ones, and the overview alone', () => {
  // What the properties below are worth depends on this.
  const shapes = fc.sample(mappedChange, 300).map(({ map }) => {
    const entries = outline(map)
    return { deepest: deepestLevel(entries), alone: map.root.covers.length > 0, chapters: map.root.children.length }
  })
  expect(shapes.some((shape) => shape.deepest >= 4)).toBe(true)
  expect(shapes.some((shape) => shape.deepest === 1 && shape.chapters > 0)).toBe(true)
  expect(shapes.some((shape) => shape.alone)).toBe(true)
  expect(shapes.every((shape) => !(shape.alone && shape.chapters > 0))).toBe(true)
})

test('across its leaves and Unmapped, a map view holds every hunk of the change exactly once', () => {
  fc.assert(
    fc.property(mappedChange, ({ diff, map }) => {
      const entries = outline(map)
      const all = diff.files.flatMap((file) => file.hunks.map((hunk) => hunk.id))
      const shown = leaves(entries).flatMap((leaf) =>
        filesHolding(diff, leaf.own).flatMap((file) => file.hunks.map((hunk) => hunk.id)),
      )
      expect([...shown].sort()).toEqual([...all].sort())
      // The overview's own count is the same set, and every hunk has one place.
      expect([...entries[0]!.hunks].sort()).toEqual([...all].sort())
      expect(placeOfEachHunk(entries).size).toBe(all.length)
    }),
  )
})

test('stepping through the source reads every leaf once, in map order, and back again', () => {
  fc.assert(
    fc.property(mappedChange, ({ map }) => {
      const entries = outline(map)
      const order = leaves(entries)
      if (order.length === 0) return
      let position: Position = { place: order[0]!.place, source: true }
      const forward = [position]
      for (;;) {
        const to = next(entries, position)
        if (to === position) break
        forward.push(to)
        position = to
      }
      expect(forward.map((at) => at.place)).toEqual(order.map((leaf) => leaf.place))
      const backward = [position]
      for (;;) {
        const to = previous(entries, position)
        if (to === position) break
        backward.push(to)
        position = to
      }
      expect(backward.map((at) => at.place)).toEqual([...order].reverse().map((leaf) => leaf.place))
    }),
  )
})

test('from any place: deeper then up comes back, and the address bar round-trips', () => {
  fc.assert(
    fc.property(mappedChange, fc.boolean(), fc.nat(), ({ map }, source, pick) => {
      const entries = outline(map)
      const entry = entries[pick % entries.length]!
      const position: Position = { place: entry.place, source }
      expect(fromHash(toHash(position))).toEqual(position)
      const inward = deeper(entries, position)
      if (inward !== position) expect(up(entries, inward).place).toEqual(position.place)
      // A move never leaves the map.
      for (const move of [deeper, up, next, previous]) {
        const to = move(entries, position)
        expect(entries.some((other) => JSON.stringify(other.place) === JSON.stringify(to.place))).toBe(true)
      }
    }),
  )
})

test('from any place: the breadcrumbs are the places up passes through, the other way round', () => {
  fc.assert(
    fc.property(mappedChange, fc.boolean(), fc.nat(), ({ map }, source, pick) => {
      const entries = outline(map)
      const entry = entries[pick % entries.length]!
      const position: Position = { place: entry.place, source }
      // Up, again and again, until it leads nowhere new.
      const climbed: Position[] = [position]
      for (;;) {
        const from = climbed[climbed.length - 1]!
        const to = up(entries, from)
        if (JSON.stringify(to) === JSON.stringify(from)) break
        climbed.push(to)
      }
      expect(trail(entries, position)).toEqual(climbed.reverse())
      // It starts at the overview and ends where the reader is.
      expect(trail(entries, position)[0]).toEqual({ place: entries[0]!.place, source: false })
    }),
  )
})

test('from any place: a digit leads to the place at that level on one line with the reader, and the source is one switch away', () => {
  fc.assert(
    fc.property(mappedChange, fc.boolean(), fc.nat(), ({ map }, source, pick) => {
      const entries = outline(map)
      const entry = entries[pick % entries.length]!
      const position: Position = { place: entry.place, source }
      const way = trail(entries, { place: entry.place, source: false })
      for (let level = 0; level <= deepestLevel(entries) + 1; level += 1) {
        const to = toLevel(entries, position, level)
        if (level <= entry.depth) {
          // At or above the reader: the place at that level on the reader's own breadcrumbs.
          expect(to).toEqual(way[level])
        } else if (to) {
          // Below: a place at that level whose breadcrumbs pass through where the reader is.
          const down = trail(entries, to)
          expect(down).toHaveLength(level + 1)
          expect(down.slice(0, way.length)).toEqual(way)
        } else {
          // Nowhere, only when the first chapters under the reader stop short of that level.
          let at = entry
          while (at.children[0]) at = entries.find((other) => JSON.stringify(other.place) === JSON.stringify(at.children[0]))!
          expect(at.depth).toBeLessThan(level)
        }
      }
      // The switch changes whether source is shown, never the place, and twice is back where one was.
      const switched = toggleSource(entries, position)
      if (switched) {
        expect(switched).toEqual({ place: position.place, source: !source })
        expect(toggleSource(entries, switched)).toEqual(position)
      } else {
        // Only an overview with nothing under it and nothing of its own has no source.
        expect([entry.depth, entry.hunks.length, source]).toEqual([0, 0, false])
      }
    }),
  )
})

test('prose loses no text: its segments put back together are what was written', () => {
  const piece = fc.oneof(
    fc.string({ maxLength: 12 }),
    fc.constantFrom('`code`', '[[c1]]', '[[c12]]', '[[c]]', '`', '[[', ']]', '<b>', '\n', ' '),
  )
  fc.assert(
    fc.property(fc.array(piece, { maxLength: 12 }), (pieces) => {
      // One paragraph: no blank line inside it. A run of blank lines is taken
      // out whole: taking them out a pair of line feeds at a time leaves one
      // behind when there are three.
      const written = pieces.join('').replace(/\n(?:[ \t]*\n)+/g, '\n')
      const back = parseProse(written)
        .flat()
        .map((segment) =>
          segment.kind === 'text' ? segment.text : segment.kind === 'code' ? `\`${segment.text}\`` : `[[c${segment.number}]]`,
        )
        .join('')
      if (written.trim() === '') expect(back).toBe('')
      // A marker's number is read as a number, so `[[c007]]` comes back as `[[c7]]`.
      else expect(back).toBe(written.replace(/\[\[c0*(\d+)\]\]/g, (_, digits: string) => `[[c${Number(digits)}]]`))
    }),
    // Found by this test: three line feeds in a row got past the line above as a blank line.
    { examples: [[['`code`', '\n', '\n', '\n']], [['a', '\n', ' ', '\n', '\n', 'b']]] },
  )
})
