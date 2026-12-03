import { useQuery } from '@tanstack/react-query'
import { FileView } from './FileView.tsx'
import { describeSubject } from './describe.ts'
import { countLines, displayPath } from './patch.ts'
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
        <p className="subject">{data ? describeSubject(data.subject) : ' '}</p>
        {data && totals ? (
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
        ) : data.files.length === 0 ? (
          <p role="status">No changes.</p>
        ) : (
          data.files.map((file) => <FileView key={`${file.status}:${displayPath(file)}`} file={file} />)
        )}
      </main>
    </>
  )
}
