// The renderer's stand-in for the tests that run without a browser.
//
// The real one draws into a shadow root with its own highlighter, which a
// test under jsdom has no use for. This shows which hunks it was handed,
// and draws whatever the page asked it to put between the lines: each
// hunk's own row and each thread of comments. What the real renderer draws
// is checked in a browser, by the tests in web/e2e.
import type { ReactNode } from 'react'

interface Handed {
  fileDiff: { hunks: { hunkContext?: string }[] }
  lineAnnotations?: unknown[]
  renderAnnotation?: (annotation: never) => ReactNode
}

export function FileDiff({ fileDiff, lineAnnotations, renderAnnotation }: Handed) {
  return (
    <div>
      <pre data-testid="diff">{fileDiff.hunks.map((hunk) => hunk.hunkContext).join(' ')}</pre>
      {renderAnnotation
        ? lineAnnotations?.map((annotation, index) => <div key={index}>{renderAnnotation(annotation as never)}</div>)
        : null}
    </div>
  )
}
