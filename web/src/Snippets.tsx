// Snippets in the page: a registry of views, one for each kind RW knows,
// and the fallback for every other kind (D-32; M1 scope).
//
// A snippet's envelope is open. Any `namespace/name` kind can be in a map,
// and a kind with no view here is shown as the plain-text fallback every
// snippet carries. RW's own five kinds are in the same registry a plugin's
// kinds will join. Whatever a snippet holds is drawn as text.
import type { ReactNode } from 'react'
import { FileView } from './FileView.tsx'
import { describeAnchor, shown, shownLines } from './Prose.tsx'
import { filesHolding } from './mapModel.ts'
import type {
  Anchor,
  ContextData,
  DiffData,
  ExampleData,
  FindingData,
  Snippet,
  SubjectDiff,
  TestData,
} from './protocol/generated.ts'

/** How far a snippet may be trusted, in words (the Bible's trust labels). */
export const TRUST: Record<Snippet['trust'], string> = {
  executed: 'Executed',
  derived: 'Derived, not run',
  illustrative: 'Illustrative, not run',
  reported: 'Reported by another system',
}

/** What a view is given. */
export interface ViewProps {
  snippet: Snippet
  diff: SubjectDiff
}

/** A view draws a snippet, or returns undefined when it cannot, and the fallback is shown. */
export type View = (props: ViewProps) => ReactNode | undefined

const isText = (value: unknown): value is string => typeof value === 'string'
const isObject = (value: unknown): value is Record<string, unknown> =>
  typeof value === 'object' && value !== null && !Array.isArray(value)

/** The snippet's anchors that are lines of code. */
function codeAnchors(snippet: Snippet): Anchor[] {
  return snippet.anchors.filter((anchor): anchor is Anchor => isText((anchor as Anchor).file))
}

/** The lines a snippet is anchored to, each with where they are. */
function Quoted({ snippet }: { snippet: Snippet }) {
  const anchors = codeAnchors(snippet)
  if (anchors.length === 0) return null
  return (
    <>
      {anchors.map((anchor, index) => (
        <figure key={index} className="snippet-code">
          <figcaption>
            <code>{describeAnchor(anchor)}</code>
          </figcaption>
          <pre>{shownLines(anchor.quote)}</pre>
        </figure>
      ))}
    </>
  )
}

/** `rw/diff`: one hunk of the change, drawn from RW's own hunks. */
const DiffSnippet: View = ({ snippet, diff }) => {
  const data = snippet.data as DiffData | undefined
  if (!isObject(data) || !isText(data.hunk)) return undefined
  const file = filesHolding(diff, [data.hunk])[0]
  // A hunk this diff does not have is not drawn from anything else.
  if (!file) return undefined
  return <FileView file={file} headingLevel={4} />
}

/** `rw/context`: code worth seeing beside the change. */
const ContextSnippet: View = ({ snippet }) => {
  const data = (snippet.data ?? {}) as ContextData
  if (!isObject(data) || codeAnchors(snippet).length === 0) return undefined
  return (
    <>
      {isText(data.note) ? <p>{shown(data.note)}</p> : null}
      <Quoted snippet={snippet} />
    </>
  )
}

/** `rw/test`: a test that bears on the chapter. RW has not run it. */
const TestSnippet: View = ({ snippet }) => {
  const data = snippet.data as TestData | undefined
  if (!isObject(data) || !isText(data.name)) return undefined
  return (
    <>
      <p>
        Test <code>{shown(data.name)}</code>. RW has not run it.
      </p>
      {isText(data.command) ? (
        <p>
          It is run with <code>{shown(data.command)}</code>
        </p>
      ) : null}
      <Quoted snippet={snippet} />
    </>
  )
}

/** `rw/example`: an example its author wrote and did not run. */
const ExampleSnippet: View = ({ snippet }) => {
  const data = snippet.data as ExampleData | undefined
  if (!isObject(data) || !isText(data.text)) return undefined
  return (
    <figure className="snippet-code">
      {isText(data.title) ? <figcaption>{shown(data.title)}</figcaption> : null}
      <pre>{shownLines(data.text)}</pre>
    </figure>
  )
}

/** `rw/finding`: something another tool said. RW reports it and does not vouch for it. */
const FindingSnippet: View = ({ snippet }) => {
  const data = snippet.data as FindingData | undefined
  if (!isObject(data) || !isText(data.tool) || !isText(data.message)) return undefined
  return (
    <>
      <p className="snippet-facts">
        <span>{shown(data.tool)}</span>
        {isText(data.rule) ? <code>{shown(data.rule)}</code> : null}
        {isText(data.severity) ? <span className={`severity severity-${data.severity}`}>{data.severity}</span> : null}
      </p>
      <p className="snippet-text">{shownLines(data.message)}</p>
      <Quoted snippet={snippet} />
    </>
  )
}

/** The views RW has, by kind and version: `rw/diff@1`. */
const VIEWS: Readonly<Record<string, View>> = {
  'rw/diff@1': DiffSnippet,
  'rw/context@1': ContextSnippet,
  'rw/test@1': TestSnippet,
  'rw/example@1': ExampleSnippet,
  'rw/finding@1': FindingSnippet,
}

/** The view for a snippet's kind and version, if RW has one. */
export function viewFor(snippet: Snippet): View | undefined {
  return Object.hasOwn(VIEWS, `${snippet.kind}@${snippet.kindVersion}`)
    ? VIEWS[`${snippet.kind}@${snippet.kindVersion}`]
    : undefined
}

/** A link only when it is plainly a web address. Anything else stays text. */
function webAddress(url: string | null | undefined): string | undefined {
  return url != null && /^https?:\/\//i.test(url) ? url : undefined
}

/** The plain-text version every snippet carries. */
function Fallback({ snippet }: { snippet: Snippet }) {
  const url = webAddress(snippet.fallback.url)
  return (
    <>
      <p className="snippet-text">{shownLines(snippet.fallback.text)}</p>
      {url ? (
        <p className="snippet-link">
          <a href={url} target="_blank" rel="noreferrer noopener">
            {shown(url)}
          </a>
        </p>
      ) : null}
    </>
  )
}

/**
 * One snippet: its kind, who provided it and how far to trust it, then its
 * view, or its fallback when RW has no view for the kind or the view cannot
 * draw what the snippet holds.
 */
export function SnippetView({ snippet, diff }: ViewProps) {
  const view = viewFor(snippet)
  const drawn = view?.({ snippet, diff })
  return (
    <aside className="snippet" aria-label={`Snippet: ${shown(snippet.kind)}`}>
      <p className="snippet-facts">
        <code>{shown(snippet.kind)}</code>
        <span className={`trust trust-${snippet.trust}`}>{TRUST[snippet.trust]}</span>
        {snippet.provider !== 'rw' ? <span>from {shown(snippet.provider)}</span> : null}
        {drawn === undefined && view === undefined ? <span>shown as text: RW has no view for this kind</span> : null}
      </p>
      {drawn ?? <Fallback snippet={snippet} />}
    </aside>
  )
}
