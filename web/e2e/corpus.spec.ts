// One corpus, every surface: the page must draw exactly the hunks RW computed.
//
// For each case in fixtures/corpus.json this builds the scenario repository,
// asks `rw diff --json` for the subject's hunks, opens the page `rw serve`
// serves, and compares the two row by row.
import { type Page, expect, test } from '@playwright/test'
import {
  build,
  corpus,
  drawnFilesWhenComplete,
  expectedRows,
  rwDiffJson,
  serve,
  shownOnPage,
  watch,
} from './harness.ts'

for (const testCase of await corpus()) {
  test(`the page draws RW's hunks: ${testCase.name}`, async ({ page }) => {
    const built = await build(testCase)
    const expected = await rwDiffJson(built.directory, testCase.subject)
    const serving = await serve(built.directory, testCase.subject)
    const log = watch(page)
    try {
      await page.goto(serving.link)
      await expect(page.getByRole('heading', { name: 'Review Wrangler' })).toBeVisible()
      const drawn = await drawnFilesWhenComplete(page, expected)

      expect(drawn.length, 'one section per file').toBe(expected.files.length)
      for (const [index, file] of expected.files.entries()) {
        const section = drawn[index]!
        const name = shownOnPage(file.newPath ?? file.oldPath ?? '')
        expect(section.path, `file ${index} is ${name}`).toContain(name)
        if (file.status === 'renamed' || file.status === 'copied') {
          expect(section.path, `${name} names where it came from`).toContain(shownOnPage(file.oldPath ?? ''))
        }

        const rows = expectedRows(file)
        if (rows.length === 0) {
          expect(section.rows, `${name} has no lines, so no rows`).toBeNull()
          expect(section.noLines, `${name} says why it has no lines`).not.toBeNull()
        } else {
          expect(section.rows, `rows of ${name}`).toEqual(rows)
        }

        // Whatever the JSON states about the file, the page states too.
        for (const hunk of file.hunks) {
          expect(section.text, `${name} shows hunk ${hunk.id}`).toContain(hunk.id)
          if (hunk.modeChange) {
            const { old, new: now } = hunk.modeChange
            expect(section.text, `${name} says its mode changed`).toContain(`Mode changed from ${old} to ${now}`)
          }
        }
        const { oldMode, newMode } = file
        if (oldMode && newMode && oldMode !== newMode) {
          expect(section.text, `${name} shows its old mode`).toContain(oldMode)
          expect(section.text, `${name} shows its new mode`).toContain(newMode)
        }
        for (const mode of [oldMode, newMode]) {
          if (mode === '100755') expect(section.text, `${name} is marked executable`).toContain('executable')
          if (mode === '120000') expect(section.text, `${name} is marked as a link`).toContain('symbolic link')
          if (mode === '160000') expect(section.text.toLowerCase(), `${name} is marked as a submodule`).toContain('submodule')
        }
        if (oldMode === '160000' || newMode === '160000') {
          for (const commit of [oldMode === '160000' ? file.oldBlob : undefined, newMode === '160000' ? file.newBlob : undefined]) {
            if (commit) expect(section.text, `${name} shows the submodule's commit`).toContain(commit.slice(0, 7))
          }
        }
        if (file.tooLarge) {
          expect(section.text, `${name} says it is too large to diff`).toContain('Too large to diff line by line')
        }
        if (file.pathLossy) {
          expect(section.text, `${name} says its name is not exact`).toContain('not valid UTF-8')
        }
        if (file.hunks.some((hunk) => hunk.lines.some((line) => line.lossy))) {
          expect(section.text, `${name} says some lines are not exact`).toContain('not valid UTF-8')
        }
      }

      expect(log.problems, 'no errors on the console').toEqual([])
      const elsewhere = log.requests.filter((url) => !url.startsWith(serving.origin))
      expect(elsewhere, 'no request leaves the local server').toEqual([])
    } finally {
      serving.stop()
      await built.remove()
    }
  })
}

/** For each file the page drew: how far its lines run past its own right edge, and how tall its tallest line is in rows. */
async function widths(page: Page): Promise<{ path: string; facts: string; past: number; rows: number }[]> {
  return page.evaluate(() =>
    [...document.querySelectorAll('section.file')].map((section) => {
      const root = [...section.querySelectorAll('*')].find((element) => element.shadowRoot)?.shadowRoot
      const code = root?.querySelector('[data-code]')
      const heights = [...(root?.querySelectorAll('[data-line]') ?? [])].map((line) => line.getBoundingClientRect().height)
      return {
        path: section.querySelector('.file-path')?.textContent ?? '',
        facts: section.querySelector('.file-facts')?.textContent ?? '',
        past: code ? code.scrollWidth - code.clientWidth : 0,
        rows: heights.length > 0 ? Math.round(Math.max(...heights) / Math.min(...heights)) : 0,
      }
    }),
  )
}

test('a line too long for the window wraps inside its file, and one too long to highlight scrolls sideways and says so', async ({ page }) => {
  // A window of ordinary width: every line of the long-lines fixture is wider than it.
  await page.setViewportSize({ width: 1000, height: 3000 })
  const subject = ['fixture-base..fixture-head']

  const long = await build({ fixture: 'long-lines', repository: '' })
  const expected = await rwDiffJson(long.directory, subject)
  const serving = await serve(long.directory, subject)
  try {
    await page.goto(serving.link)
    await expect(page.getByRole('heading', { name: 'Review Wrangler' })).toBeVisible()
    await drawnFilesWhenComplete(page, expected)
    const drawn = await widths(page)
    expect(drawn.map((file) => file.path)).toEqual(['prose.md', 'table.md', 'wide.rs'])
    for (const file of drawn) {
      expect(file.past, `nothing of ${file.path} is past its right edge`).toBeLessThanOrEqual(1)
      expect(file.rows, `the long line of ${file.path} is several rows`).toBeGreaterThanOrEqual(2)
      expect(file.facts, `${file.path} is not said to scroll`).not.toContain('scroll right')
    }
    // Past 1,000 characters the page states the length, wrapped or not.
    expect(drawn[0]!.facts).toContain('longest line: 1,483 characters')
  } finally {
    serving.stop()
    await long.remove()
  }

  // The hostile fixture's long.js has a line of 20,016 characters. Wrapped it would be a wall; it scrolls.
  const hostile = await build({ fixture: 'hostile', repository: '' })
  const hostileDiff = await rwDiffJson(hostile.directory, subject)
  const servingHostile = await serve(hostile.directory, subject)
  try {
    await page.goto(servingHostile.link)
    await expect(page.getByRole('heading', { name: 'Review Wrangler' })).toBeVisible()
    await drawnFilesWhenComplete(page, hostileDiff)
    const file = (await widths(page)).find((each) => each.path === 'long.js')!
    expect(file.past, 'long.js runs past its right edge').toBeGreaterThan(1000)
    expect(file.rows, 'each of its lines is one row').toBe(1)
    expect(file.facts).toContain('longest line: 20,016 characters, so scroll right to read it; shown without highlighting')
  } finally {
    servingHostile.stop()
    await hostile.remove()
  }
})
