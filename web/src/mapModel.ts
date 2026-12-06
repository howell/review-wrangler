// A map laid over a diff: which node holds which hunks, in the order a
// reader meets them. Everything here is computed from the two answers the
// server gave, `map.get` and `subject.hunks`, and draws nothing.
import type { FileDiff, Hunk, MapNode, RwMap, SubjectDiff } from './protocol/generated.ts'

/** A place in the map: a node, or the hunks no chapter covers. */
export type Place = { kind: 'node'; id: string } | { kind: 'unmapped' }

/** One entry of the outline. */
export interface Entry {
  place: Place
  /** `1`, `1.2`; empty for the overview and for Unmapped. */
  number: string
  title: string
  /** How deep it is: 0 for the overview, and one more than its parent's for a chapter. Unmapped is at 1. */
  depth: number
  /** The entry above it in the map. Undefined for the overview. */
  parent?: Place
  /** The entries under it, in order. */
  children: Place[]
  /** Absent for Unmapped. */
  node?: MapNode
  /** The hunks this entry accounts for, through its leaves, in map order. */
  hunks: string[]
  /**
   * The hunks it covers itself: a leaf's, and Unmapped's. None for a place
   * that holds chapters. They differ from `hunks` only for the overview of a
   * map that is the overview alone, which counts the unmapped hunks as well.
   */
  own: string[]
}

export const ROOT_TITLE = 'Overview'
export const UNMAPPED_TITLE = 'Unmapped'
export const UNMAPPED: Place = { kind: 'unmapped' }

export function samePlace(a: Place, b: Place): boolean {
  return a.kind === 'unmapped' ? b.kind === 'unmapped' : b.kind === 'node' && a.id === b.id
}

/** A stable text for a place, for keys and for the address bar. */
export function placeKey(place: Place): string {
  return place.kind === 'unmapped' ? 'unmapped' : `node/${encodeURIComponent(place.id)}`
}

/**
 * The outline: the overview, then every chapter with the chapters it holds
 * under it, as deep as the map goes (D-19), then Unmapped when any hunk is.
 * Each chapter is numbered within the one that holds it: `1`, `1.2`, `1.2.1`.
 */
export function outline(map: RwMap): Entry[] {
  const entries: Entry[] = []
  /** Adds a node and everything under it, a node before the nodes it holds. */
  const add = (node: MapNode, number: string, depth: number, parent?: Place): Entry => {
    const place: Place = { kind: 'node', id: node.id }
    // Only a leaf covers hunks. What a node with children says it covers is not shown as its own.
    const own = node.children.length === 0 ? [...node.covers] : []
    const entry: Entry = { place, number, title: node.title, depth, parent, children: [], node, hunks: [...own], own }
    entries.push(entry)
    node.children.forEach((child, index) => {
      const under = add(child, number === '' ? `${index + 1}` : `${number}.${index + 1}`, depth + 1, place)
      entry.children.push(under.place)
      entry.hunks.push(...under.hunks)
    })
    return entry
  }
  const rootEntry = add(map.root, '', 0)

  if (map.unmapped.length > 0) {
    const unmapped = [...map.unmapped]
    entries.push({ place: UNMAPPED, number: '', title: UNMAPPED_TITLE, depth: 1, parent: rootEntry.place, children: [], hunks: unmapped, own: unmapped })
    rootEntry.children.push(UNMAPPED)
    rootEntry.hunks.push(...map.unmapped)
  }
  return entries
}

export function entryAt(entries: Entry[], place: Place): Entry | undefined {
  return entries.find((entry) => samePlace(entry.place, place))
}

/**
 * Whether an entry is a leaf: a place that holds hunks and no chapters. The
 * overview is one only when it covers hunks itself, which it does when the
 * map is the overview alone.
 */
export function isLeaf(entry: Entry): boolean {
  return entry.depth === 0 ? entry.own.length > 0 : entry.children.length === 0
}

/** The leaves, in map order: every chapter that holds no chapters, at any depth, and Unmapped. */
export function leaves(entries: Entry[], under?: Place): Entry[] {
  const within = (entry: Entry): boolean => {
    if (under === undefined || samePlace(entry.place, under)) return true
    const parent = entry.parent && entryAt(entries, entry.parent)
    return parent !== undefined && within(parent)
  }
  return entries.filter((entry) => isLeaf(entry) && within(entry))
}

