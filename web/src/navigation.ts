// Moving through a map: deeper, up, and across (D-19).
//
// A position is a place in the map, and whether its source is shown. The
// four zoom levels follow from it: 0 is the overview, 1 a chapter, 2 a
// sketch, 3 the source of wherever the reader is.
import { type Entry, type Place, entryAt, leaves, placeKey, samePlace } from './mapModel.ts'

export interface Position {
  place: Place
  /** Level 3: the hunks themselves. */
  source: boolean
}

export type Level = 0 | 1 | 2 | 3

export function levelOf(entries: Entry[], position: Position): Level {
  if (position.source) return 3
  return entryAt(entries, position.place)?.depth ?? 0
}

function rootOf(entries: Entry[]): Place {
  return entries[0]!.place
}

/** The position, if its place is in this map; otherwise the overview. */
export function settle(entries: Entry[], position: Position): Position {
  return entryAt(entries, position.place) ? position : { place: rootOf(entries), source: false }
}

/** One step in: to the first chapter or sketch, and from a leaf to its source. */
export function deeper(entries: Entry[], position: Position): Position {
  const entry = entryAt(entries, position.place)
  if (!entry || position.source) return position
  const first = entry.children[0]
  return first ? { place: first, source: false } : entry.depth === 0 ? position : { place: entry.place, source: true }
}

/** One step out: from source to its page, from a sketch to its chapter, from a chapter to the overview. */
export function up(entries: Entry[], position: Position): Position {
  if (position.source) return { place: position.place, source: false }
  const entry = entryAt(entries, position.place)
  return entry?.parent ? { place: entry.parent, source: false } : position
}

/**
 * The breadcrumbs of a position (D-19): the way down to it from the
 * overview. Each place above it, then the place, then its source when that
 * is what is shown. The last is the position itself, and each one before it
 * is where `up` leads from the one after.
 */
export function trail(entries: Entry[], position: Position): Position[] {
  const steps: Position[] = []
  let entry = entryAt(entries, position.place)
  while (entry) {
    steps.unshift({ place: entry.place, source: false })
    entry = entry.parent ? entryAt(entries, entry.parent) : undefined
  }
  if (position.source && steps.length > 0) steps.push({ place: position.place, source: true })
  return steps
}

/**
 * The entries one steps across from a position: at source level, everything
 * with hunks of its own, so that stepping reads the whole change in map
 * order; otherwise the entries at the same depth.
 */
function row(entries: Entry[], position: Position): Entry[] {
  const entry = entryAt(entries, position.place)
  if (!entry) return []
  if (position.source && entry.children.length === 0) return leaves(entries)
  return entries.filter((other) => other.depth === entry.depth)
}

function step(entries: Entry[], position: Position, by: 1 | -1): Position {
  const across = row(entries, position)
  const at = across.findIndex((entry) => samePlace(entry.place, position.place))
  const next = across[at + by]
  return at < 0 || !next ? position : { place: next.place, source: position.source }
}

export function next(entries: Entry[], position: Position): Position {
  return step(entries, position, 1)
}

export function previous(entries: Entry[], position: Position): Position {
  return step(entries, position, -1)
}

/** The position a zoom tab leads to, or undefined when the map has nothing at that level here. */
export function toLevel(entries: Entry[], position: Position, level: Level): Position | undefined {
  const entry = entryAt(entries, position.place)
  if (!entry) return undefined
  if (level === 3) return entry.depth === 0 && entry.children.length === 0 ? undefined : { place: entry.place, source: true }
  if (level === 0) return { place: rootOf(entries), source: false }

  // The chapter the reader is in: this entry, its parent, or the first there is.
  const chapter =
    entry.depth === 1 ? entry : entry.depth === 2 && entry.parent ? entryAt(entries, entry.parent) : entries.find((other) => other.depth === 1)
  if (!chapter) return undefined
  if (level === 1) return { place: chapter.place, source: false }
  const sketch = entry.depth === 2 ? entry.place : chapter.children[0]
  return sketch ? { place: sketch, source: false } : undefined
}

/** A position as the address bar holds it: `#/node/<id>`, `#/unmapped`, with `/source` at level 3. */
export function toHash(position: Position): string {
  return `#/${placeKey(position.place)}${position.source ? '/source' : ''}`
}

/** Reads what `toHash` wrote. Anything else is undefined. */
export function fromHash(hash: string): Position | undefined {
  const parts = hash.replace(/^#\/?/, '').split('/')
  const source = parts.at(-1) === 'source'
  const rest = source ? parts.slice(0, -1) : parts
  if (rest.length === 1 && rest[0] === 'unmapped') return { place: { kind: 'unmapped' }, source }
  if (rest.length === 2 && rest[0] === 'node') {
    try {
      return { place: { kind: 'node', id: decodeURIComponent(rest[1]!) }, source }
    } catch {
      return undefined
    }
  }
  return undefined
}
