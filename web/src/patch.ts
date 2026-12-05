// Turns one file of RW's diff into unified-diff text for the renderer.
//
// RW computes hunks itself, with pinned settings (D-12). The renderer must
// draw exactly those hunks and never diff the file again, so it is handed a
// patch rather than two file contents.
import { showHidden, splitTerminator } from './display.ts'
import type { FileDiff, Hunk } from './protocol/generated.ts'

/** The stand-in path in generated patches. The real paths are set on the parsed result. */
export const PLACEHOLDER_PATH = 'file'

/** Whether a file has any lines to draw. A pure rename, or a binary file, has none. */
export function hasLines(file: FileDiff): boolean {
  return file.hunks.some((hunk) => hunk.lines.length > 0)
}

/** The path to show for a file: where it is at head, or where it was if deleted. */
export function displayPath(file: FileDiff): string {
  return file.newPath ?? file.oldPath ?? ''
}

function range(start: number, count: number): string {
  return count === 1 ? `${start}` : `${start},${count}`
}

function hunkToPatch(hunk: Hunk): string {
  // The hunk ID rides in the header's trailing text, where a patch carries a function name.
  let text = `@@ -${range(hunk.oldStart, hunk.oldLines)} +${range(hunk.newStart, hunk.newLines)} @@ ${hunk.id}\n`
  for (const line of hunk.lines) {
    const sign = line.kind === 'context' ? ' ' : line.kind === 'removed' ? '-' : '+'
    // The patch's own lines end in LF whatever the file's do. Characters the
    // browser would not draw as themselves go in already made visible.
    const { body, terminator } = splitTerminator(line.text)
    text += `${sign}${showHidden(body).text}\n`
    // The file's last line may have no terminator.
    if (terminator === '') text += '\\ No newline at end of file\n'
  }
  return text
}

/**
 * A git-style patch for one file. Paths are replaced by a placeholder, so that
 * no path, however odd, can confuse the patch parser.
 */
export function fileToPatch(file: FileDiff): string {
  const hunks = file.hunks.filter((hunk) => hunk.lines.length > 0)
  const header = [
    `diff --git a/${PLACEHOLDER_PATH} b/${PLACEHOLDER_PATH}`,
    `--- ${file.oldPath == null ? '/dev/null' : `a/${PLACEHOLDER_PATH}`}`,
    `+++ ${file.newPath == null ? '/dev/null' : `b/${PLACEHOLDER_PATH}`}`,
  ]
  return `${header.join('\n')}\n${hunks.map(hunkToPatch).join('')}`
}

/** Counts of changed lines across some files. */
export function countLines(files: FileDiff[]): { added: number; removed: number; hunks: number } {
  let added = 0
  let removed = 0
  let hunks = 0
  for (const file of files) {
    for (const hunk of file.hunks) {
      added += hunk.added
      removed += hunk.removed
      hunks += 1
    }
  }
  return { added, removed, hunks }
}

/** How many characters of a file's lines the page shows in a visible form instead of drawing. */
export function hiddenCharacters(file: FileDiff): number {
  let hidden = 0
  for (const hunk of file.hunks) {
    for (const line of hunk.lines) hidden += showHidden(splitTerminator(line.text).body).hidden
  }
  return hidden
}

/** The length in characters of a file's longest drawn line. */
export function longestLine(file: FileDiff): number {
  let longest = 0
  for (const hunk of file.hunks) {
    for (const line of hunk.lines) longest = Math.max(longest, line.text.length)
  }
  return longest
}

/** How many of a file's lines are not valid UTF-8, and so are drawn with replacement characters. */
export function lossyLines(file: FileDiff): number {
  return file.hunks.reduce((total, hunk) => total + hunk.lines.filter((line) => line.lossy).length, 0)
}

/** Whether any changed line of a file ends in CRLF, which looks the same as LF once drawn. */
export function hasCarriageReturns(file: FileDiff): boolean {
  return file.hunks.some((hunk) =>
    hunk.lines.some((line) => line.kind !== 'context' && line.text.endsWith('\r\n')),
  )
}
