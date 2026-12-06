import { expect, test } from 'vitest'
import { type Place, UNMAPPED, outline } from './mapModel.ts'
import { type Position, deeper, fromHash, levelOf, next, previous, settle, toHash, toLevel, trail, up } from './navigation.ts'
import { map } from './testing/sample.ts'

const entries = outline(map)
const node = (id: string): Place => ({ kind: 'node', id })
const at = (id: string, source = false): Position => ({ place: node(id), source })
const unmapped = (source = false): Position => ({ place: UNMAPPED, source })
/** A position in few words, for reading a table of moves. */
const say = (position: Position | undefined) =>
  position === undefined
    ? 'nowhere'
    : `${position.place.kind === 'unmapped' ? 'unmapped' : position.place.id}${position.source ? ' source' : ''}`

test('the level follows from where the reader is', () => {
  expect(levelOf(entries, at('root'))).toBe(0)
  expect(levelOf(entries, at('retry'))).toBe(1)
  expect(levelOf(entries, unmapped())).toBe(1)
  expect(levelOf(entries, at('retry-limit'))).toBe(2)
  expect(levelOf(entries, at('retry', true))).toBe(3)
})

test('deeper, up, next and previous, from every place', () => {
  const moves = (from: Position) =>
    [deeper, up, next, previous].map((move) => say(move(entries, from))).join(' | ')
  //                                     deeper              | up          | next               | previous
  expect(moves(at('root'))).toBe('retry | root | root | root')
  expect(moves(at('retry'))).toBe('retry-call | root | docs | retry')
  expect(moves(at('retry-call'))).toBe('retry-call source | retry | retry-limit | retry-call')
  expect(moves(at('retry-limit'))).toBe('retry-limit source | retry | retry-limit | retry-call')
  // A chapter with no sketches goes straight to its source.
  expect(moves(at('docs'))).toBe('docs source | root | unmapped | retry')
  expect(moves(unmapped())).toBe('unmapped source | root | unmapped | docs')
  // At source level, next and previous read the whole change in map order.
  expect(moves(at('retry-call', true))).toBe('retry-call source | retry-call | retry-limit source | retry-call source')
  expect(moves(at('retry-limit', true))).toBe('retry-limit source | retry-limit | docs source | retry-call source')
  expect(moves(at('docs', true))).toBe('docs source | docs | unmapped source | retry-limit source')
  expect(moves(unmapped(true))).toBe('unmapped source | unmapped | unmapped source | docs source')
  // The source of a chapter with sketches steps to the next chapter's.
  expect(moves(at('retry', true))).toBe('retry source | retry | docs source | retry source')
})

test('the breadcrumbs are the way down from the overview', () => {
  const crumbs = (to: Position) => trail(entries, to).map(say).join(' > ')
  expect(crumbs(at('root'))).toBe('root')
  expect(crumbs(at('retry'))).toBe('root > retry')
  expect(crumbs(at('retry-limit'))).toBe('root > retry > retry-limit')
  expect(crumbs(at('retry-limit', true))).toBe('root > retry > retry-limit > retry-limit source')
  // The source of a chapter with sketches is under the chapter, not under a sketch.
  expect(crumbs(at('retry', true))).toBe('root > retry > retry source')
  expect(crumbs(at('docs', true))).toBe('root > docs > docs source')
  expect(crumbs(unmapped())).toBe('root > unmapped')
  expect(crumbs(unmapped(true))).toBe('root > unmapped > unmapped source')
  // A place the map does not have has no way down to it.
  expect(crumbs(at('nowhere', true))).toBe('')
})

test('a zoom tab leads to that level of where the reader is', () => {
  const tabs = (from: Position) => ([0, 1, 2, 3] as const).map((level) => say(toLevel(entries, from, level))).join(' | ')
  expect(tabs(at('root'))).toBe('root | retry | retry-call | root source')
  expect(tabs(at('retry'))).toBe('root | retry | retry-call | retry source')
  expect(tabs(at('retry-limit'))).toBe('root | retry | retry-limit | retry-limit source')
  expect(tabs(at('retry-limit', true))).toBe('root | retry | retry-limit | retry-limit source')
  // A chapter with no sketches has no level 2.
  expect(tabs(at('docs'))).toBe('root | docs | nowhere | docs source')
  expect(tabs(unmapped())).toBe('root | unmapped | nowhere | unmapped source')
})

test('a map with no chapters has only its overview and its unmapped hunks', () => {
  const starting = outline({ ...map, root: { ...map.root, children: [] } })
  const root: Position = { place: starting[0]!.place, source: false }
  expect(say(deeper(starting, root))).toBe('unmapped')
  expect(say(toLevel(starting, root, 1))).toBe('unmapped')
  expect(say(toLevel(starting, root, 2))).toBe('nowhere')
  const empty = outline({ ...map, unmapped: [], root: { ...map.root, children: [] } })
  expect(say(deeper(empty, root))).toBe('root')
  expect(say(toLevel(empty, root, 3))).toBe('nowhere')
})

test('a position survives the address bar, whatever a node is called', () => {
  for (const position of [at('root'), at('retry-call', true), unmapped(), unmapped(true), at('a/b c#?%é/source')]) {
    expect(fromHash(toHash(position))).toEqual(position)
  }
  expect(toHash(at('retry', true))).toBe('#/node/retry/source')
  expect(toHash(unmapped())).toBe('#/unmapped')
  for (const other of ['', '#', '#/files', '#/node', '#/node/a/b/c', '#/nowhere', '#/node/%E0%A4%A']) {
    expect(fromHash(other), other).toBeUndefined()
  }
})

test('a place this map does not have settles on the overview', () => {
  expect(settle(entries, at('gone', true))).toEqual(at('root'))
  expect(settle(entries, at('docs', true))).toEqual(at('docs', true))
  const tidy = outline({ ...map, unmapped: [] })
  expect(settle(tidy, unmapped())).toEqual(at('root'))
})
