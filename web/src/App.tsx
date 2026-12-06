import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import type { Commenting } from './Comments.tsx'
import { FileView, type Reviewing } from './FileView.tsx'
import { MapView } from './MapView.tsx'
import { shown } from './Prose.tsx'
import { describeSubject } from './describe.ts'
import { listen, staleAfter, staleOnOpen } from './events.ts'
import { label, leaves, outline, placeOfEachHunk, sameChange } from './mapModel.ts'
import { type Position, deeper, fromHash, next, previous, settle, toHash, toLevel, toggleSource, up } from './navigation.ts'
import { countLines } from './patch.ts'
import type { BrainStatus, CommentAnchor } from './protocol/generated.ts'
import { READ, progressByHunk, scrutinyCalledFor } from './review.ts'
import { HttpFailure, call } from './rpc.ts'

function explain(error: unknown): string {
  if (error instanceof HttpFailure && error.status === 401) {
    return 'This browser is not signed in. Open the link that rw serve printed; it works once.'
  }
  // The browser's own words for a request that reached nobody are "Failed to
  // fetch" in one and "NetworkError when attempting to fetch resource" in another.
  if (error instanceof TypeError) {
    return 'rw did not answer. If it was stopped, start it again with rw review and open the link it prints.'
  }
  if (error instanceof Error) return error.message
  return 'Something went wrong.'
}

/** The address that shows the files in their own order, whatever the map says. */
const FILES_HASH = '#/files'

/** Whether a key press belongs to something the reader is typing into. */
function isTyping(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false
  return target.isContentEditable || ['INPUT', 'TEXTAREA', 'SELECT'].includes(target.tagName)
}

