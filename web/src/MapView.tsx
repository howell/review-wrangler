// The map view: an outline, and the page for wherever the reader is, at
// whatever depth the map has there (D-19; M1 scope). A page is drawn by what
// its place holds, not by how deep it is: the overview, a chapter that holds
// chapters, a chapter that holds hunks, or the source itself, which is drawn
// from RW's hunks by the same component the file view uses.
import { useEffect, useMemo, useRef } from 'react'
import { CommentForm, type Commenting, Threads, nodeAnchor } from './Comments.tsx'
import { FileView, type Reviewing } from './FileView.tsx'
import { Body, shown } from './Prose.tsx'
import { describeHunkWithoutLines } from './describe.ts'
import { showHidden } from './display.ts'
import {
  type Entry,
  ROOT_TITLE,
  entryAt,
  filesHolding,
  firstWords,
  hunksById,
  label,
  leaves,
  placeKey,
  samePlace,
  totalsOf,
} from './mapModel.ts'
import { type Position, deepestLevel, deeper, levelOf, next, previous, toLevel, toggleSource, trail, up } from './navigation.ts'
import { displayPath } from './patch.ts'
import type { MapAuthor, MapNode, MapView as MapAnswer, RwMap, SubjectDiff } from './protocol/generated.ts'
import { CAREFUL, READ, SKIM, progressOf, scrutinyCalledFor } from './review.ts'

function plural(count: number, noun: string): string {
  return `${count.toLocaleString('en-US')} ${noun}${count === 1 ? '' : 's'}`
}

/** A map's authors in words: `claude-code (model-x), Ada`. */
export function describeAuthors(authors: MapAuthor[]): string {
  return authors
    .map((author) => {
      if (author.kind === 'person') return shown(author.name)
      if (author.kind === 'agent') return `${shown(author.name ?? 'an agent')} (${shown(author.model)})`
      return author.model ? `RW (${shown(author.model)})` : 'RW'
    })
    .join(', ')
}

function Risk({ node }: { node: MapNode }) {
  if (!node.risk) return null
  return <span className={`risk risk-${node.risk}`}>{node.risk} risk</span>
}

/** What a set of hunks amounts to: `2 files · +14 −3 · 3 hunks`. */
function Totals({ diff, hunks }: { diff: SubjectDiff; hunks: string[] }) {
  const totals = totalsOf(diff, hunks)
  return (
    <p className="map-totals">
      {plural(totals.files, 'file')} · <span className="added">+{totals.added}</span>{' '}
      <span className="removed">−{totals.removed}</span> · {plural(totals.hunks, 'hunk')}
    </p>
  )
}

/** The hunks an entry holds, one to a line, with where each is. */
function HunkList({ diff, hunks }: { diff: SubjectDiff; hunks: string[] }) {
  const located = hunksById(diff)
  if (hunks.length === 0) return <p className="map-quiet">It covers no hunks.</p>
  return (
    <ul className="map-hunks" aria-label="Hunks">
      {hunks.map((id) => {
        const found = located.get(id)
        if (!found) {
          return (
            <li key={id}>
              <code className="hunk-id">{id}</code> is not a hunk of this change
            </li>
          )
        }
        const { file, hunk } = found
        const range =
          hunk.lines.length === 0
            ? describeHunkWithoutLines(file, hunk)
            : hunk.newLines > 0
              ? `lines ${hunk.newStart}–${hunk.newStart + hunk.newLines - 1}`
              : `lines ${hunk.oldStart}–${hunk.oldStart + hunk.oldLines - 1}, removed`
        return (
          <li key={id}>
            <span className="file-path">{showHidden(displayPath(file)).text}</span>{' '}
            <span className="hunk-range">{range}</span>{' '}
            {hunk.lines.length > 0 ? (
              <span className="counts">
                <span className="added">+{hunk.added}</span> <span className="removed">−{hunk.removed}</span>
              </span>
            ) : (
              <span />
            )}{' '}
            <code className="hunk-id">{id}</code>
          </li>
        )
      })}
    </ul>
  )
}

interface PageProps {
  diff: SubjectDiff
  entries: Entry[]
  entry: Entry
  position: Position
  go: (to: Position) => void
  reviewing?: Reviewing
  commenting?: Commenting
}

