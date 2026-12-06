import type { DiffLineAnnotation } from '@pierre/diffs'
import { FileDiff as DiffView } from '@pierre/diffs/react'
import { useMemo, useState } from 'react'
import { CommentForm, type Commenting, Threads, anchorForHunk, codeAnchor, commentsOnFile } from './Comments.tsx'
import { describeHunkWithoutLines, modeFacts, statusLabel } from './describe.ts'
import { showHidden } from './display.ts'
import { displayPath, hasCarriageReturns, hasLines, hiddenCharacters, longestLine, lossyLines } from './patch.ts'
import type { FileDiff, Hunk, HunkProgress, PlacedComment } from './protocol/generated.ts'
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

/**
 * A line too long for the window wraps onto further rows, so a paragraph of
 * a markdown file is read where it stands and nothing sits off to the right
 * unseen. That is every file but one with a line so long that it is drawn
 * without highlighting (see renderer.ts): wrapped, a minified file's one
 * line would be thousands of rows. Such a file scrolls sideways, and its
 * fact line says so.
 */
const wrapping = { ...rendererOptions, overflow: 'wrap' } as const
const scrollingSideways = { ...rendererOptions, overflow: 'scroll' } as const

/** A line longer than this is worth telling the reader about: it is many rows, or most of it is off the screen. */
const LONG_LINE = 1000

/** A hunk's place in the file, in words. */
function hunkRange(hunk: FileDiff['hunks'][number]): string {
  const range = (start: number, count: number) =>
    count === 0 ? 'none' : count === 1 ? `${start}` : `${start}–${start + count - 1}`
  return `old lines ${range(hunk.oldStart, hunk.oldLines)}, new lines ${range(hunk.newStart, hunk.newLines)}`
}

/**
 * What the page puts between the lines of a diff, through the renderer's
 * annotations: a hunk's own row after its last line, where it is accepted
 * and commented on, and a thread of comments after the lines it is about.
 * Each names its hunk or its comments by ID, so a row keeps what the reader
 * has typed into it while the rest of the page is drawn again. Threads that
 * end at one line are one list there.
 */
type Mark = { hunk: string } | { threads: string[] }

/** The line a hunk ends at, as the renderer names lines: by side and number. */
function lastLine(hunk: Hunk): Pick<DiffLineAnnotation<Mark>, 'side' | 'lineNumber'> | undefined {
  const last = hunk.lines.at(-1)
  if (!last) return undefined
  return last.kind === 'removed' || last.newLine == null
    ? { side: 'deletions', lineNumber: last.oldLine ?? 0 }
    : { side: 'additions', lineNumber: last.newLine }
}

/**
 * The last line a comment is about that this file's diff shows. Undefined
 * when none of the hunks drawn holds any of its lines.
 */
function lineOfThread(file: FileDiff, placed: PlacedComment): Pick<DiffLineAnnotation<Mark>, 'side' | 'lineNumber'> | undefined {
  const anchor = codeAnchor(placed)
  if (!anchor) return undefined
  const head = anchor.side === 'head'
  for (const hunk of [...file.hunks].reverse()) {
    if (hunk.lines.length === 0) continue
    const [start, count] = head ? [hunk.newStart, hunk.newLines] : [hunk.oldStart, hunk.oldLines]
    const end = start + count - 1
    if (count === 0 || anchor.range[0] > end || anchor.range[1] < start) continue
    return { side: head ? 'additions' : 'deletions', lineNumber: Math.min(anchor.range[1], end) }
  }
  return undefined
}

/**
 * One hunk's row: where it stands, the button that accepts or forgets it,
 * and the box to comment on its changed lines. In a diff it comes after the
 * hunk's last line, so what is done to a hunk is done where it was read.
 */
