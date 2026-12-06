import { FileDiff as DiffView } from '@pierre/diffs/react'
import { useMemo, useState } from 'react'
import { CommentForm, type Commenting, Threads, anchorForHunk, commentsOnFile } from './Comments.tsx'
import { describeHunkWithoutLines, modeFacts, statusLabel } from './describe.ts'
import { showHidden } from './display.ts'
import { displayPath, hasCarriageReturns, hasLines, hiddenCharacters, longestLine, lossyLines } from './patch.ts'
import type { FileDiff, HunkProgress } from './protocol/generated.ts'
import { CODE_THEME, drawnWithoutHighlighting, toRendererDiff } from './renderer.ts'
import { READ, describeState, stateOf } from './review.ts'

/** What a file view needs to show and change what is accepted. */
export interface Reviewing {
  byHunk: ReadonlyMap<string, HunkProgress>
  /** The scrutiny each hunk's place calls for, by hunk ID. */
  calledFor: (hunk: string) => number
  accept: (hunks: string[], scrutiny: number) => void
  forget: (hunks: string[]) => void
  /** True while a change is on its way to the server. */
  busy: boolean
}

/** Files with more changed lines than this start collapsed, so the page opens quickly. */
const LARGE_FILE_LINES = 2000

const rendererOptions = {
  disableFileHeader: true,
  diffStyle: 'unified',
  // One theme for both schemes: its colours are the page's own variables, which follow the scheme.
  theme: { light: CODE_THEME, dark: CODE_THEME },
  themeType: 'system',
  // Each hunk's header line, which carries RW's hunk ID.
  hunkSeparators: 'metadata',
  // The JavaScript highlighter: the page's content security policy allows no WebAssembly.
  preferredHighlighter: 'shiki-js',
  // No limit. The renderer's default cuts every line at 1,000 characters and
  // draws only a small "…" where the rest was. RW draws the whole line, and
  // keeps highlighting affordable another way (see renderer.ts).
  tokenizeMaxLineLength: 0,
} as const

/** A line longer than this is worth telling the reader about: most of it is off the screen. */
const LONG_LINE = 1000

/** A hunk's place in the file, in words. */
function hunkRange(hunk: FileDiff['hunks'][number]): string {
  const range = (start: number, count: number) =>
    count === 0 ? 'none' : count === 1 ? `${start}` : `${start}–${start + count - 1}`
  return `old lines ${range(hunk.oldStart, hunk.oldLines)}, new lines ${range(hunk.newStart, hunk.newLines)}`
}

export interface FileViewProps {
  file: FileDiff
  /** Where the map puts each hunk, by hunk ID, such as `1.2 The limit`. Shown beside the hunk. */
  places?: ReadonlyMap<string, string>
  /** The level of the file's heading: 2 on the page of files, deeper under a chapter's own headings. */
  headingLevel?: 2 | 4
  /** Present when the subject can be reviewed: accepting is done here, at source level. */
  reviewing?: Reviewing
  /** Present when the subject can be commented on. */
  commenting?: Commenting
}

