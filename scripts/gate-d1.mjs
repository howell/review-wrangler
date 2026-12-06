// Counts dogfood gate D1 from RW's local log (docs/bible.md: M1 exit, and
// Dogfooding → Measuring it).
//
//   node scripts/gate-d1.mjs [log file]
//
// Without an argument it reads .git/rw/log.jsonl of the repository it is run
// in. It prints one line for each change that had a draft map handed to
// `rw map draft`, oldest first, and then the two counts the gate asks for:
//
//   - how many of the last ten changes were reviewed in RW, and
//   - for how many of them the draft passed after no more than two retries,
//     with no hand edits.
//
// A change is one pair of base and head trees. "Reviewed in RW" means that
// `rw review` was opened on it and every changed line was accepted. The log
// is opt-in: nothing is counted that was done while it was off.
//
// A change that was replaced before anyone opened it is not counted: a
// branch drafted again after more commits, or one folded into another. It is
// listed, and what its drafts took is counted with the change that replaced
// it (see `replaced` below).
import { execFileSync, spawnSync } from 'node:child_process'
import { existsSync, readFileSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'

/** The gate's numbers, from the Bible. They are starting values. */
const CHANGES = 10
const MUST_PASS = 8
const RETRIES_ALLOWED = 2

function logPath() {
  if (process.argv[2]) return process.argv[2]
  const common = execFileSync('git', ['rev-parse', '--path-format=absolute', '--git-common-dir'], { encoding: 'utf8' }).trim()
  return join(common, 'rw', 'log.jsonl')
}

const path = logPath()
if (!existsSync(path)) {
  console.error(`No log at ${path}. RW keeps one only when it is turned on: set \`log = true\` in your own config file, or RW_LOG=1.`)
  process.exit(1)
}

const entries = readFileSync(path, 'utf8')
  .split('\n')
  .filter((line) => line.trim() !== '')
  .map((line) => JSON.parse(line))

/** A change, by its two trees. */
const key = (subject) => `${subject.base.tree}-${subject.head.tree}`

/** Each change that had a draft, in the order of its first draft. */
const changes = new Map()
for (const entry of entries) {
  if (!entry.subject?.base || !entry.subject?.head) continue
  const id = key(entry.subject)
  if (entry.event === 'map.draft' && !changes.has(id)) {
    changes.set(id, {
      name: entry.subject.head.name ?? entry.subject.head.id.slice(0, 7),
      head: entry.subject.head.id.slice(0, 7),
      commits: { base: entry.subject.base.id, head: entry.subject.head.id },
      firstDraft: entry.at,
      triesBeforeStored: 0,
      stored: false,
      handEdited: false,
      opened: false,
      accepted: 0,
      total: undefined,
    })
  }
  const change = changes.get(id)
  if (!change) continue
  if (entry.event === 'map.draft') {
    // A draft a person had a hand in is a hand edit, whether or not it passed.
    if ((entry.authors ?? []).some((author) => author?.kind === 'person')) change.handEdited = true
    if (entry.stored && !entry.alreadyHeld) change.stored = true
    else if (!change.stored && !entry.stored) change.triesBeforeStored += 1
  } else if (entry.event === 'review.opened') {
    change.opened = true
  } else if (entry.event === 'brain.accept' || entry.event === 'brain.forget') {
    change.accepted = entry.accepted
    change.total = entry.total
  }
}

const reviewed = (change) => change.opened && change.total !== undefined && change.accepted === change.total
const passed = (change) => change.stored && change.triesBeforeStored <= RETRIES_ALLOWED && !change.handEdited

const all = [...changes.values()]
if (all.length === 0) {
  console.log('No draft has been handed to `rw map draft` while the log was on.')
  process.exit(0)
}

/**
 * Each commit's parents, for every commit the changes reach, from one question
 * to git. The log is at `<git directory>/rw/log.jsonl` (D-09). A log that was
 * copied away from its repository gets no answer, and then no change is taken
 * to be replaced.
 */
function parentsOfAll() {
  const ids = [...new Set(all.flatMap((change) => [change.commits.base, change.commits.head]))]
  const asked = spawnSync(
    'git',
    ['--git-dir', dirname(dirname(resolve(path))), 'rev-list', '--parents', '--ignore-missing', '--stdin'],
    { input: `${ids.join('\n')}\n`, encoding: 'utf8', maxBuffer: 1 << 30 },
  )
  const parents = new Map()
  if (asked.status !== 0) return parents
  for (const line of asked.stdout.split('\n')) {
    const [id, ...rest] = line.split(' ')
    if (id) parents.set(id, rest)
  }
  return parents
}
const parents = parentsOfAll()

/** Every commit that is `id` or came before it. None when git does not have `id`. */
const reached = new Map()
function reach(id) {
  if (!reached.has(id)) {
    const seen = new Set()
    const left = parents.has(id) ? [id] : []
    while (left.length > 0) {
      const next = left.pop()
      if (seen.has(next)) continue
      seen.add(next)
      left.push(...(parents.get(next) ?? []))
    }
    reached.set(id, seen)
  }
  return reached.get(id)
}

/**
 * Whether `later` holds every commit of `earlier`: it starts at or before
 * its base and ends at or after its head. A change stacked on another starts
 * where that one ends, so it does not hold it.
 */
const holds = (later, earlier) =>
  reach(earlier.commits.base).has(later.commits.base) && reach(later.commits.head).has(earlier.commits.head)

// A change nobody opened, whose commits a change drafted later all holds, was
// replaced before review: nobody was asked to review it as it stood. It is not
// counted. The tries its drafts took, and a hand edit, are counted with the
// change that replaced it, so that replacing a change cannot hide a draft
// that failed.
for (const [index, change] of all.entries()) {
  if (change.opened) continue
  const by = all.slice(index + 1).find((later) => holds(later, change))
  if (!by) continue
  change.replacedBy = by
  by.triesBeforeStored += change.triesBeforeStored
  by.handEdited ||= change.handEdited
}
const counted = all.filter((change) => !change.replacedBy)

for (const change of all) {
  if (change.replacedBy) {
    const by = change.replacedBy
    console.log(`${change.firstDraft}  ${change.name} (${change.head})  replaced by ${by.name} (${by.head}) before it was opened: not counted`)
    continue
  }
  const draft = !change.stored
    ? `no draft stored after ${change.triesBeforeStored} tries`
    : change.triesBeforeStored === 0
      ? 'draft passed first time'
      : `draft passed after ${change.triesBeforeStored} ${change.triesBeforeStored === 1 ? 'retry' : 'retries'}`
  const review = !change.opened
    ? 'not opened in rw review'
    : change.total === undefined
      ? 'opened, nothing accepted'
      : `accepted ${change.accepted} of ${change.total}`
  console.log(
    `${change.firstDraft}  ${change.name} (${change.head})  ${draft}${change.handEdited ? ', edited by hand' : ''}  ${review}`,
  )
}

const last = counted.slice(-CHANGES)
console.log('')
console.log(`Of the last ${last.length} ${last.length === 1 ? 'change' : 'changes'} with a draft map:`)
console.log(`  reviewed in RW, every line accepted: ${last.filter(reviewed).length}`)
console.log(`  draft passed within ${RETRIES_ALLOWED} retries, no hand edits: ${last.filter(passed).length}`)
const met = last.length >= CHANGES && last.every(reviewed) && last.filter(passed).length >= MUST_PASS
console.log(
  met
    ? `Gate D1 is met: ${CHANGES} changes in a row reviewed in RW, and at least ${MUST_PASS} drafts passed.`
    : `Gate D1 asks for ${CHANGES} changes in a row reviewed in RW, with at least ${MUST_PASS} drafts passing. It is not met yet.`,
)
