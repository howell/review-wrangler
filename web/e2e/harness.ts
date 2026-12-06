// The pieces every end-to-end test shares: building a scenario repository,
// running `rw`, and reading back what the page drew.
//
// Nothing here imports the web app's own code. The point of these tests is a
// second look at what the page shows, so what the page is expected to show is
// worked out here from `rw diff --json` alone.
import { execFile, spawn } from 'node:child_process'
import { mkdtemp, readFile, realpath, rm, writeFile } from 'node:fs/promises'
import { existsSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { promisify } from 'node:util'
import type { Page } from '@playwright/test'

const run = promisify(execFile)

/** The top of the repository. */
export const REPO = resolve(dirname(fileURLToPath(import.meta.url)), '../..')

/** The `rw` binary under test: one built with the web app embedded. */
export function rwBinary(): string {
  const binary = process.env.RW_BIN ?? join(REPO, 'target/debug/rw')
  if (!existsSync(binary)) {
    throw new Error(`no rw binary at ${binary}. Run \`mise run e2e\`, which builds it, or set RW_BIN.`)
  }
  return binary
}

/** One case of `fixtures/corpus.json`. */
export interface CorpusCase {
  name: string
  fixture: string
  repository: string
  subject: string[]
  golden: string
}

/** The cases in `fixtures/corpus.json`, the list every surface's tests share. */
export async function corpus(): Promise<CorpusCase[]> {
  return JSON.parse(await readFile(join(REPO, 'fixtures/corpus.json'), 'utf8')) as CorpusCase[]
}

/** A scenario repository built into a temporary directory. */
export interface Built {
  /** The repository the case names. */
  directory: string
  remove(): Promise<void>
}

/** Runs `fixtures/<fixture>/build.sh` into a fresh temporary directory. */
export async function build(testCase: Pick<CorpusCase, 'fixture' | 'repository'>): Promise<Built> {
  // Resolve symlinks (macOS's /var is one), so paths compare equal to git's.
  const scratch = await realpath(await mkdtemp(join(tmpdir(), 'rw-e2e-')))
  const root = join(scratch, testCase.fixture)
  await run('bash', [join(REPO, 'fixtures', testCase.fixture, 'build.sh'), root])
  return {
    directory: join(root, testCase.repository),
    remove: () => rm(scratch, { recursive: true, force: true }),
  }
}

/**
 * Builds the repository the map conformance suite describes
 * (`spec/conformance/repository.sh`). The change is `spec-base..spec-head`.
 */
export async function buildConformance(): Promise<Built> {
  const scratch = await realpath(await mkdtemp(join(tmpdir(), 'rw-e2e-')))
  const root = join(scratch, 'conformance')
  await run('bash', [join(REPO, 'spec/conformance/repository.sh'), root])
  return { directory: root, remove: () => rm(scratch, { recursive: true, force: true }) }
}

/** Runs `rw` in a repository and returns what it printed. It must succeed. */
export async function rw(directory: string, args: string[]): Promise<string> {
  const { stdout } = await run(rwBinary(), ['-C', directory, ...args], {
    env: cleanEnvironment(directory),
    maxBuffer: 256 * 1024 * 1024,
  })
  return stdout
}

/** An environment cut off from this machine's own git and rw configuration. */
function cleanEnvironment(directory: string): NodeJS.ProcessEnv {
  const env: NodeJS.ProcessEnv = {}
  for (const [name, value] of Object.entries(process.env)) {
    if (!name.startsWith('RW_') && !name.startsWith('GIT_')) env[name] = value
  }
  const nowhere = join(directory, 'no-such-config-home')
  return { ...env, HOME: nowhere, XDG_CONFIG_HOME: nowhere, GIT_CONFIG_GLOBAL: '/dev/null', GIT_CONFIG_NOSYSTEM: '1' }
}

/** What `rw diff --json` prints: the reference every other surface is held to. */
export async function rwDiffJson(directory: string, subject: string[]): Promise<SubjectDiff> {
  const { stdout } = await run(rwBinary(), ['-C', directory, 'diff', '--json', ...subject], {
    env: cleanEnvironment(directory),
    maxBuffer: 256 * 1024 * 1024,
  })
  return JSON.parse(stdout) as SubjectDiff
}

/** A running `rw serve`. */
export interface Serving {
  /** The one-time sign-in link. */
  link: string
  origin: string
  stop(): void
}

/** Starts `rw review` on a repository, without opening a browser, and waits for the link it prints. */
export function review(directory: string, subject: string[]): Promise<Serving> {
  return serve(directory, ['--no-open', ...subject], 'review')
}

/** Starts `rw serve` on a repository and waits for the link it prints. */
export function serve(directory: string, subject: string[], command = 'serve'): Promise<Serving> {
  return new Promise((resolveServing, reject) => {
    const child = spawn(rwBinary(), ['-C', directory, command, ...subject], {
      env: cleanEnvironment(directory),
      stdio: ['ignore', 'pipe', 'pipe'],
    })
    let out = ''
    let err = ''
    child.stderr.on('data', (chunk: Buffer) => (err += chunk.toString()))
    child.stdout.on('data', (chunk: Buffer) => {
      out += chunk.toString()
      const end = out.indexOf('\n')
      if (end < 0) return
      const link = out.slice(0, end).trim()
      resolveServing({ link, origin: new URL(link).origin, stop: () => child.kill('SIGKILL') })
    })
    child.on('error', reject)
    child.on('exit', (code) => reject(new Error(`rw serve exited with ${code}: ${err}`)))
  })
}

// The parts of RW's JSON these tests read. Written out here, not imported from
// the generated types, so that a change to the JSON has to be made twice.
export interface DiffLine {
  kind: 'context' | 'added' | 'removed'
  text: string
  oldLine?: number
  newLine?: number
  lossy?: boolean
}
export interface Hunk {
  id: string
  oldStart: number
  oldLines: number
  newStart: number
  newLines: number
  added: number
  removed: number
  lines: DiffLine[]
  /** Present on the hunk that is the file's change of mode. */
  modeChange?: { old: string; new: string } | null
}
export interface FileDiff {
  status: 'added' | 'deleted' | 'modified' | 'renamed' | 'copied'
  oldPath?: string
  newPath?: string
  oldMode?: string
  newMode?: string
  oldBlob?: string
  newBlob?: string
  pathLossy?: boolean
  binary?: boolean
  tooLarge?: boolean
  similarity?: number
  hunks: Hunk[]
}
export interface SubjectDiff {
  subject: unknown
  files: FileDiff[]
}

/** One row of a drawn diff. */
export interface Row {
  type: 'context' | 'added' | 'removed'
  /** The line's number: in the old file for a removed line, else in the new one. */
  number: number
  text: string
}

/** What the page shows for one file. */
export interface DrawnFile {
  /** The heading: the path, or "old → new" for a rename or copy. */
  path: string
  /** The facts under the heading, such as "Modified" and "+3 −1". */
  facts: string[]
  /** The text shown in place of a diff, when the file has no lines to draw. */
  noLines: string | null
  /** The rows of the diff, top to bottom. Null when no diff is drawn. */
  rows: Row[] | null
  /** Every piece of text in the file's section, for "does the page say X". */
  text: string
}

/**
 * A piece of text as the page must show it (Specifications → Showing unusual
 * characters). Written out here as ranges from the specification, on purpose
 * not shared with the page's own code.
 */
export function shownOnPage(text: string): string {
  const named = (code: number) => `<U+${code.toString(16).toUpperCase().padStart(4, '0')}>`
  let out = ''
  for (const character of text) {
    const code = character.codePointAt(0)!
    if (code === 0x09) out += character
    else if (code <= 0x1f) out += String.fromCodePoint(0x2400 + code)
    else if (code === 0x7f) out += '\u2421'
    else if (code >= 0x80 && code <= 0x9f) out += named(code)
    else if ([0x061c, 0x200e, 0x200f, 0x200b, 0x2060, 0xfeff, 0x2028, 0x2029].includes(code)) out += named(code)
    else if ((code >= 0x202a && code <= 0x202e) || (code >= 0x2066 && code <= 0x2069)) out += named(code)
    else out += character
  }
  return out
}

/** The rows RW's JSON says a file has, in order, as the page must show them. */
export function expectedRows(file: FileDiff): Row[] {
  return file.hunks.flatMap((hunk) =>
    hunk.lines.map((line) => ({
      type: line.kind,
      number: (line.kind === 'removed' ? line.oldLine : line.newLine) ?? -1,
      // A line's terminator is not drawn; everything else is.
      text: shownOnPage(line.text.replace(/\r?\n$/, '')),
    })),
  )
}

/** Opens every file the page drew collapsed. */
export async function openCollapsedFiles(page: Page): Promise<void> {
  for (const button of await page.getByRole('button', { name: 'Show this file' }).all()) {
    await button.click()
  }
}

/** Reads every file section of the page, including the rows inside the renderer's shadow roots. */
export async function drawnFiles(page: Page): Promise<DrawnFile[]> {
  return page.evaluate(() => {
    const types: Record<string, 'context' | 'added' | 'removed'> = {
      context: 'context',
      'change-addition': 'added',
      'change-deletion': 'removed',
    }
    return [...document.querySelectorAll('section.file')].map((section) => {
      const host = [...section.querySelectorAll('*')].find((element) => element.shadowRoot)
      const root = host?.shadowRoot
      const rows = root
        ? [...root.querySelectorAll('[data-line]')].map((line) => ({
            type: types[line.getAttribute('data-line-type') ?? ''] ?? ('unknown' as never),
            number: Number(line.getAttribute('data-line')),
            // The renderer gives an empty line a lone line break to keep its height.
            text: line.textContent === '\n' ? '' : (line.textContent ?? ''),
          }))
        : null
      return {
        path: section.querySelector('.file-path')?.textContent ?? '',
        facts: [...section.querySelectorAll('.file-facts > *')].map((fact) => fact.textContent ?? ''),
        noLines: section.querySelector('.no-lines')?.textContent ?? null,
        rows,
        text: (section.textContent ?? '') + ' ' + (root?.textContent ?? ''),
      }
    })
  })
}

/** Waits until the page has drawn as many rows as the JSON has lines, then reads it. */
export async function drawnFilesWhenComplete(page: Page, expected: SubjectDiff): Promise<DrawnFile[]> {
  // The sign-in link answers with a page that moves on to the app by itself.
  // A read that starts before that move is cut off by it, so wait for the
  // app's own heading, which the sign-in page does not have.
  await page.getByRole('heading', { name: 'Review Wrangler', exact: true }).waitFor()
  const want = expected.files.reduce((total, file) => total + expectedRows(file).length, 0)
  const deadline = Date.now() + 20_000
  for (;;) {
    await openCollapsedFiles(page)
    const drawn = await drawnFiles(page)
    const have = drawn.reduce((total, file) => total + (file.rows?.length ?? 0), 0)
    if ((drawn.length === expected.files.length && have >= want) || Date.now() > deadline) return drawn
    await page.waitForTimeout(100)
  }
}

/** What a page did while it was open: errors on its console and requests it made. */
export interface PageLog {
  problems: string[]
  requests: string[]
}

/** Records console errors, uncaught errors and requests from now on. */
export function watch(page: Page): PageLog {
  const log: PageLog = { problems: [], requests: [] }
  page.on('console', (message) => {
    // With where it came from: "Failed to load resource" does not say which resource.
    if (message.type() === 'error') log.problems.push(`console: ${message.text()} (${message.location().url})`)
  })
  page.on('pageerror', (error) => log.problems.push(`uncaught: ${error.message}`))
  page.on('request', (request) => log.requests.push(request.url()))
  return log
}

/**
 * A map of a whole change as the overview alone (D-19): the root covers
 * every hunk and cites a line, and no chapter is under it. It is made from
 * the starting map and a citation RW printed, and written beside the
 * repository. For the conformance repository.
 */
export async function overviewAlone(directory: string, subject: string): Promise<string> {
  const starting = join(directory, '..', 'starting.json')
  await rw(directory, ['map', 'init', subject, '--output', starting])
  const map = JSON.parse(await readFile(starting, 'utf8'))
  map.root.title = 'Retry failed fetches'
  map.root.covers = map.unmapped
  map.unmapped = []
  map.root.cites = [JSON.parse(await rw(directory, ['map', 'cite', '--subject', subject, 'src/retry.txt:1-3']))]
  map.root.body = [{ prose: 'A fetch is tried until it answers [[c1]].' }]
  map.provenance.authors.push({ kind: 'person', name: 'Ada' })
  const file = join(directory, '..', 'alone.json')
  await writeFile(file, JSON.stringify(map))
  return file
}
