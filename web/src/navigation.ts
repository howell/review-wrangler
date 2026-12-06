// Moving through a map: deeper, up, and across (D-19).
//
// A position is a place in the map, and whether its source is shown. A map
// is as deep as its change needs: the overview is level 0, a chapter is one
// level below whatever holds it, and the source is below every place.
import { type Entry, type Place, entryAt, isLeaf, leaves, placeKey, samePlace } from './mapModel.ts'

export interface Position {
  place: Place
  /** The hunks themselves, of this place and of everything under it. */
  source: boolean
}

/** How deep the reader's place is: 0 at the overview. */
export function levelOf(entries: Entry[], position: Position): number {
  return entryAt(entries, position.place)?.depth ?? 0
}

/** The deepest level any place of the map is at. */
export function deepestLevel(entries: Entry[]): number {
  return entries.reduce((deepest, entry) => Math.max(deepest, entry.depth), 0)
}

function rootOf(entries: Entry[]): Place {
  return entries[0]!.place
}

/** The position, if its place is in this map; otherwise the overview. */
export function settle(entries: Entry[], position: Position): Position {
  return entryAt(entries, position.place) ? position : { place: rootOf(entries), source: false }
}

/** One step in: to the first chapter under a place, and from a leaf to its source. */
export function deeper(entries: Entry[], position: Position): Position {
  const entry = entryAt(entries, position.place)
  if (!entry || position.source) return position
  const first = entry.children[0]
  if (first) return { place: first, source: false }
  // An overview with nothing under it and no hunks of its own has no source to show.
  return isLeaf(entry) ? { place: entry.place, source: true } : position
}

/** One step out: from source to its page, and from a chapter to whatever holds it. */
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
  if (position.source && isLeaf(entry)) return leaves(entries)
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

/**
 * The place at a level on the reader's own way down: above where the reader
 * is, the place at that level that holds it; below, the first chapter under
 * it at each step. Undefined when the map has nothing at that level here.
 */
export function toLevel(entries: Entry[], position: Position, level: number): Position | undefined {
  let entry = entryAt(entries, position.place)
  if (!entry || !Number.isInteger(level) || level < 0) return undefined
  while (entry.depth > level) {
    const above: Entry | undefined = entry.parent && entryAt(entries, entry.parent)
    if (!above) return undefined
    entry = above
  }
  while (entry.depth < level) {
    const first: Place | undefined = entry.children[0]
    const below: Entry | undefined = first && entryAt(entries, first)
    if (!below) return undefined
    entry = below
  }
  return { place: entry.place, source: false }
}

/**
 * The source of the place the reader is at, or its words again when the
 * source is what is shown. Undefined for an overview with nothing under it
 * and no hunks of its own, which has no source.
 */
export function toggleSource(entries: Entry[], position: Position): Position | undefined {
  const entry = entryAt(entries, position.place)
  if (!entry) return undefined
  if (position.source) return { place: entry.place, source: false }
  return entry.depth === 0 && entry.children.length === 0 && !isLeaf(entry) ? undefined : { place: entry.place, source: true }
}

/** A position as the address bar holds it: `#/node/<id>`, `#/unmapped`, with `/source` when the source is shown. */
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