/** How much of some hunks is accepted: `9 of 14 accepted`. Nothing when the subject has no brain. */
function Accepted({ reviewing, hunks }: { reviewing?: Reviewing; hunks: string[] }) {
  if (!reviewing) return null
  const { accepted, total } = progressOf(reviewing.byHunk, hunks)
  if (total === 0) return null
  return (
    <span className={`accepted-count${accepted === total ? ' accepted-all' : ''}`}>
      {accepted} of {total} accepted
    </span>
  )
}

/**
 * The buttons that step out, in and across from a page. Each is always in
 * the same place, whatever the titles around it: four columns of one width,
 * with a title too long for its column cut short on the screen and whole
 * in the button's name and its tooltip. A row that wrapped with its titles
 * put Next somewhere new on every page.
 */
function Steps({ entries, position, go }: Pick<PageProps, 'entries' | 'position' | 'go'>) {
  const moves: [string, Position][] = [
    ['Up', up(entries, position)],
    ['Deeper', deeper(entries, position)],
    ['Previous', previous(entries, position)],
    ['Next', next(entries, position)],
  ]
  return (
    <p className="map-steps">
      {moves.map(([name, to]) => {
        const here = samePlace(to.place, position.place) && to.source === position.source
        const target = entryAt(entries, to.place)
        const where = shown(to.source ? `source of ${target ? label(target) : ''}` : target ? label(target) : '')
        return (
          <button key={name} type="button" disabled={here} title={here ? undefined : `${name}: ${where}`} onClick={() => go(to)}>
            <span className="step-name">{name}</span>
            {here ? null : <span className="step-where">: {where}</span>}
          </button>
        )
      })}
    </p>
  )
}

/** A card for a chapter or for Unmapped, which leads to its page. */
function Card({
  diff,
  entry,
  go,
  reviewing,
}: {
  diff: SubjectDiff
  entry: Entry
  go: (to: Position) => void
  reviewing?: Reviewing
}) {
  const words = entry.node ? firstWords(entry.node) : 'Hunks that no chapter covers.'
  return (
    <li className="map-card">
      <h3>
        <button type="button" className="map-card-title" onClick={() => go({ place: entry.place, source: false })}>
          {shown(label(entry))}
        </button>
      </h3>
      {entry.node ? <Risk node={entry.node} /> : null}
      {entry.node?.kind === 'pattern' ? <span className="map-kind">pattern</span> : null}
      {words ? <p>{shown(words)}</p> : null}
      <Totals diff={diff} hunks={entry.hunks} />
      <p className="map-quiet">
        <Accepted reviewing={reviewing} hunks={entry.hunks} />
      </p>
    </li>
  )
}

