// A node's body: its prose with citations, and what else an author put there.
//
// Everything here was written by someone else (D-26). It is drawn as text,
// never as HTML, and characters a browser would obey or hide are shown in
// their visible form, as they are in a diff.
import { useRef, useState } from 'react'
import { showHidden } from './display.ts'
import { parseProse } from './mapModel.ts'
import { SnippetView } from './Snippets.tsx'
import type { Anchor, MapNode, SubjectDiff } from './protocol/generated.ts'

/** One line of text from a map, safe to draw. A line break in it is shown as a symbol. */
export function shown(text: string): string {
  return showHidden(text).text
}

/**
 * Text of several lines from a map, safe to draw where line breaks are kept.
 * A line's own ending, LF or CRLF, breaks the line; anything else a browser
 * would obey is shown as a symbol.
 */
export function shownLines(text: string): string {
  const lines = text.split('\n')
  return lines
    .map((line, index) => shown(index < lines.length - 1 && line.endsWith('\r') ? line.slice(0, -1) : line))
    .join('\n')
}

/** Prose flows: a single line break inside a paragraph is a space. */
function flowed(text: string): string {
  return shown(text.replace(/[ \t]*\r?\n[ \t]*/g, ' '))
}

/** `src/a.rs:10–14 at head`. */
export function describeAnchor(anchor: Anchor): string {
  const [first, last] = anchor.range
  const lines = first === last ? `${first}` : `${first}–${last}`
  return `${shown(anchor.file)}:${lines} at ${anchor.side}`
}

/** A node's prose, diagrams and snippets, then the lines it cites. */
export function Body({ node, diff }: { node: MapNode; diff: SubjectDiff }) {
  // Which citations are open. A marker in the prose opens the one it names.
  const [open, setOpen] = useState<ReadonlySet<number>>(new Set())
  const toggle = (index: number, to?: boolean) =>
    setOpen((before) => {
      const after = new Set(before)
      if (to ?? !after.has(index)) after.add(index)
      else after.delete(index)
      return after
    })
  // The cited lines are listed under the prose, which is often below the
  // window. A marker opens its citation and brings it into view, or the
  // click would seem to do nothing.
  const listed = useRef<(HTMLLIElement | null)[]>([])
  const show = (index: number) => {
    toggle(index, true)
    requestAnimationFrame(() => listed.current[index]?.scrollIntoView?.({ block: 'nearest' }))
  }

  return (
    <div className="body">
      {node.body.map((item, index) => {
        if ('prose' in item) {
          return parseProse(item.prose).map((paragraph, paragraphIndex) => (
            <p key={`${index}-${paragraphIndex}`} className="prose">
              {paragraph.map((segment, segmentIndex) => {
                if (segment.kind === 'text') return flowed(segment.text)
                if (segment.kind === 'code') return <code key={segmentIndex}>{shown(segment.text)}</code>
                const cited = node.cites[segment.number - 1]
                // A marker with no citation is a fault the map's report names. It stays visible as written.
                if (!cited) return `[[c${segment.number}]]`
                return (
                  <button
                    key={segmentIndex}
                    type="button"
                    className="cite-marker"
                    title={describeAnchor(cited)}
                    aria-label={`Citation ${segment.number}: ${describeAnchor(cited)}`}
                    aria-expanded={open.has(segment.number - 1)}
                    onClick={() => show(segment.number - 1)}
                  >
                    {segment.number}
                  </button>
                )
              })}
            </p>
          ))
        }
        if ('diagram' in item) {
          return (
            <figure key={index} className="diagram">
              <figcaption>A diagram, as its {shown(item.diagram.format)} source</figcaption>
              <pre>{shownLines(item.diagram.source)}</pre>
            </figure>
          )
        }
        return <SnippetView key={index} snippet={item.snippet} diff={diff} />
      })}

      {node.cites.length > 0 ? (
        <ol className="cites" aria-label="Cited lines">
          {node.cites.map((anchor, index) => (
            <li
              key={index}
              ref={(item) => {
                listed.current[index] = item
              }}
            >
              <details open={open.has(index)} onToggle={(event) => toggle(index, event.currentTarget.open)}>
                <summary>
                  <code>{describeAnchor(anchor)}</code>
                </summary>
                <pre className="quote">{shownLines(anchor.quote)}</pre>
              </details>
            </li>
          ))}
        </ol>
      ) : null}
    </div>
  )
}
