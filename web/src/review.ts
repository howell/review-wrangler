// What the reviewer has accepted, laid over the map: how far along each
// place is, and whether what was accepted was read as closely as its chapter
// asks (D-20). Computed from `brain.status`; nothing here changes a brain.
import { type Entry, entryAt } from './mapModel.ts'
import type { BrainStatus, HunkProgress } from './protocol/generated.ts'

/** How closely something was read. */
export const SKIM = 1
export const READ = 2
export const CAREFUL = 3

export interface Progress {
  accepted: number
  total: number
}

/** Each hunk's progress, by its ID. */
export function progressByHunk(status: BrainStatus | undefined): Map<string, HunkProgress> {
  const found = new Map<string, HunkProgress>()
  for (const hunk of status?.hunks ?? []) found.set(hunk.id, hunk)
  return found
}

/** How much of a set of hunks is accepted: lines, and hunks with no lines. */
export function progressOf(byHunk: ReadonlyMap<string, HunkProgress>, hunks: readonly string[]): Progress {
  let accepted = 0
  let total = 0
  for (const id of hunks) {
    const progress = byHunk.get(id)
    if (!progress) continue
    accepted += progress.accepted
    total += progress.total
  }
  return { accepted, total }
}

/**
 * The scrutiny a place's risk calls for: low 1, medium 2, high 3. A chapter
 * with no risk of its own takes that of the nearest chapter above it that has one.
 */
export function scrutinyCalledFor(entries: Entry[], entry: Entry): number {
  let risk = entry.node?.risk
  for (let above = entry.parent; !risk && above; ) {
    const holder = entryAt(entries, above)
    risk = holder?.node?.risk
    above = holder?.parent
  }
  return risk === 'high' ? CAREFUL : risk === 'medium' ? READ : SKIM
}

export type HunkState = 'unread' | 'part' | 'accepted' | 'skimmed'

/**
 * Where a hunk stands. `part` is a hunk some of whose lines were accepted in
 * an earlier revision and carried over. `skimmed` is accepted, with less
 * scrutiny than its place calls for: it stays accepted, and is marked.
 */
export function stateOf(progress: HunkProgress | undefined, calledFor: number): HunkState {
  if (!progress || progress.accepted === 0) return 'unread'
  if (progress.accepted < progress.total) return 'part'
  return (progress.scrutiny ?? READ) < calledFor ? 'skimmed' : 'accepted'
}

const SCRUTINY_NAMES: Record<number, string> = { 1: 'skimmed', 2: 'read', 3: 'read with care' }

/** A hunk's state in words. */
export function describeState(progress: HunkProgress | undefined, calledFor: number): string {
  const state = stateOf(progress, calledFor)
  if (state === 'unread') return 'not accepted'
  if (state === 'part') return `${progress!.accepted} of ${progress!.total} lines accepted before`
  const how = SCRUTINY_NAMES[progress!.scrutiny ?? READ] ?? 'read'
  return state === 'skimmed' ? `accepted, ${how}: this chapter calls for more` : `accepted, ${how}`
}
