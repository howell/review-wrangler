// Hands RW's hunks to the diff renderer, @pierre/diffs.
import { parsePatchFiles } from '@pierre/diffs'
import type { FileDiffMetadata } from '@pierre/diffs'
import { displayPath, fileToPatch, longestLine } from './patch.ts'
import type { FileDiff } from './protocol/generated.ts'

/**
 * Lines longer than this are drawn without syntax highlighting. Highlighting
 * costs time that grows with a line's length, and a minified file or a hostile
 * one can hold a line of any length.
 */
export const HIGHLIGHT_LINE_LIMIT = 5000

/** Whether a file is drawn as plain text because one of its lines is very long. */
export function drawnWithoutHighlighting(file: FileDiff): boolean {
  return longestLine(file) > HIGHLIGHT_LINE_LIMIT
}

/**
 * Parses RW's hunks for the renderer. Line matching is off, so the renderer
 * keeps RW's change blocks and line order exactly as they are (D-12).
 */
export function toRendererDiff(file: FileDiff): FileDiffMetadata | undefined {
  const parsed = parsePatchFiles(fileToPatch(file), { disableLineMatching: true })[0]?.files[0]
  if (!parsed) return undefined
  // The patch used a placeholder path; the real one picks the syntax highlighting.
  parsed.name = displayPath(file)
  if (drawnWithoutHighlighting(file)) parsed.lang = 'text'
  return parsed
}