function Overview({
  diff,
  entries,
  entry,
  go,
  answer,
  map,
  reviewing,
  commenting,
}: PageProps & { answer: MapAnswer; map: RwMap }) {
  // Comments whose lines or chapter are no longer there are kept, and listed here.
  const adrift = commenting?.comments.filter((placed) => !placed.placed) ?? []
  const open = commenting?.comments.filter((placed) => placed.comment.replyTo == null && placed.comment.state !== 'resolved') ?? []
  const all = diff.files.reduce((count, file) => count + file.hunks.length, 0)
  const chapters = entries.filter((other) => other.depth === 1 && other.place.kind === 'node')
  const failing = answer.report && !answer.report.valid ? answer.report : undefined
  const cards = entry.children.map((child) => {
    const childEntry = entryAt(entries, child)
    return childEntry ? <Card key={placeKey(child)} diff={diff} entry={childEntry} go={go} reviewing={reviewing} /> : null
  })
  // The page's words, then its parts. In a very wide window the two stand side by side.
  return (
    <div className="map-columns">
      <div className="map-words">
        <p className="map-byline">
          {answer.source === 'starting' ? (
            <>
              Nobody has written a map of this change yet. RW computed this one from the diff, so every hunk is in
              Unmapped. <code>rw map init</code> writes it to a file to start from.
            </>
          ) : (
            <>
              Map by {describeAuthors(map.provenance.authors)} · revision <code>{answer.revision}</code> · written{' '}
              {shown(map.provenance.createdAt)}
            </>
          )}
        </p>
        {failing ? (
          <div role="alert" className="map-failing">
            <p>
              This map no longer passes RW&rsquo;s checks: {plural(failing.problems.length, 'problem')}.{' '}
              <code>rw map validate</code> lists them.
            </p>
            <ul>
              {failing.problems.slice(0, 5).map((problem, index) => (
                <li key={index}>
                  Rule {problem.rule}: {shown(problem.message)}
                </li>
              ))}
            </ul>
          </div>
        ) : null}
        {entry.node ? <Body node={entry.node} diff={diff} /> : null}

        {map.claims.length > 0 ? (
          <section aria-labelledby="claims-heading">
            <h3 id="claims-heading">Claims</h3>
            <ul className="map-claims">
              {map.claims.map((claim, index) => (
                <li key={index}>
                  {shown(claim.text)} <span className="map-quiet">({claim.status}, from the {claim.source})</span>
                </li>
              ))}
            </ul>
          </section>
        ) : null}

        <section aria-labelledby="coverage-heading">
          <h3 id="coverage-heading">Coverage</h3>
          <p>
            {plural(all, 'hunk')}: {(entry.hunks.length - map.unmapped.length).toLocaleString('en-US')} in{' '}
            {entry.own.length > 0 ? 'the overview' : plural(chapters.length, 'chapter')},{' '}
            {map.unmapped.length.toLocaleString('en-US')} unmapped.
          </p>
        </section>

        {commenting && commenting.comments.length > 0 ? (
          <section aria-labelledby="comments-heading">
            <h3 id="comments-heading">Comments</h3>
            <p>
              {plural(open.length, 'open comment')}. <code>rw comments export</code> prints them as markdown for the
              author&rsquo;s agent.
            </p>
            {adrift.length > 0 ? (
              <>
                <p className="map-quiet">
                  Written about an earlier revision. The code or the map has changed there since, and they are kept:
                </p>
                <Threads commenting={commenting} comments={adrift} label="Comments about an earlier revision" />
              </>
            ) : null}
          </section>
        ) : null}
      </div>

      {entry.own.length > 0 ? (
        // The map is the overview alone (D-19): its hunks are listed where the cards
        // would be, and what it leaves unmapped has its card beneath them.
        <section className="map-parts" aria-labelledby="hunks-heading">
          <h3 id="hunks-heading">Hunks</h3>
          <HunkList diff={diff} hunks={entry.own} />
          {entry.children.length > 0 ? (
            <>
              <h3>Not covered</h3>
              <ol className="map-cards">{cards}</ol>
            </>
          ) : null}
        </section>
      ) : entry.children.length > 0 ? (
        <section className="map-parts" aria-labelledby="chapters-heading">
          <h3 id="chapters-heading">Chapters</h3>
          <ol className="map-cards">{cards}</ol>
        </section>
      ) : null}
    </div>
  )
}

function NodePage({ diff, entries, entry, go, reviewing, commenting }: PageProps) {
  const node = entry.node
  const about = commenting && node ? commenting.comments.filter((placed) => placed.placed && nodeAnchor(placed) === node.id) : []
  return (
    <div className="map-columns">
      <div className="map-words">
        {entry.node ? (
          <p className="map-facts">
            <Risk node={entry.node} />
            {entry.node.kind === 'pattern' ? <span className="map-kind">pattern</span> : null}
          </p>
        ) : (
          <p className="map-byline">
            Hunks that no chapter covers. A map accounts for every hunk: one that is not in a chapter is listed here.
          </p>
        )}
        <Totals diff={diff} hunks={entry.hunks} />
        {entry.node ? <Body node={entry.node} diff={diff} /> : null}
        {commenting && node ? (
          <section aria-label="Comments on this chapter" className="chapter-comments">
            <Threads commenting={commenting} comments={about} label={`Comments on ${shown(label(entry))}`} />
            <CommentForm
              label="Comment on this chapter"
              busy={commenting.busy}
              onSave={(body) => commenting.create(body, { node: node.id })}
            />
          </section>
        ) : null}
      </div>
      {entry.children.length > 0 ? (
        <section className="map-parts" aria-labelledby="chapters-heading">
          <h3 id="chapters-heading">Chapters</h3>
          <ol className="map-cards">
            {entry.children.map((child) => {
              const childEntry = entryAt(entries, child)
              return childEntry ? (
                <Card key={placeKey(child)} diff={diff} entry={childEntry} go={go} reviewing={reviewing} />
              ) : null
            })}
          </ol>
        </section>
      ) : (
        <section className="map-parts" aria-labelledby="hunks-heading">
          <h3 id="hunks-heading">Hunks</h3>
          <HunkList diff={diff} hunks={entry.hunks} />
        </section>
      )}
    </div>
  )
}

