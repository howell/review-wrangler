import { FileDiff as DiffView } from '@pierre/diffs/react'
import { useMemo, useState } from 'react'
import { describeNoLines, statusLabel } from './describe.ts'
import { displayPath, hasCarriageReturns, hasLines } from './patch.ts'
import type { FileDiff } from './protocol/generated.ts'
import { toRendererDiff } from './renderer.ts'

/** Files with more changed lines than this start collapsed, so the page opens quickly. */
const LARGE_FILE_LINES = 2000

const rendererOptions = {
  disableFileHeader: true,
  diffStyle: 'unified',
  themeType: 'system',
  // Each hunk's header line, which carries RW's hunk ID.
  hunkSeparators: 'metadata',
  // The JavaScript highlighter: the page's content security policy allows no WebAssembly.
  preferredHighlighter: 'shiki-js',
} as const

export function FileView({ file }: { file: FileDiff }) {
  const changedLines = file.hunks.reduce((total, hunk) => total + hunk.added + hunk.removed, 0)
  const [open, setOpen] = useState(changedLines <= LARGE_FILE_LINES)
  const drawable = hasLines(file)
  const rendererDiff = useMemo(
    () => (drawable && open ? toRendererDiff(file) : undefined),
    [file, drawable, open],
  )
  const path = displayPath(file)
  const moved = file.status === 'renamed' || file.status === 'copied'

  return (
    <section className="file" aria-label={path}>
      <header className="file-header">
        <h2 className="file-path">
          {moved && file.oldPath != null ? (
            <>
              <span className="file-old-path">{file.oldPath}</span>
              <span aria-label="to"> → </span>
            </>
          ) : null}
          {path}
        </h2>
        <p className="file-facts">
          <span className={`status status-${file.status}`}>{statusLabel(file)}</span>
          {drawable ? (
            <span className="counts">
              <span className="added">+{file.hunks.reduce((n, hunk) => n + hunk.added, 0)}</span>{' '}
              <span className="removed">−{file.hunks.reduce((n, hunk) => n + hunk.removed, 0)}</span>
            </span>
          ) : null}
          {file.oldMode != null && file.newMode != null && file.oldMode !== file.newMode && drawable ? (
            <span>
              mode {file.oldMode} → {file.newMode}
            </span>
          ) : null}
          {hasCarriageReturns(file) ? <span>has CRLF line endings</span> : null}
        </p>
      </header>

      {!drawable ? (
        <p className="no-lines">
          {describeNoLines(file)} <code className="hunk-id">{file.hunks[0]?.id}</code>
        </p>
      ) : !open ? (
        <p className="no-lines">
          {changedLines.toLocaleString()} changed lines.{' '}
          <button type="button" onClick={() => setOpen(true)}>
            Show this file
          </button>
        </p>
      ) : rendererDiff ? (
        <DiffView fileDiff={rendererDiff} options={rendererOptions} />
      ) : (
        <p className="no-lines" role="alert">
          This file's diff could not be drawn. <code>rw diff</code> shows it as text.
        </p>
      )}
    </section>
  )
}
