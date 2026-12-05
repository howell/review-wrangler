import { useQuery } from '@tanstack/react-query'
import { FileView } from './FileView.tsx'
import { describeSubject } from './describe.ts'
import { countLines } from './patch.ts'
import { HttpFailure, call } from './rpc.ts'

function explain(error: unknown): string {
  if (error instanceof HttpFailure && error.status === 401) {
    return 'This browser is not signed in. Open the link that rw serve printed; it works once.'
  }
  if (error instanceof Error) return error.message
  return 'Something went wrong.'
}

export function App() {
  const { data, error, isPending, isFetching, refetch } = useQuery({
    queryKey: ['subject.hunks'],
    queryFn: ({ signal }) => call('subject.hunks', {}, signal),
  })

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
        <button type="button" onClick={() => void refetch()} disabled={isFetching}>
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
            {/* A file's first hunk ID is unique in the subject. Its path is not:
                two names that are not UTF-8 can show the same, and a path whose
                type changed appears twice. */}
            {data.files.map((file, index) => (
              <FileView key={file.hunks[0]?.id ?? index} file={file} />
            ))}
          </>
        )}
      </main>
    </>
  )
}