export function App() {
  const diffQuery = useQuery({
    queryKey: ['subject.hunks'],
    queryFn: ({ signal }) => call('subject.hunks', {}, signal),
  })
  const mapQuery = useQuery({
    queryKey: ['map.get'],
    queryFn: ({ signal }) => call('map.get', {}, signal),
  })
  // What the reviewer has accepted. Only a subject whose head stays put has a
  // brain, which is the same subjects that have a map.
  const hasBrain = mapQuery.data !== undefined && mapQuery.data.source !== 'none'
  const brainQuery = useQuery({
    queryKey: ['brain.status'],
    queryFn: ({ signal }) => call('brain.status', {}, signal),
    enabled: hasBrain,
  })
  const queryClient = useQueryClient()
  const change = useMutation({
    // One at a time. `a` on a place with several parts makes a change for
    // each, and each answer is the whole status: sent together, the answer
    // that came last would not be the one that was stored last.
    scope: { id: 'brain' },
    mutationFn: ({ hunks, scrutiny }: { hunks: string[]; scrutiny?: number }) =>
      scrutiny === undefined ? call('brain.forget', { hunks }) : call('brain.accept', { hunks, scrutiny }),
    // The answer is the whole status afterwards, so the page shows what was stored.
    onSuccess: (status: BrainStatus) => queryClient.setQueryData(['brain.status'], status),
  })
  // Comments are kept for the same subjects.
  const commentsQuery = useQuery({
    queryKey: ['comments.list'],
    queryFn: ({ signal }) => call('comments.list', {}, signal),
    enabled: hasBrain,
  })
  type CommentChange =
    | { kind: 'create'; body: string; anchor: CommentAnchor }
    | { kind: 'reply'; id: string; body: string }
    | { kind: 'resolve'; id: string; resolved: boolean }
  const comment = useMutation({
    mutationFn: (change: CommentChange) =>
      change.kind === 'create'
        ? call('comments.create', { body: change.body, anchor: change.anchor })
        : change.kind === 'reply'
          ? call('comments.reply', { id: change.id, body: change.body })
          : call('comments.resolve', { id: change.id, resolved: change.resolved }),
    // The list is asked for again, so the page shows what was stored.
    onSuccess: () => queryClient.invalidateQueries({ queryKey: ['comments.list'] }),
  })
  // The server says when a map, an acceptance or a comment changes, whoever
  // changed it: this page, another one, or `rw` in a terminal. The page then
  // asks again for what that makes out of date.
  const [following, setFollowing] = useState(true)
  useEffect(() => {
    const askAgain = (methods: readonly string[]) => {
      for (const method of methods) void queryClient.invalidateQueries({ queryKey: [method] })
    }
    return listen({
      onOpen: (again) => {
        setFollowing(true)
        askAgain(staleOnOpen(again))
      },
      onEvent: (event) => askAgain(staleAfter(event)),
      onLost: () => setFollowing(false),
    })
  }, [queryClient])
  const { data, error, isPending } = diffQuery
  const isFetching = diffQuery.isFetching || mapQuery.isFetching
  const reload = () => {
    void diffQuery.refetch()
    void mapQuery.refetch()
    if (hasBrain) void brainQuery.refetch()
    if (hasBrain) void commentsQuery.refetch()
  }

  // The map is drawn only over the diff it was written for. The two answers
  // are asked for separately, so a branch that moved between them shows as a
  // mismatch, and the map waits for the next reload.
  const answer = mapQuery.data
  const map = data && !error && answer?.map && sameChange(answer.map, data) ? answer.map : undefined
  const entries = useMemo(() => (map ? outline(map) : []), [map])
  const places = useMemo(() => {
    const found = new Map<string, string>()
    for (const [id, entry] of placeOfEachHunk(entries)) found.set(id, shown(label(entry)))
    return found
  }, [entries])

  // Accepting is offered only over the diff the status was computed for.
  const status = brainQuery.data
  const statusFits =
    status !== undefined &&
    data !== undefined &&
    status.subject.base.tree === data.subject.base.tree &&
    status.subject.head.tree === data.subject.head.tree
  const { mutate, isPending: changing } = change
  const reviewing = useMemo<Reviewing | undefined>(() => {
    if (!statusFits) return undefined
    const holders = placeOfEachHunk(entries)
    return {
      byHunk: progressByHunk(status),
      calledFor: (hunk) => {
        const entry = holders.get(hunk)
        return entry ? scrutinyCalledFor(entries, entry) : 1
      },
      accept: (hunks, scrutiny) => mutate({ hunks, scrutiny }),
      forget: (hunks) => mutate({ hunks }),
      busy: changing,
    }
  }, [statusFits, status, entries, mutate, changing])

  const { mutate: changeComment, isPending: commentChanging } = comment
  const listed = commentsQuery.data
  const commenting = useMemo<Commenting | undefined>(() => {
    if (!listed) return undefined
    return {
      comments: listed.comments,
      create: (body, anchor) => changeComment({ kind: 'create', body, anchor }),
      reply: (id, body) => changeComment({ kind: 'reply', id, body }),
      resolve: (id, resolved) => changeComment({ kind: 'resolve', id, resolved }),
      busy: commentChanging,
    }
  }, [listed, changeComment, commentChanging])

  // Where the reader is lives in the address bar, so that Back steps out
  // again and a reload stays put.
  const [hash, setHash] = useState(() => window.location.hash)
  useEffect(() => {
    const read = () => setHash(window.location.hash)
    window.addEventListener('popstate', read)
    window.addEventListener('hashchange', read)
    return () => {
      window.removeEventListener('popstate', read)
      window.removeEventListener('hashchange', read)
    }
  }, [])
  const visit = useCallback((to: string) => {
    window.history.pushState(null, '', to)
    setHash(to)
  }, [])
  const go = useCallback((to: Position) => visit(toHash(to)), [visit])
  // A map somebody wrote opens as a map. The starting map has every hunk in
  // Unmapped and offers nothing the files do not, so it opens as files.
  // That is decided once, by the first answer. A map that is written while
  // the page is open is offered, and the reader is left where they are.
  const [openedWith, setOpenedWith] = useState<typeof answer>()
  if (answer && !openedWith) setOpenedWith(answer)
  const arrivedSince = hash === '' && openedWith !== undefined && openedWith.source !== 'written' && answer?.source === 'written'
  const wantsFiles = hash === FILES_HASH || (hash === '' && (openedWith ?? answer)?.source !== 'written')
  const showMap = map !== undefined && !wantsFiles
  const position = useMemo<Position | undefined>(() => {
    const root = entries[0]
    if (!root) return undefined
    return settle(entries, fromHash(hash) ?? { place: root.place, source: false })
  }, [entries, hash])

  useEffect(() => {
    if (!map || !position) return
    const onKey = (event: KeyboardEvent) => {
      if (event.defaultPrevented || event.metaKey || event.ctrlKey || event.altKey || isTyping(event.target)) return
      if (event.key === 'f') {
        visit(showMap ? FILES_HASH : toHash(position))
        return
      }
      if (!showMap) return
      if (event.key === 'a') {
        // Accepting is done where the source is shown: `a` accepts what this page shows.
        if (!position.source || !reviewing || reviewing.busy) return
        for (const part of leaves(entries, position.place)) {
          if (part.own.length > 0) reviewing.accept(part.own, Math.max(READ, scrutinyCalledFor(entries, part)))
        }
        return
      }
      const moves: Record<string, () => Position | undefined> = {
        d: () => deeper(entries, position),
        u: () => up(entries, position),
        n: () => next(entries, position),
        p: () => previous(entries, position),
        // The source of the place the reader is at, and back to its words.
        s: () => toggleSource(entries, position),
      }
      // A digit is a level on the reader's own way down. A map is as deep as its change needs (D-19).
      const to = /^[0-8]$/.test(event.key) ? toLevel(entries, position, Number(event.key)) : moves[event.key]?.()
      if (to) go(to)
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [map, entries, position, showMap, go, visit, reviewing])

  const totals = data ? countLines(data.files) : undefined

  // The header stays at the top of the window, and what sticks beneath it,
  // the outline and each file's name, has to know how tall it is. It is
  // measured when its size changes, which is when the window's width does,
  // and never while the page scrolls.
  const header = useRef<HTMLElement>(null)
  useLayoutEffect(() => {
    const element = header.current
    if (!element || typeof ResizeObserver === 'undefined') return
    const measure = () => document.documentElement.style.setProperty('--header-height', `${element.offsetHeight}px`)
    measure()
    const observer = new ResizeObserver(measure)
    observer.observe(element)
    return () => observer.disconnect()
  }, [])

  return (
    <>
      <header className="page-header" ref={header}>
        <h1>Review Wrangler</h1>
        {/* After a failed reload the last result is out of date, so none of it is shown. */}
        <p className="subject">{data && !error ? describeSubject(data.subject) : ' '}</p>
        {data && totals && !error ? (
          <p className="totals">
            {data.files.length} {data.files.length === 1 ? 'file' : 'files'}, {totals.hunks}{' '}
            {totals.hunks === 1 ? 'hunk' : 'hunks'}, <span className="added">+{totals.added}</span>{' '}
            <span className="removed">−{totals.removed}</span>
          </p>
        ) : null}
        {statusFits && status ? (
          <label className="progress">
            Accepted at source: {status.accepted} of {status.total}
            <progress value={status.accepted} max={Math.max(status.total, 1)} />
          </label>
        ) : null}
        {map && position ? (
          <span className="view-toggle" role="group" aria-label="View">
            <button type="button" aria-pressed={showMap} onClick={() => go(position)}>
              Map
            </button>
            <button type="button" aria-pressed={!showMap} onClick={() => visit(FILES_HASH)}>
              Files
            </button>
          </span>
        ) : null}
        {/* One word whatever it is doing. The page asks again each time its tab is
            looked at, and a button that changed its width then shifted the header. */}
        <button type="button" onClick={reload} disabled={isFetching} aria-busy={isFetching}>
          Reload
        </button>
      </header>
      {following ? null : (
        <p role="status" className="not-following">
          Not connected to rw. This page shows what it last had, and will not follow changes made elsewhere until it is
          connected again.
        </p>
      )}

      <main>
        {isPending ? (
          <p role="status">Loading the diff…</p>
        ) : error ? (
          <p role="alert" className="error">
            {explain(error)}
          </p>
        ) : data.files.length === 0 && !data.subject.notes?.length ? (
          <p role="status">No changes.</p>
        ) : (
          <>
            {data.subject.notes?.length ? (
              <ul className="notes" aria-label="Left out of this diff">
                {data.subject.notes.map((note) => (
                  <li key={note}>{note}</li>
                ))}
              </ul>
            ) : null}
            {change.error ?? comment.error ? (
              <p role="alert" className="error">
                That was not stored: {explain(change.error ?? comment.error)}
              </p>
            ) : null}
            {status && status.unmatched > 0 ? (
              <p className="map-byline" role="note">
                {status.unmatched} {status.unmatched === 1 ? 'line or hunk you accepted is' : 'lines or hunks you accepted are'}{' '}
                not in this revision as you read {status.unmatched === 1 ? 'it' : 'them'}: edited or taken back since.
              </p>
            ) : null}
            {mapQuery.error ? (
              <p role="alert" className="error">
                The map could not be loaded, so the files are shown without it: {explain(mapQuery.error)}
              </p>
            ) : null}
            {showMap && map && answer && position ? (
              <MapView
                diff={data}
                answer={answer}
                map={map}
                entries={entries}
                position={position}
                go={go}
                reviewing={reviewing}
                commenting={commenting}
              />
            ) : (
              <>
                {arrivedSince && map && position ? (
                  <p className="map-byline" role="note">
                    A map of this change has been written since this page opened.{' '}
                    <button type="button" onClick={() => go(position)}>
                      Show the map
                    </button>
                  </p>
                ) : null}
                {answer?.source === 'starting' && map ? (
                  <p className="map-byline" role="note">
                    Nobody has written a map of this change yet, so the files are shown in their own order. A person or
                    an agent can write one, starting from <code>rw map init</code>.
                  </p>
                ) : null}
                {/* A file's first hunk ID is unique in the subject. Its path is not:
                    two names that are not UTF-8 can show the same, and a path whose
                    type changed appears twice. */}
                {data.files.map((file, index) => (
                  <FileView
                    key={file.hunks[0]?.id ?? index}
                    file={file}
                    // The starting map puts every hunk in Unmapped, which is no news on every row.
                    places={map && answer?.source === 'written' ? places : undefined}
                    reviewing={reviewing}
                    commenting={commenting}
                  />
                ))}
              </>
            )}
          </>
        )}
      </main>
    </>
  )
}
