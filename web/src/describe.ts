// Words for subjects and files.
import type { FileDiff, Hunk, Subject } from './protocol/generated.ts'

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
    case 'snapshot':
      return base.kind === 'commit'
        ? `Snapshot ${subject.snapshot ?? '?'} of the working tree (${short(head.id)}) against the HEAD it was taken from (${short(base.id)})`
        : `Snapshot ${subject.snapshot ?? '?'} of the working tree (${short(head.id)}), taken before the first commit`
  }
}

const MODE_EXECUTABLE = '100755'
const MODE_LINK = '120000'
const MODE_SUBMODULE = '160000'

/** What a git mode says an entry is, when it is not an ordinary file. */
function unusualKind(mode: string | null | undefined): string | undefined {
  switch (mode) {
    case MODE_EXECUTABLE:
      return 'executable'
    case MODE_LINK:
      return 'symbolic link'
    case MODE_SUBMODULE:
      return 'submodule'
    default:
      return undefined
  }
}

/**
 * What the reader must be told about a file's mode and type. A diff of lines
 * shows none of this, and each of these changes what the file does: a script
 * made executable, a link pointed elsewhere, a file that is really a link.
 */
export function modeFacts(file: FileDiff): string[] {
  const { oldMode, newMode } = file
  if (oldMode != null && newMode != null && oldMode !== newMode) {
    const regular = (mode: string) => mode.startsWith('100')
    const meaning = !regular(oldMode) || !regular(newMode)
      ? ''
      : newMode === MODE_EXECUTABLE
        ? ', now executable'
        : ', no longer executable'
    return [`mode ${oldMode} → ${newMode}${meaning}`]
  }
  const mode = newMode ?? oldMode
  const kind = unusualKind(mode)
  if (kind === undefined) return []
  const tense = newMode == null ? 'was ' : ''
  const facts = [`${tense}${kind === 'executable' ? kind : `a ${kind}`} (mode ${mode})`]
  if (mode === MODE_LINK && !file.binary) facts.push('the line shown is where the link points')
  return facts
}

/**
 * What a hunk with no lines is, in words. A change of mode is a hunk of its
 * own; any other says why the file's content has no lines to show.
 */
export function describeHunkWithoutLines(file: FileDiff, hunk: Hunk): string {
  if (hunk.modeChange != null) return `Mode changed from ${hunk.modeChange.old} to ${hunk.modeChange.new}`
  return describeNoLines(file)
}

/** Why a file's content has no lines to show. Its mode, if that changed, has a hunk of its own. */
export function describeNoLines(file: FileDiff): string {
  const wasSubmodule = file.oldMode === MODE_SUBMODULE
  const isSubmodule = file.newMode === MODE_SUBMODULE
  if (wasSubmodule && isSubmodule) {
    return `Submodule moved from commit ${short(file.oldBlob ?? '')} to ${short(file.newBlob ?? '')}`
  }
  if (isSubmodule) return `Submodule added at commit ${short(file.newBlob ?? '')}`
  if (wasSubmodule) return `Submodule removed; it was at commit ${short(file.oldBlob ?? '')}`
  if (file.binary) return 'Binary file'
  if (file.tooLarge) return 'Too large to diff line by line: over 500,000 lines or 50 MiB'
  const modeChanged = file.oldMode != null && file.newMode != null && file.oldMode !== file.newMode
  switch (file.status) {
    case 'renamed':
      return modeChanged ? 'Renamed, content unchanged' : 'Renamed without changes'
    case 'copied':
      return modeChanged ? 'Copied, content unchanged' : 'Copied without changes'
    case 'added':
      return 'Empty file added'
    case 'deleted':
      return 'Empty file deleted'
    case 'modified':
      return 'No changed lines'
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
