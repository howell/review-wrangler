import { expect, test } from 'vitest'
import {
  UNMAPPED,
  entryAt,
  filesHolding,
  firstWords,
  hunksById,
  label,
  leaves,
  outline,
  parseProse,
  placeKey,
  placeOfEachHunk,
  sameChange,
  totalsOf,
} from './mapModel.ts'
import { HUNKS, aloneMap, deepMap, diff, map } from './testing/sample.ts'

const entries = outline(map)
const at = (id: string) => entryAt(entries, { kind: 'node', id })!

test('the outline numbers each chapter within the one that holds it, and ends with Unmapped', () => {
  expect(entries.map((entry) => [entry.depth, label(entry)])).toEqual([
    [0, 'Overview'],
    [1, '1 Retry logic'],
    [2, '1.1 The call site'],
    [2, '1.2 The limit'],
    [1, '2 Notes'],
    [1, 'Unmapped'],
  ])
  expect(at('retry').children.map(placeKey)).toEqual(['node/retry-call', 'node/retry-limit'])
  expect(at('retry-call').parent).toEqual({ kind: 'node', id: 'retry' })
  expect(entryAt(entries, UNMAPPED)?.parent).toEqual({ kind: 'node', id: 'root' })
})

test('a map is outlined as deep as it goes', () => {
  const deep = outline(deepMap)
  expect(deep.map((entry) => [entry.depth, label(entry)])).toEqual([
    [0, 'Overview'],
    [1, '1 Retry logic'],
    [2, '1.1 The call site'],
    [3, '1.1.1 The request'],
    [3, '1.1.2 The helper'],
    [2, '1.2 The limit'],
    [1, '2 Notes'],
    [1, 'Unmapped'],
  ])
  const call = entryAt(deep, { kind: 'node', id: 'retry-call' })!
  // A chapter that holds chapters has no hunks of its own, and all of theirs.
  expect([call.own, call.hunks]).toEqual([[], [HUNKS.fetchCall, HUNKS.retry]])
  expect(entryAt(deep, { kind: 'node', id: 'call-helper' })!.parent).toEqual({ kind: 'node', id: 'retry-call' })
  expect(leaves(deep).map(label)).toEqual(['1.1.1 The request', '1.1.2 The helper', '1.2 The limit', '2 Notes', 'Unmapped'])
  expect(leaves(deep, { kind: 'node', id: 'retry' }).map(label)).toEqual(['1.1.1 The request', '1.1.2 The helper', '1.2 The limit'])
  expect(placeOfEachHunk(deep).get(HUNKS.retry)?.number).toBe('1.1.2')
})

test('an overview that covers hunks itself is a leaf, with Unmapped beside it', () => {
  const alone = outline(aloneMap)
  expect(alone.map((entry) => [entry.depth, label(entry)])).toEqual([
    [0, 'Overview'],
    [1, 'Unmapped'],
  ])
  const root = alone[0]!
  // Its own hunks are what it covers. Everything under the overview counts the unmapped one too.
  expect(root.own).toEqual([HUNKS.notes, HUNKS.fetchCall, HUNKS.fetchLimit, HUNKS.retry])
  expect(root.hunks).toEqual([...root.own, HUNKS.stray])
  expect(leaves(alone).map(label)).toEqual(['Overview', 'Unmapped'])
  expect(placeOfEachHunk(alone).get(HUNKS.notes)).toBe(root)
  expect(placeOfEachHunk(alone).size).toBe(5)
  // An overview with chapters under it is not a leaf, whatever it claims to cover.
  expect(leaves(entries).map(label)).not.toContain('Overview')
})

test('a map with nothing unmapped has no Unmapped entry', () => {
  const tidy = outline({ ...map, unmapped: [] })
  expect(entryAt(tidy, UNMAPPED)).toBeUndefined()
  expect(tidy.at(-1)?.title).toBe('Notes')
})