export function FileView({ file, places, headingLevel = 2, reviewing, commenting }: FileViewProps) {
  const Heading = `h${headingLevel}` as const
  const changedLines = file.hunks.reduce((total, hunk) => total + hunk.added + hunk.removed, 0)
  const [open, setOpen] = useState(changedLines <= LARGE_FILE_LINES)
  const drawable = hasLines(file)
  const rendererDiff = useMemo(
    () => (drawable && open ? toRendererDiff(file) : undefined),
    [file, drawable, open],
  )
  // A name can hold the same characters a line can, and is shown the same way.
  const path = showHidden(displayPath(file))
  const oldPath = showHidden(file.oldPath ?? '')
  const moved = file.status === 'renamed' || file.status === 'copied'
  const hiddenInName = path.hidden + (moved ? oldPath.hidden : 0)
  const hidden = drawable ? hiddenCharacters(file) : 0
  const lossy = drawable ? lossyLines(file) : 0
  const longest = drawable ? longestLine(file) : 0

  return (
    <section className="file" aria-label={path.text}>
      <header className="file-header">
        <Heading className="file-path">
          {moved && file.oldPath != null ? (
            <>
              <span className="file-old-path">{oldPath.text}</span>
              <span aria-label="to"> → </span>
            </>
          ) : null}
          {path.text}
        </Heading>
        <p className="file-facts">
          <span className={`status status-${file.status}`}>{statusLabel(file)}</span>
          {drawable ? (
            <span className="counts">
              <span className="added">+{file.hunks.reduce((n, hunk) => n + hunk.added, 0)}</span>{' '}
              <span className="removed">−{file.hunks.reduce((n, hunk) => n + hunk.removed, 0)}</span>
            </span>
          ) : null}
          {modeFacts(file).map((fact) => (
            <span key={fact} className="fact-notable">
              {fact}
            </span>
          ))}
          {hiddenInName > 0 ? (
            <span className="fact-notable">
              the name holds {hiddenInName} control or invisible{' '}
              {hiddenInName === 1 ? 'character' : 'characters'}, shown as symbols
            </span>
          ) : null}
          {file.pathLossy ? (
            <span className="fact-notable">the name is not valid UTF-8, so it is not shown exactly</span>
          ) : null}
          {hasCarriageReturns(file) ? <span>has CRLF line endings</span> : null}
          {hidden > 0 ? (
            <span className="fact-notable">
              {hidden} control or invisible {hidden === 1 ? 'character' : 'characters'} shown as symbols
            </span>
          ) : null}
          {lossy > 0 ? (
            <span className="fact-notable">
              {lossy} {lossy === 1 ? 'line is' : 'lines are'} not valid UTF-8; the bytes that are not show as �
            </span>
          ) : null}
          {longest > LONG_LINE ? (
            <span className="fact-notable">
              longest line: {longest.toLocaleString('en-US')} characters, so scroll right to read it
              {drawnWithoutHighlighting(file) ? '; shown without highlighting' : ''}
            </span>
          ) : null}
        </p>
        {drawable ? (
          <details className="hunk-list">
            <summary>
              {file.hunks.length} {file.hunks.length === 1 ? 'hunk' : 'hunks'}
            </summary>
            <ul>
              {file.hunks.map((hunk) => (
                <li key={hunk.id}>
                  <code className="hunk-id">{hunk.id}</code>{' '}
                  {hunk.lines.length > 0 ? hunkRange(hunk) : describeHunkWithoutLines(file, hunk)}
                  {places?.has(hunk.id) ? <span className="hunk-place"> · in {places.get(hunk.id)}</span> : null}
                </li>
              ))}
            </ul>
          </details>
        ) : null}
      </header>

      {reviewing ? (
        <ul className="hunk-review" aria-label={`Accept hunks of ${path.text}`}>
          {file.hunks.map((hunk) => {
            const progress = reviewing.byHunk.get(hunk.id)
            const calledFor = reviewing.calledFor(hunk.id)
            const state = stateOf(progress, calledFor)
            return (
              <li key={hunk.id} className={`hunk-state-${state}`}>
                <span className="hunk-what">
                  {hunk.lines.length > 0 ? hunkRange(hunk) : describeHunkWithoutLines(file, hunk)}
                </span>
                <span className="hunk-state">{describeState(progress, calledFor)}</span>
                {state === 'accepted' || state === 'skimmed' ? (
                  <button type="button" disabled={reviewing.busy} onClick={() => reviewing.forget([hunk.id])}>
                    Forget
                  </button>
                ) : (
                  <button
                    type="button"
                    disabled={reviewing.busy}
                    onClick={() => reviewing.accept([hunk.id], Math.max(READ, calledFor))}
                  >
                    Accept
                  </button>
                )}
                {commenting && anchorForHunk(file, hunk) ? (
                  <CommentForm
                    label="Comment"
                    busy={commenting.busy}
                    onSave={(body) => commenting.create(body, anchorForHunk(file, hunk)!)}
                  />
                ) : null}
              </li>
            )
          })}
        </ul>
      ) : null}

      {commenting ? (
        <Threads commenting={commenting} comments={commentsOnFile(commenting, file)} label={`Comments on ${path.text}`} />
      ) : null}

      {/* Every hunk with no lines is stated in words, with its ID: a pure
          rename, a binary file, and a change of mode beside a file's edits. */}
      {file.hunks
        .filter((hunk) => hunk.lines.length === 0)
        .map((hunk) => (
          <p key={hunk.id} className="no-lines">
            {describeHunkWithoutLines(file, hunk)} <code className="hunk-id">{hunk.id}</code>
          </p>
        ))}
      {!drawable ? null : !open ? (
        <p className="no-lines">
          {changedLines.toLocaleString()} changed lines.{' '}
          <button type="button" onClick={() => setOpen(true)}>
            Show this file
          </button>
        </p>
      ) : rendererDiff ? (
        <DiffView fileDiff={rendererDiff} options={rendererOptions} />
      ) : (
        <p className="no-lines" role="alert">
          This file's diff could not be drawn. <code>rw diff</code> shows it as text.
        </p>
      )}
    </section>
  )
}
