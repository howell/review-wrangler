import { expect, test } from 'vitest'
import { entryAt, outline } from './mapModel.ts'
import type { HunkProgress } from './protocol/generated.ts'
import { describeState, progressByHunk, progressOf, scrutinyCalledFor, stateOf } from './review.ts'
import { HUNKS, diff, map } from './testing/sample.ts'

const entries = outline(map)
const hunk = (id: string, accepted: number, total: number, scrutiny?: number): HunkProgress => ({ id, accepted, total, scrutiny })

test('progress adds up lines over the hunks a place holds', () => {
  const byHunk = progressByHunk({
    subject: diff.subject,
    reviewer: 'Ada',
    accepted: 4,
    total: 9,
    unmatched: 0,
    hunks: [hunk(HUNKS.fetchCall, 3, 3, 2), hunk(HUNKS.retry, 1, 3, 2), hunk(HUNKS.fetchLimit, 0, 3)],
  })
  expect(progressOf(byHunk, [HUNKS.fetchCall, HUNKS.retry])).toEqual({ accepted: 4, total: 6 })
  expect(progressOf(byHunk, [HUNKS.fetchLimit])).toEqual({ accepted: 0, total: 3 })
  // A hunk the status does not list counts for nothing.
  expect(progressOf(byHunk, ['h1_ffffffffffffffffffffffffffffffff'])).toEqual({ accepted: 0, total: 0 })
  expect(progressOf(progressByHunk(undefined), [HUNKS.fetchCall])).toEqual({ accepted: 0, total: 0 })
})

test('a place calls for the scrutiny of its risk, and a sketch for its chapter\'s', () => {
  const at = (id: string) => entryAt(entries, { kind: 'node', id })!
  expect(scrutinyCalledFor(entries, at('retry'))).toBe(3)
  expect(scrutinyCalledFor(entries, at('retry-call'))).toBe(3)
  expect(scrutinyCalledFor(entries, at('docs'))).toBe(1)
  expect(scrutinyCalledFor(entries, entryAt(entries, { kind: 'unmapped' })!)).toBe(1)
})

test('a hunk is unread, partly accepted, accepted, or accepted and skimmed', () => {
  const table: [HunkProgress | undefined, number, string, string][] = [
    [undefined, 2, 'unread', 'not accepted'],
    [hunk('a', 0, 3), 2, 'unread', 'not accepted'],
    [hunk('a', 2, 3, 2), 2, 'part', '2 of 3 lines accepted before'],
    [hunk('a', 3, 3, 2), 2, 'accepted', 'accepted, read'],
    [hunk('a', 3, 3, 3), 3, 'accepted', 'accepted, read with care'],
    [hunk('a', 3, 3, 1), 1, 'accepted', 'accepted, skimmed'],
    [hunk('a', 3, 3, 1), 2, 'skimmed', 'accepted, skimmed: this chapter calls for more'],
    [hunk('a', 3, 3, 2), 3, 'skimmed', 'accepted, read: this chapter calls for more'],
  ]
  for (const [progress, calledFor, state, words] of table) {
    expect(stateOf(progress, calledFor)).toBe(state)
    expect(describeState(progress, calledFor)).toBe(words)
  }
})