/** A hunk with the file it belongs to. */
export interface Located {
  file: FileDiff
  hunk: Hunk
}

/** Every hunk of the diff, by its ID. */
export function hunksById(diff: SubjectDiff): Map<string, Located> {
  const found = new Map<string, Located>()
  for (const file of diff.files) for (const hunk of file.hunks) found.set(hunk.id, { file, hunk })
  return found
}

/**
 * The files that hold the given hunks, each cut down to those hunks, in the
 * diff's own order. An ID the diff does not have is left out: the map's
 * report says so, and the page must not invent a hunk for it.
 */
export function filesHolding(diff: SubjectDiff, ids: readonly string[]): FileDiff[] {
  const wanted = new Set(ids)
  return diff.files
    .map((file) => ({ ...file, hunks: file.hunks.filter((hunk) => wanted.has(hunk.id)) }))
    .filter((file) => file.hunks.length > 0)
}

/** What a set of hunks amounts to. */
export interface Totals {
  files: number
  hunks: number
  added: number
  removed: number
}

export function totalsOf(diff: SubjectDiff, ids: readonly string[]): Totals {
  const files = filesHolding(diff, ids)
  const hunks = files.flatMap((file) => file.hunks)
  return {
    files: files.length,
    hunks: hunks.length,
    added: hunks.reduce((sum, hunk) => sum + hunk.added, 0),
    removed: hunks.reduce((sum, hunk) => sum + hunk.removed, 0),
  }
}

/** For each hunk the map places, the entry that holds it: `1.2 The limit`, or `Unmapped`. */
export function placeOfEachHunk(entries: Entry[]): Map<string, Entry> {
  const found = new Map<string, Entry>()
  for (const entry of leaves(entries)) for (const id of entry.own) if (!found.has(id)) found.set(id, entry)
  return found
}

/** An entry as it is named in a list: `1.2 The limit`. */
export function label(entry: Entry): string {
  if (entry.depth === 0) return ROOT_TITLE
  return entry.number === '' ? entry.title : `${entry.number} ${entry.title}`
}

/** Whether a map and a diff describe the same two trees. */
export function sameChange(map: RwMap, diff: SubjectDiff): boolean {
  return map.subject.baseTree === diff.subject.base.tree && map.subject.headTree === diff.subject.head.tree
}

/** A piece of prose: text, code between backticks, or a citation marker. */
export type Segment = { kind: 'text'; text: string } | { kind: 'code'; text: string } | { kind: 'cite'; number: number }

/**
 * Prose as paragraphs of segments. A blank line separates paragraphs, text
 * between backticks is code, and `[[cN]]` cites. Nothing else is markup: the
 * rest is text, shown as it was written.
 */
export function parseProse(prose: string): Segment[][] {
  const paragraphs = prose.split(/\n[ \t]*\n/).filter((paragraph) => paragraph.trim() !== '')
  return paragraphs.map((paragraph) => {
    const segments: Segment[] = []
    const push = (kind: 'text' | 'code', text: string) => {
      if (text !== '') segments.push({ kind, text })
    }
    // Code first, so that a marker inside backticks stays code.
    paragraph.split(/(`[^`\n]+`)/).forEach((part, index) => {
      if (index % 2 === 1) return push('code', part.slice(1, -1))
      part.split(/(\[\[c\d+\]\])/).forEach((piece, pieceIndex) => {
        if (pieceIndex % 2 === 0) return push('text', piece)
        const number = Number(piece.slice(3, -2))
        if (Number.isSafeInteger(number)) segments.push({ kind: 'cite', number })
        else push('text', piece)
      })
    })
    return segments
  })
}

/** The first paragraph of a node's prose as plain text, for a card. */
export function firstWords(node: MapNode): string {
  for (const item of node.body) {
    if (!('prose' in item)) continue
    const first = parseProse(item.prose)[0]
    if (!first) continue
    const words = first.map((segment) => (segment.kind === 'cite' ? '' : segment.text)).join('')
    // Where a marker stood, close the gap it leaves before punctuation.
    return words.replace(/\s+/g, ' ').replace(/ ([.,;:!?])/g, '$1').trim()
  }
  return ''
}