/** The source of a place: the hunks themselves, under each leaf that holds them, in map order. */
function Source({ diff, entries, entry, reviewing, commenting }: PageProps) {
  // Each part's files, cut down to its hunks. They are worked out once for a
  // place and a diff and kept: a file handed over anew is parsed and drawn
  // anew, and accepting one hunk would then draw every diff on the page again.
  const parts = useMemo(
    () => leaves(entries, entry.place).map((part) => ({ part, files: filesHolding(diff, part.own) })),
    [entries, entry, diff],
  )
  if (parts.every(({ part }) => part.own.length === 0)) return <p className="map-quiet">It covers no hunks.</p>
  return (
    <>
      {parts.map(({ part, files }) => {
        const calledFor = scrutinyCalledFor(entries, part)
        const progress = reviewing ? progressOf(reviewing.byHunk, part.own) : undefined
        const done = progress !== undefined && progress.total > 0 && progress.accepted === progress.total
        return (
          <section key={placeKey(part.place)} className="map-source-part" aria-label={shown(label(part))}>
            {parts.length > 1 ? <h3>{shown(label(part))}</h3> : null}
            {reviewing && part.own.length > 0 ? (
              <p className="accept-bar">
                <Accepted reviewing={reviewing} hunks={part.own} />
                {(
                  [
                    ['Skim', SKIM],
                    ['Accept', READ],
                    ['Accept with care', CAREFUL],
                  ] as const
                ).map(([name, scrutiny]) => (
                  <button
                    key={name}
                    type="button"
                    // The one this place calls for is the usual one, until it has been done.
                    className={scrutiny === Math.max(READ, calledFor) && !done ? 'primary' : undefined}
                    disabled={reviewing.busy}
                    onClick={() => reviewing.accept(part.own, scrutiny)}
                  >
                    {name}
                    {scrutiny === Math.max(READ, calledFor) ? ' all here' : ''}
                  </button>
                ))}
                <button type="button" className="quiet" disabled={reviewing.busy} onClick={() => reviewing.forget(part.own)}>
                  Forget
                </button>
                {calledFor > READ ? <span className="map-quiet">This chapter is high risk: it calls for care.</span> : null}
              </p>
            ) : null}
            {files.map((file) => (
              <FileView
                key={file.hunks[0]!.id}
                file={file}
                headingLevel={4}
                reviewing={reviewing}
                commenting={commenting}
              />
            ))}
          </section>
        )
      })}
    </>
  )
}

export interface MapViewProps {
  diff: SubjectDiff
  answer: MapAnswer
  map: RwMap
  entries: Entry[]
  position: Position
  go: (to: Position) => void
  /** Present when the subject has a brain. */
  reviewing?: Reviewing
  /** Present when the subject can be commented on. */
  commenting?: Commenting
}

/**
 * Breadcrumbs (D-19): the way down to this page from the overview, each step
 * but the last a way back to it. The overview has none: it is where they start.
 */
function Trail({ entries, position, go }: Pick<PageProps, 'entries' | 'position' | 'go'>) {
  const steps = trail(entries, position)
  if (steps.length < 2) return null
  return (
    <nav className="map-trail" aria-label="Breadcrumbs">
      <ol>
        {steps.map((step, index) => {
          const entry = entryAt(entries, step.place)
          const name = step.source ? 'Source' : entry ? shown(label(entry)) : ''
          return (
            <li key={`${placeKey(step.place)}/${step.source}`}>
              {index === steps.length - 1 ? (
                <span aria-current="page">{name}</span>
              ) : (
                <button type="button" onClick={() => go(step)}>
                  {name}
                </button>
              )}
            </li>
          )
        })}
      </ol>
    </nav>
  )
}

/**
 * Scrolls the outline, and only the outline, so that the place the reader is
 * at shows in it. The outline has a scroll of its own beside a long page.
 */
function showInOutline(outline: HTMLElement | null) {
  const current = outline?.querySelector<HTMLElement>('[aria-current="true"]')?.closest('li')
  if (!outline || !current) return
  const box = outline.getBoundingClientRect()
  const row = current.getBoundingClientRect()
  // A little of what is above and below, so that the reader sees where in the map this is.
  const margin = Math.min(48, box.height / 4)
  if (row.top < box.top + margin) outline.scrollTop -= box.top + margin - row.top
  else if (row.bottom > box.bottom - margin) outline.scrollTop += row.bottom - (box.bottom - margin)
}

