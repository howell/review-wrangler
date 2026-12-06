// A node's body: its prose with citations, and what else an author put there.
//
// Everything here was written by someone else (D-26). It is drawn as text,
// never as HTML, and characters a browser would obey or hide are shown in
// their visible form, as they are in a diff.
import { useState } from 'react'
import { showHidden } from './display.ts'
import { parseProse } from './mapModel.ts'
import type { Anchor, MapNode, Snippet } from './protocol/generated.ts'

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

const TRUST: Record<Snippet['trust'], string> = {
  executed: 'Executed',
  derived: 'Derived, not run',
  illustrative: 'Illustrative, not run',
  reported: 'Reported by another system',
}

/** A link only when it is plainly a web address. Anything else stays text. */
function webAddress(url: string | null | undefined): string | undefined {
  return url != null && /^https?:\/\//i.test(url) ? url : undefined
}

/**
 * A snippet as its fallback: the plain-text version every snippet carries.
 * Kinds RW can draw richly get their own views; any other kind is shown this
 * way, whoever provided it (D-32).
 */
function SnippetFallback({ snippet }: { snippet: Snippet }) {
  const url = webAddress(snippet.fallback.url)
  return (
    <aside className="snippet" aria-label={`Snippet: ${shown(snippet.kind)}`}>
      <p className="snippet-facts">
        <code>{shown(snippet.kind)}</code>
        <span className={`trust trust-${snippet.trust}`}>{TRUST[snippet.trust]}</span>
        {snippet.provider !== 'rw' ? <span>from {shown(snippet.provider)}</span> : null}
      </p>
      <p className="snippet-text">{shownLines(snippet.fallback.text)}</p>
      {url ? (
        <p className="snippet-link">
          <a href={url} target="_blank" rel="noreferrer noopener">
            {shown(url)}
          </a>
        </p>
      ) : null}
    </aside>
  )
}

/** A node's prose, diagrams and snippets, then the lines it cites. */
export function Body({ node }: { node: MapNode }) {
  // Which citations are open. A marker in the prose opens the one it names.
  const [open, setOpen] = useState<ReadonlySet<number>>(new Set())
  const toggle = (index: number, to?: boolean) =>
    setOpen((before) => {
      const after = new Set(before)
      if (to ?? !after.has(index)) after.add(index)
      else after.delete(index)
      return after
    })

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
                    onClick={() => toggle(segment.number - 1, true)}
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
        return <SnippetFallback key={index} snippet={item.snippet} />
      })}

      {node.cites.length > 0 ? (
        <ol className="cites" aria-label="Cited lines">
          {node.cites.map((anchor, index) => (
            <li key={index}>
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