function HunkRow({
  file,
  hunk,
  path,
  place,
  named,
  reviewing,
  commenting,
}: {
  file: FileDiff
  hunk: Hunk
  path: string
  place?: string
  /** False where the row follows words that already say what the hunk is. */
  named: boolean
  reviewing?: Reviewing
  commenting?: Commenting
}) {
  const what = hunk.lines.length > 0 ? hunkRange(hunk) : describeHunkWithoutLines(file, hunk)
  const progress = reviewing?.byHunk.get(hunk.id)
  const calledFor = reviewing?.calledFor(hunk.id) ?? READ
  const state = reviewing ? stateOf(progress, calledFor) : undefined
  const anchor = commenting ? anchorForHunk(file, hunk) : undefined
  return (
    <div className={`hunk-row${state ? ` hunk-state-${state}` : ''}`} role="group" aria-label={`Hunk of ${path}, ${what}`}>
      {named ? <span className="hunk-what">{what}</span> : null}
      {place ? <span className="hunk-place">in {place}</span> : null}
      {reviewing ? (
        <>
          <span className="hunk-state">{describeState(progress, calledFor)}</span>
          {state === 'accepted' || state === 'skimmed' ? (
            <button type="button" className="quiet" disabled={reviewing.busy} onClick={() => reviewing.forget([hunk.id])}>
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
        </>
      ) : null}
      {commenting && anchor ? (
        <CommentForm label="Comment" busy={commenting.busy} onSave={(body) => commenting.create(body, anchor)} />
      ) : null}
    </div>
  )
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
  const sideways = drawable && drawnWithoutHighlighting(file)

  // What goes between the lines: each hunk's row, then each thread. The
  // hunks come first and in the file's order, so that a new comment adds to
  // the end and no row that is already drawn is drawn anew.
  const drawn = rendererDiff !== undefined
  const acting = reviewing !== undefined || commenting !== undefined
  // By the comments themselves, not by what holds them, which is made anew
  // each time a change to a comment starts or ends.
  const comments = commenting?.comments
  const threads = useMemo(
    () => (comments ? commentsOnFile(comments, file).filter((placed) => placed.comment.replyTo == null) : []),
    [comments, file],
  )
  const marks = useMemo(() => {
    const found: DiffLineAnnotation<Mark>[] = []
    if (!drawn) return found
    if (acting) {
      for (const hunk of file.hunks) {
        const line = lastLine(hunk)
        if (line) found.push({ ...line, metadata: { hunk: hunk.id } })
      }
    }
    const lists = new Map<string, string[]>()
    for (const placed of threads) {
      const line = lineOfThread(file, placed)
      if (!line) continue
      const key = `${line.side} ${line.lineNumber}`
      const list = lists.get(key)
      if (list) {
        list.push(placed.comment.id)
      } else {
        const ids = [placed.comment.id]
        lists.set(key, ids)
        found.push({ ...line, metadata: { threads: ids } })
      }
    }
    return found
  }, [drawn, acting, file, threads])
  // A thread none of whose lines the diff draws is listed above it.
  const threadsAbove = threads.filter((placed) => !drawn || lineOfThread(file, placed) === undefined)
  const row = (hunk: Hunk, named: boolean) => (
    <HunkRow
      key={hunk.id}
      file={file}
      hunk={hunk}
      path={path.text}
      place={places?.get(hunk.id)}
      named={named}
      reviewing={reviewing}
      commenting={commenting}
    />
  )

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
              longest line: {longest.toLocaleString('en-US')} characters
              {sideways ? ', so scroll right to read it; shown without highlighting' : ''}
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

      {commenting && threadsAbove.length > 0 ? (
        <Threads commenting={commenting} comments={threadsAbove} label={`Comments on ${path.text}`} />
      ) : null}

      {/* Every hunk with no lines is stated in words, with its ID: a pure
          rename, a binary file, and a change of mode beside a file's edits.
          It is accepted on the same line. */}
      {file.hunks
        .filter((hunk) => hunk.lines.length === 0)
        .map((hunk) => (
          <div key={hunk.id} className="no-lines">
            <span>
              {describeHunkWithoutLines(file, hunk)} <code className="hunk-id">{hunk.id}</code>
            </span>
            {acting ? row(hunk, false) : null}
          </div>
        ))}
      {!drawable ? null : !open ? (
        <div className="no-lines">
          <span>
            {changedLines.toLocaleString()} changed lines.{' '}
            <button type="button" onClick={() => setOpen(true)}>
              Show this file
            </button>
          </span>
        </div>
      ) : rendererDiff ? (
        <DiffView<Mark>
          fileDiff={rendererDiff}
          options={sideways ? scrollingSideways : wrapping}
          lineAnnotations={marks}
          renderAnnotation={(mark) => {
            const about = mark.metadata
            // What is slotted into the renderer takes its font and its spacing from
            // the code around it. `diff-mark` gives it back the page's own.
            if ('hunk' in about) {
              const hunk = file.hunks.find((each) => each.id === about.hunk)
              return hunk ? <div className="diff-mark">{row(hunk, true)}</div> : null
            }
            const here = threads.filter((each) => about.threads.includes(each.comment.id))
            return here.length > 0 && commenting ? (
              <div className="diff-mark">
                <Threads
                  commenting={commenting}
                  comments={here}
                  label={`Comments on ${path.text}, ${mark.side === 'additions' ? 'new' : 'old'} line ${mark.lineNumber}`}
                />
              </div>
            ) : null
          }}
        />
      ) : (
        <p className="no-lines" role="alert">
          This file's diff could not be drawn. <code>rw diff</code> shows it as text.
        </p>
      )}
      {/* A file that is not drawn still has its hunks to accept. */}
      {drawable && !drawn && acting ? (
        <div className="hunk-rows">{file.hunks.filter((hunk) => hunk.lines.length > 0).map((hunk) => row(hunk, true))}</div>
      ) : null}
    </section>
  )
}
