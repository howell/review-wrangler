import { useQuery } from '@tanstack/react-query'
import { useCallback, useEffect, useMemo, useState } from 'react'
import { FileView } from './FileView.tsx'
import { MapView } from './MapView.tsx'
import { shown } from './Prose.tsx'
import { describeSubject } from './describe.ts'
import { label, outline, placeOfEachHunk, sameChange } from './mapModel.ts'
import { type Level, type Position, deeper, fromHash, next, previous, settle, toHash, toLevel, up } from './navigation.ts'
import { countLines } from './patch.ts'
import { HttpFailure, call } from './rpc.ts'

function explain(error: unknown): string {
  if (error instanceof HttpFailure && error.status === 401) {
    return 'This browser is not signed in. Open the link that rw serve printed; it works once.'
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
  const { data, error, isPending } = diffQuery
  const isFetching = diffQuery.isFetching || mapQuery.isFetching
  const reload = () => {
    void diffQuery.refetch()
    void mapQuery.refetch()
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
  const wantsFiles = hash === FILES_HASH || (hash === '' && answer?.source !== 'written')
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
      const moves: Record<string, () => Position | undefined> = {
        d: () => deeper(entries, position),
        u: () => up(entries, position),
        n: () => next(entries, position),
        p: () => previous(entries, position),
      }
      const to = /^[0-3]$/.test(event.key)
        ? toLevel(entries, position, Number(event.key) as Level)
        : moves[event.key]?.()
      if (to) go(to)
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [map, entries, position, showMap, go, visit])

  const totals = data ? countLines(data.files) : undefined

  return (
    <>
      <header className="page-header">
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
        <button type="button" onClick={reload} disabled={isFetching}>
          {isFetching ? 'Loading…' : 'Reload'}
        </button>
      </header>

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
            {mapQuery.error ? (
              <p role="alert" className="error">
                The map could not be loaded, so the files are shown without it: {explain(mapQuery.error)}
              </p>
            ) : null}
            {showMap && map && answer && position ? (
              <MapView diff={data} answer={answer} map={map} entries={entries} position={position} go={go} />
            ) : (
              <>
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
                  <FileView key={file.hunks[0]?.id ?? index} file={file} places={map ? places : undefined} />
                ))}
              </>
            )}
          </>
        )}
      </main>
    </>
  )
}
