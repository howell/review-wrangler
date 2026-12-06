// Comments in the page: reading them where they belong, writing one about a
// hunk or a chapter, answering and resolving (D-22; M1 scope).
//
// A comment's words are the reviewer's own, and are still drawn as text,
// never as HTML, like everything else the page shows.
import { useEffect, useRef, useState } from 'react'
import { describeAnchor, shown, shownLines } from './Prose.tsx'
import type { Anchor, CommentAnchor, FileDiff, Hunk, PlacedComment } from './protocol/generated.ts'

/** What the page needs to show and change comments. */
export interface Commenting {
  comments: PlacedComment[]
  create: (body: string, anchor: CommentAnchor) => void
  reply: (id: string, body: string) => void
  resolve: (id: string, resolved: boolean) => void
  /** True while a change is on its way to the server. */
  busy: boolean
}

/** A comment's anchor, when it is lines of code. */
export function codeAnchor(placed: PlacedComment): Anchor | undefined {
  const anchor = placed.comment.anchors[0]
  // The three kinds of anchor are told apart by the member each must have.
  return anchor !== undefined && typeof anchor.file === 'string' ? (anchor as Anchor) : undefined
}

/** A comment's anchor, when it is a chapter of the map: the node's ID. */
export function nodeAnchor(placed: PlacedComment): string | undefined {
  const anchor = placed.comment.anchors[0]
  return anchor !== undefined && typeof anchor.node === 'string' ? anchor.node : undefined
}

/**
 * The lines a comment on a hunk is about: its added lines, as the file has
 * them after the change, or for a hunk that only removes, its removed lines
 * as the file had them before. The span runs from the first such line to the
 * last, so it can take in unchanged lines between two edits.
 */
export function anchorForHunk(file: FileDiff, hunk: Hunk): Anchor | undefined {
  const side = hunk.added > 0 ? 'head' : 'base'
  const mine = side === 'head' ? 'added' : 'removed'
  const number = (line: Hunk['lines'][number]) => (side === 'head' ? line.newLine : line.oldLine)
  const changed = hunk.lines.filter((line) => line.kind === mine)
  const path = side === 'head' ? file.newPath : file.oldPath
  const blob = side === 'head' ? file.newBlob : file.oldBlob
  const first = changed[0] && number(changed[0])
  const last = changed.at(-1) && number(changed.at(-1)!)
  // A file whose name is not exact cannot be named by an anchor.
  if (first == null || last == null || path == null || blob == null || file.pathLossy) return undefined
  const text = hunk.lines
    .filter((line) => line.kind !== (side === 'head' ? 'removed' : 'added'))
    .filter((line) => (number(line) ?? 0) >= first && (number(line) ?? 0) <= last)
    .map((line) => line.text)
    .join('')
  return { file: path, side, blobSha: blob, range: [first, last], quote: text.replace(/\r?\n$/, '') }
}

/** The comments about lines of this file that fall within the hunks shown. */
export function commentsOnFile(comments: readonly PlacedComment[], file: FileDiff): PlacedComment[] {
  return comments.filter((placed) => {
    const anchor = codeAnchor(placed)
    if (!anchor || !placed.placed) return false
    const path = anchor.side === 'head' ? file.newPath : file.oldPath
    if (path !== anchor.file) return false
    return file.hunks.some((hunk) => {
      const [start, count] = anchor.side === 'head' ? [hunk.newStart, hunk.newLines] : [hunk.oldStart, hunk.oldLines]
      return anchor.range[0] <= start + count - 1 && anchor.range[1] >= start
    })
  })
}

/**
 * A box to write a comment or a reply in, behind the button that opens it.
 *
 * It is written without leaving the keyboard: Ctrl or ⌘ with Enter saves,
 * Escape leaves, and either way the keyboard goes back to the button that
 * opened the box, not to the top of the page. Leaving keeps what was typed,
 * so the box can be opened again and finished.
 */
export function CommentForm({ label, busy, onSave }: { label: string; busy: boolean; onSave: (body: string) => void }) {
  const [open, setOpen] = useState(false)
  const [body, setBody] = useState('')
  const opener = useRef<HTMLButtonElement>(null)
  // True from the moment the box is left until its button is drawn again.
  const leaving = useRef(false)
  useEffect(() => {
    if (open || !leaving.current) return
    leaving.current = false
    opener.current?.focus()
  }, [open])
  const leave = () => {
    leaving.current = true
    setOpen(false)
  }
  const save = () => {
    if (busy || body.trim() === '') return
    onSave(body)
    setBody('')
    leave()
  }
  if (!open) {
    return (
      <button type="button" className="comment-open" ref={opener} onClick={() => setOpen(true)}>
        {label}
      </button>
    )
  }
  return (
    <form
      className="comment-form"
      onSubmit={(event) => {
        event.preventDefault()
        save()
      }}
      onKeyDown={(event) => {
        if (event.key === 'Escape') {
          event.preventDefault()
          leave()
        } else if (event.key === 'Enter' && (event.metaKey || event.ctrlKey)) {
          event.preventDefault()
          save()
        }
      }}
    >
      <textarea aria-label={label} value={body} rows={3} autoFocus onChange={(event) => setBody(event.target.value)} />
      <button type="submit" className="primary" disabled={busy || body.trim() === ''}>
        Save
      </button>
      <button type="button" className="quiet" onClick={leave}>
        Cancel
      </button>
      <span className="comment-keys">
        <kbd>Ctrl</kbd> or <kbd>⌘</kbd> with <kbd>Enter</kbd> saves, <kbd>Esc</kbd> leaves
      </span>
    </form>
  )
}

/** One comment with the replies to it. */
export function Thread({ commenting, placed }: { commenting: Commenting; placed: PlacedComment }) {
  const { comment } = placed
  const replies = commenting.comments.filter((other) => other.comment.replyTo === comment.id)
  const anchor = codeAnchor(placed)
  const resolved = comment.state === 'resolved'
  return (
    <li className={`comment${resolved ? ' comment-resolved' : ''}`}>
      <p className="comment-facts">
        <strong>{shown(comment.author)}</strong>
        {anchor ? <code>{describeAnchor(anchor)}</code> : null}
        {resolved ? <span className="comment-state">resolved</span> : null}
        {!placed.placed ? <span className="fact-notable">written about an earlier revision</span> : null}
      </p>
      <p className="comment-body">{shownLines(comment.body)}</p>
      {replies.map((reply) => (
        <p key={reply.comment.id} className="comment-body comment-reply">
          <strong>{shown(reply.comment.author)}</strong> {shownLines(reply.comment.body)}
        </p>
      ))}
      <p className="comment-actions">
        <CommentForm label="Reply" busy={commenting.busy} onSave={(body) => commenting.reply(comment.id, body)} />
        <button type="button" disabled={commenting.busy} onClick={() => commenting.resolve(comment.id, !resolved)}>
          {resolved ? 'Reopen' : 'Resolve'}
        </button>
      </p>
    </li>
  )
}

/** A list of comments, each with its replies. Nothing when there are none. */
export function Threads({ commenting, comments, label }: { commenting: Commenting; comments: PlacedComment[]; label: string }) {
  const threads = comments.filter((placed) => placed.comment.replyTo == null)
  if (threads.length === 0) return null
  return (
    <ul className="comments" aria-label={label}>
      {threads.map((placed) => (
        <Thread key={placed.comment.id} commenting={commenting} placed={placed} />
      ))}
    </ul>
  )
}
