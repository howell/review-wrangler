// Pins one real pull request into the corpus of real pull requests
// (fixtures/real/; Testing RW itself → Harnesses → "Real pull requests").
//
//   node scripts/corpus-add.mjs <project> <pull request> --why "<reason>" [--tier smoke|full]
//
// <project> is a key of "projects" in fixtures/real/manifest.json. The script
// reads the pull request's base, head and force-push history from GitHub with
// the `gh` CLI, fetches those commits from the project into the local mirror
// (target/corpus/mirror.git), tags them, and adds a case to the manifest.
//
// It writes nothing to any forge. Publishing the new tags is a separate step
// for whoever maintains the mirror:
//   git --git-dir=target/corpus/mirror.git push <mirror> --tags
//
// A case's "hunks" and "digest" are filled in by running the corpus test once
// with RW_UPDATE_CORPUS=1 (see fixtures/README.md).
import { execFileSync } from 'node:child_process'
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const REPO = resolve(dirname(fileURLToPath(import.meta.url)), '..')
const MANIFEST = join(REPO, 'fixtures/real/manifest.json')
const MIRROR = process.env.RW_CORPUS_DIR ?? join(REPO, 'target/corpus/mirror.git')
/** Earlier heads kept per pull request: enough to test "what changed since", without one pull request dominating. */
const MAX_PUSHES = 3

function run(command, args, options = {}) {
  return execFileSync(command, args, { encoding: 'utf8', maxBuffer: 64 * 1024 * 1024, ...options }).trim()
}

const [project, number, ...rest] = process.argv.slice(2)
const flag = (name, fallback) => {
  const at = rest.indexOf(`--${name}`)
  return at >= 0 ? rest[at + 1] : fallback
}
const why = flag('why')
const tier = flag('tier', 'full')
const manifest = JSON.parse(readFileSync(MANIFEST, 'utf8'))
const known = manifest.projects[project]
if (!known || !/^\d+$/.test(number ?? '') || !why || !['smoke', 'full'].includes(tier)) {
  console.error('usage: node scripts/corpus-add.mjs <project> <pull request> --why "<reason>" [--tier smoke|full]')
  console.error(`projects: ${Object.keys(manifest.projects).join(', ')}`)
  process.exit(2)
}
const pr = Number(number)
if (manifest.cases.some((entry) => entry.project === project && entry.pr === pr)) {
  console.error(`${project} #${pr} is already in the manifest`)
  process.exit(1)
}

// Only GraphQL gives the commit a force-push replaced.
const [owner, name] = known.upstream.split('/')
const query = `query($owner:String!,$name:String!,$pr:Int!){repository(owner:$owner,name:$name){pullRequest(number:$pr){
  baseRefOid headRefOid
  timelineItems(itemTypes:[HEAD_REF_FORCE_PUSHED_EVENT],first:100){nodes{... on HeadRefForcePushedEvent{beforeCommit{oid}}}}
}}}`
const answer = JSON.parse(
  run('gh', ['api', 'graphql', '-f', `query=${query}`, '-F', `owner=${owner}`, '-F', `name=${name}`, '-F', `pr=${pr}`]),
)
const found = answer.data.repository.pullRequest
if (!found) throw new Error(`${known.upstream} has no pull request ${pr}`)
const earlier = [...new Set(found.timelineItems.nodes.map((node) => node.beforeCommit?.oid).filter(Boolean))].filter(
  (oid) => oid !== found.headRefOid,
)
// The first, the last, and one from the middle.
const pushes =
  earlier.length <= MAX_PUSHES ? earlier : [earlier[0], earlier[Math.floor(earlier.length / 2)], earlier.at(-1)]

// `git init` is safe to repeat, and a directory can be here without being a
// repository. The repository is then named outright: given a directory that
// is not one, `git -C` would use the repository around it, which is RW's own.
mkdirSync(MIRROR, { recursive: true })
run('git', ['init', '--quiet', '--bare', MIRROR])
const git = (...args) => run('git', ['--git-dir', MIRROR, ...args])
// Fetching a commit by its ID brings its whole history, which merge bases need.
// GitHub serves any commit a repository holds, including replaced heads.
const commits = [found.baseRefOid, found.headRefOid, ...pushes]
git('fetch', '--quiet', '--no-tags', `https://github.com/${known.upstream}.git`, ...commits)
const tag = (suffix, oid) => git('tag', '--force', `${project}/${pr}/${suffix}`, oid)
tag('base', found.baseRefOid)
tag('head', found.headRefOid)
pushes.forEach((oid, index) => tag(`push-${index + 1}`, oid))

manifest.cases.push({ project, pr, base: found.baseRefOid, head: found.headRefOid, pushes, why, tier, hunks: 0, digest: '' })
manifest.cases.sort((a, b) => a.project.localeCompare(b.project) || a.pr - b.pr)
writeFileSync(MANIFEST, `${JSON.stringify(manifest, null, 2)}\n`)
console.log(`${project} #${pr}: base ${found.baseRefOid.slice(0, 9)}, head ${found.headRefOid.slice(0, 9)}, ${pushes.length} earlier head(s) of ${earlier.length}`)
