// Words for subjects and files.
import type { FileDiff, Subject } from './protocol/generated.ts'

const short = (id: string) => id.slice(0, 7)

/** A subject in words, such as "feature (7e0a93f) against its merge base 3bea1cb". */
export function describeSubject(subject: Subject): string {
  const { base, head } = subject
  const headName = head.name ?? short(head.id)
  switch (subject.kind) {
    case 'worktree':
      return base.kind === 'commit'
        ? `Working tree against HEAD (${base.name ?? 'detached'}, ${short(base.id)})`
        : 'Working tree of a repository with no commits yet'
    case 'branch':
    case 'range':
      return `${headName} (${short(head.id)}) against its merge base ${short(base.id)}`
    case 'pr':
      return `Pull request ${subject.pr ?? '?'} (${short(head.id)}) against its merge base ${short(base.id)}`
  }
}

/** Why a file has one hunk with no lines. */
export function describeNoLines(file: FileDiff): string {
  const submodule = file.oldMode === '160000' || file.newMode === '160000'
  if (submodule) return 'Submodule moved to another commit'
  if (file.binary) return 'Binary file'
  switch (file.status) {
    case 'renamed':
      return 'Renamed without changes'
    case 'copied':
      return 'Copied without changes'
    case 'added':
      return 'Empty file added'
    case 'deleted':
      return 'Empty file deleted'
    case 'modified':
      return file.oldMode !== file.newMode
        ? `Mode changed from ${file.oldMode} to ${file.newMode}`
        : 'No changed lines'
  }
}

/** A file's status as a label. */
export function statusLabel(file: FileDiff): string {
  switch (file.status) {
    case 'added':
      return 'Added'
    case 'deleted':
      return 'Deleted'
    case 'modified':
      return 'Modified'
    case 'renamed':
      return `Renamed, ${file.similarity ?? 100}% similar`
    case 'copied':
      return `Copied, ${file.similarity ?? 100}% similar`
  }
}