test('an entry holds the hunks of everything under it, in map order', () => {
  expect(at('retry-call').hunks).toEqual([HUNKS.fetchCall, HUNKS.retry])
  expect(at('retry').hunks).toEqual([HUNKS.fetchCall, HUNKS.retry, HUNKS.fetchLimit])
  expect(at('root').hunks).toEqual([HUNKS.fetchCall, HUNKS.retry, HUNKS.fetchLimit, HUNKS.notes, HUNKS.stray])
  expect(entryAt(entries, UNMAPPED)?.hunks).toEqual([HUNKS.stray])
})

test('the leaves are what holds hunks of its own', () => {
  expect(leaves(entries).map(label)).toEqual(['1.1 The call site', '1.2 The limit', '2 Notes', 'Unmapped'])
  expect(leaves(entries, { kind: 'node', id: 'retry' }).map(label)).toEqual(['1.1 The call site', '1.2 The limit'])
  expect(leaves(entries, { kind: 'node', id: 'docs' }).map(label)).toEqual(['2 Notes'])
  expect(leaves(entries, UNMAPPED).map(label)).toEqual(['Unmapped'])
})

test('files are cut down to the hunks asked for, in the diff\'s own order', () => {
  const files = filesHolding(diff, at('retry-call').hunks)
  expect(files.map((file) => [file.newPath, file.hunks.map((hunk) => hunk.id)])).toEqual([
    ['src/fetch.rs', [HUNKS.fetchCall]],
    ['src/retry.rs', [HUNKS.retry]],
  ])
  // A hunk the diff does not have is left out, never invented.
  expect(filesHolding(diff, ['h1_ffffffffffffffffffffffffffffffff'])).toEqual([])
  // The diff itself is not changed.
  expect(diff.files[1]!.hunks).toHaveLength(2)
})

test('totals count what an entry holds', () => {
  expect(totalsOf(diff, at('retry').hunks)).toEqual({ files: 2, hunks: 3, added: 6, removed: 3 })
  expect(totalsOf(diff, [])).toEqual({ files: 0, hunks: 0, added: 0, removed: 0 })
})

test('each hunk is found in the diff and in the map', () => {
  expect(hunksById(diff).get(HUNKS.retry)?.file.newPath).toBe('src/retry.rs')
  const places = placeOfEachHunk(entries)
  expect(label(places.get(HUNKS.fetchLimit)!)).toBe('1.2 The limit')
  expect(label(places.get(HUNKS.stray)!)).toBe('Unmapped')
  expect(places.size).toBe(5)
})

test('a map is laid only over the diff of its own two trees', () => {
  expect(sameChange(map, diff)).toBe(true)
  const moved = { ...diff, subject: { ...diff.subject, head: { ...diff.subject.head, tree: 'another-tree' } } }
  expect(sameChange(map, moved)).toBe(false)
})

test('prose is paragraphs of text, code and citations, and nothing else is markup', () => {
  expect(parseProse('One [[c1]] and `two` here.\n\nNext paragraph [[c12]].')).toEqual([
    [
      { kind: 'text', text: 'One ' },
      { kind: 'cite', number: 1 },
      { kind: 'text', text: ' and ' },
      { kind: 'code', text: 'two' },
      { kind: 'text', text: ' here.' },
    ],
    [
      { kind: 'text', text: 'Next paragraph ' },
      { kind: 'cite', number: 12 },
      { kind: 'text', text: '.' },
    ],
  ])
  // A marker inside code is code. HTML and markdown are text.
  expect(parseProse('`[[c1]]` <b>bold</b> **stars** [link](x)')).toEqual([
    [
      { kind: 'code', text: '[[c1]]' },
      { kind: 'text', text: ' <b>bold</b> **stars** [link](x)' },
    ],
  ])
  // Not markers: no number, or not closed.
  expect(parseProse('[[c]] [[cx]] [[c1]')).toEqual([[{ kind: 'text', text: '[[c]] [[cx]] [[c1]' }]])
  expect(parseProse('lone ` backtick')).toEqual([[{ kind: 'text', text: 'lone ` backtick' }]])
  expect(parseProse('  \n\n \n')).toEqual([])
})

test('a card shows the first paragraph without its markers', () => {
  expect(firstWords(map.root)).toBe('A fetch is tried three times.')
  expect(firstWords(at('retry').node!)).toBe('Fetching goes through retry.')
  expect(firstWords({ ...map.root, body: [] })).toBe('')
})
