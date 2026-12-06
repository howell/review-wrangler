import { expect, test } from 'vitest'
import { type Place, UNMAPPED, outline } from './mapModel.ts'
import {
  type Position,
  deeper,
  deepestLevel,
  fromHash,
  levelOf,
  next,
  previous,
  settle,
  toHash,
  toLevel,
  toggleSource,
  trail,
  up,
} from './navigation.ts'
import { aloneMap, deepMap, map } from './testing/sample.ts'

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
  // The source is below every place and is not a level: the reader is still at the chapter.
  expect(levelOf(entries, at('retry', true))).toBe(1)
  expect(deepestLevel(entries)).toBe(2)
  expect(deepestLevel(outline(deepMap))).toBe(3)
  expect(deepestLevel(outline(aloneMap))).toBe(1)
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

test('a digit leads to that level on the way through where the reader is', () => {
  const levels = (from: Position) => [0, 1, 2, 3].map((level) => say(toLevel(entries, from, level))).join(' | ')
  // Below the reader's place, the first chapter at each step down. This map has no level 3.
  expect(levels(at('root'))).toBe('root | retry | retry-call | nowhere')
  expect(levels(at('retry'))).toBe('root | retry | retry-call | nowhere')
  // Above it, the place at that level that holds it.
  expect(levels(at('retry-limit'))).toBe('root | retry | retry-limit | nowhere')
  // From source, a level leads to that place's words.
  expect(levels(at('retry-limit', true))).toBe('root | retry | retry-limit | nowhere')
  // A chapter that holds no chapters has no level 2.
  expect(levels(at('docs'))).toBe('root | docs | nowhere | nowhere')
  expect(levels(unmapped())).toBe('root | unmapped | nowhere | nowhere')
  expect(toLevel(entries, at('retry'), -1)).toBeUndefined()
  expect(toLevel(entries, at('retry'), 1.5)).toBeUndefined()
})

test('the source of any place is one switch away, and its words one more', () => {
  const switched = (from: Position) => say(toggleSource(entries, from))
  expect(switched(at('root'))).toBe('root source')
  expect(switched(at('retry'))).toBe('retry source')
  expect(switched(at('retry-limit'))).toBe('retry-limit source')
  expect(switched(unmapped())).toBe('unmapped source')
  expect(switched(at('retry', true))).toBe('retry')
  expect(switched(unmapped(true))).toBe('unmapped')
  expect(switched(at('nowhere'))).toBe('nowhere')
})

test('a map three levels deep is moved through like any other', () => {
  const deep = outline(deepMap)
  const moves = (from: Position) => [deeper, up, next, previous].map((move) => say(move(deep, from))).join(' | ')
  //                                          deeper               | up         | next          | previous
  expect(moves(at('retry-call'))).toBe('call-request | retry | retry-limit | retry-call')
  expect(moves(at('call-request'))).toBe('call-request source | retry-call | call-helper | call-request')
  expect(moves(at('call-helper'))).toBe('call-helper source | retry-call | call-helper | call-request')
  // Where source is shown, stepping reads every leaf in map order, whatever level each is at.
  expect(moves(at('call-helper', true))).toBe('call-helper source | call-helper | retry-limit source | call-request source')
  expect(moves(at('retry-limit', true))).toBe('retry-limit source | retry-limit | docs source | call-helper source')

  const crumbs = (to: Position) => trail(deep, to).map(say).join(' > ')
  expect(crumbs(at('call-helper', true))).toBe('root > retry > retry-call > call-helper > call-helper source')

  const levels = (from: Position) => [0, 1, 2, 3, 4].map((level) => say(toLevel(deep, from, level))).join(' | ')
  expect(levels(at('root'))).toBe('root | retry | retry-call | call-request | nowhere')
  expect(levels(at('call-helper'))).toBe('root | retry | retry-call | call-helper | nowhere')
  expect(levels(at('retry-limit'))).toBe('root | retry | retry-limit | nowhere | nowhere')
  expect(levelOf(deep, at('call-helper'))).toBe(3)
})

test('a map that is the overview alone: its source is one step in, then what it leaves unmapped', () => {
  const alone = outline(aloneMap)
  const root = at('root')
  // Deeper goes to what is under the overview, which is only Unmapped. Its own hunks are its source.
  expect(say(deeper(alone, root))).toBe('unmapped')
  expect(say(toggleSource(alone, root))).toBe('root source')
  expect(say(next(alone, at('root', true)))).toBe('unmapped source')
  expect(say(previous(alone, unmapped(true)))).toBe('root source')
  // With nothing unmapped, Deeper is the source.
  const whole = outline({ ...aloneMap, unmapped: [] })
  expect(say(deeper(whole, root))).toBe('root source')
  expect(say(up(whole, at('root', true)))).toBe('root')
  expect(say(toLevel(whole, root, 1))).toBe('nowhere')
})

test('a map with no chapters has only its overview and its unmapped hunks', () => {
  const starting = outline({ ...map, root: { ...map.root, children: [] } })
  const root: Position = { place: starting[0]!.place, source: false }
  expect(say(deeper(starting, root))).toBe('unmapped')
  expect(say(toLevel(starting, root, 1))).toBe('unmapped')
  expect(say(toLevel(starting, root, 2))).toBe('nowhere')
  expect(say(toggleSource(starting, root))).toBe('root source')
  // With no hunk at all there is nowhere to go, and no source to show.
  const empty = outline({ ...map, unmapped: [], root: { ...map.root, children: [] } })
  expect(say(deeper(empty, root))).toBe('root')
  expect(say(toggleSource(empty, root))).toBe('nowhere')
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
