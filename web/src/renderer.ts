// Hands RW's hunks to the diff renderer, @pierre/diffs.
import { parsePatchFiles } from '@pierre/diffs'
import type { FileDiffMetadata } from '@pierre/diffs'
import { displayPath, fileToPatch } from './patch.ts'
import type { FileDiff } from './protocol/generated.ts'

/**
 * Parses RW's hunks for the renderer. Line matching is off, so the renderer
 * keeps RW's change blocks and line order exactly as they are (D-12).
 */
export function toRendererDiff(file: FileDiff): FileDiffMetadata | undefined {
  const parsed = parsePatchFiles(fileToPatch(file), { disableLineMatching: true })[0]?.files[0]
  if (!parsed) return undefined
  // The patch used a placeholder path; the real one picks the syntax highlighting.
  parsed.name = displayPath(file)
  return parsed
}