export function MapView({ diff, answer, map, entries, position, go, reviewing, commenting }: MapViewProps) {
  const entry = entryAt(entries, position.place) ?? entries[0]!
  const level = levelOf(entries, position)
  const sourceSwitch = toggleSource(entries, position)
  const heading = useRef<HTMLHeadingElement>(null)
  const outline = useRef<HTMLElement>(null)
  // A move puts the reader at the top of the new page, and tells a screen
  // reader where that is. The page is scrolled to its top by hand: focus
  // alone leaves it wherever the browser thinks shows the heading, which is
  // with the breadcrumbs above it out of sight as often as not.
  const key = `${placeKey(position.place)}/${position.source}`
  const first = useRef(true)
  useEffect(() => {
    showInOutline(outline.current)
    if (first.current) {
      first.current = false
      return
    }
    window.scrollTo(0, 0)
    // In one column the outline is above the page: go past it to the page.
    const page = heading.current?.closest('section')
    if (page && page.getBoundingClientRect().top > window.innerHeight / 2) page.scrollIntoView()
    heading.current?.focus({ preventScroll: true })
  }, [key])
  // The outline's rows grow after it is first drawn, when what is accepted
  // arrives and each row gains a line, and its box changes with the window.
  // Either can put the reader's place out of view, so it is shown again
  // whenever the outline or what it holds changes size. Scrolling the
  // outline by hand changes neither, and is left alone.
  useEffect(() => {
    const nav = outline.current
    if (!nav || typeof ResizeObserver === 'undefined') return
    const observer = new ResizeObserver(() => showInOutline(nav))
    observer.observe(nav)
    if (nav.firstElementChild) observer.observe(nav.firstElementChild)
    return () => observer.disconnect()
  }, [])

  const title = entry.depth === 0 ? shown(map.root.title) : shown(label(entry))
  const props: PageProps = { diff, entries, entry, position, go, reviewing, commenting }
  return (
    <div className="map">
      <nav className="map-levels" aria-label="Zoom level">
        {/* One button for each level this map has. The one the reader's place is at is pressed. */}
        {Array.from({ length: deepestLevel(entries) + 1 }, (_, tab) => {
          const to = toLevel(entries, position, tab)
          return (
            <button
              key={tab}
              type="button"
              aria-pressed={level === tab}
              disabled={to === undefined}
              onClick={() => to && go(to)}
            >
              {tab === 0 ? '0 Overview' : `Level ${tab}`}
            </button>
          )
        })}
        {/* The source is below every place, so it is a switch of its own and not a level. */}
        <button
          type="button"
          className="map-source-switch"
          aria-pressed={position.source}
          disabled={sourceSwitch === undefined}
          onClick={() => sourceSwitch && go(sourceSwitch)}
        >
          Source
        </button>
        <span className="map-keys">
          Keys: <kbd>d</kbd> deeper, <kbd>u</kbd> up, <kbd>n</kbd> next, <kbd>p</kbd> previous, <kbd>0</kbd> to{' '}
          <kbd>8</kbd> level, <kbd>s</kbd> source, <kbd>f</kbd> files, <kbd>a</kbd> accept what the source shows
        </span>
      </nav>

      <nav className="map-outline" aria-label="Map outline" ref={outline}>
        <ol>
          {entries.map((item) => (
            <li key={placeKey(item.place)} className={`depth-${item.depth}`}>
              <button
                type="button"
                aria-current={samePlace(item.place, position.place) ? 'true' : undefined}
                onClick={() => go({ place: item.place, source: false })}
              >
                {item.depth === 0 ? ROOT_TITLE : shown(label(item))}
                {item.place.kind === 'unmapped' ? ` (${item.hunks.length})` : ''}
              </button>
              {item.node?.risk ? <Risk node={item.node} /> : null}
              {item.depth > 0 ? <Accepted reviewing={reviewing} hunks={item.hunks} /> : null}
            </li>
          ))}
        </ol>
      </nav>

      <section className="map-page" aria-labelledby="map-page-heading">
        <Trail entries={entries} position={position} go={go} />
        <h2 id="map-page-heading" tabIndex={-1} ref={heading}>
          {position.source ? `Source of ${title}` : title}
        </h2>
        <Steps entries={entries} position={position} go={go} />
        {position.source ? (
          <Source {...props} />
        ) : entry.depth === 0 ? (
          <Overview {...props} answer={answer} map={map} />
        ) : (
          <NodePage {...props} />
        )}
      </section>
    </div>
  )
}
