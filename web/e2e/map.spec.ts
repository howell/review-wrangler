// The map view in a real browser, served by the real `rw`.
//
// The map and the change are the ones of the map conformance suite. What the
// page must draw for each chapter is worked out here from two files RW did
// not draw: the map as it was written, and `rw diff --json`.
import { spawnSync } from 'node:child_process'
import { readFile, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { type Page, expect, test } from '@playwright/test'
import {
  type FileDiff,
  type SubjectDiff,
  REPO,
  buildConformance,
  drawnFilesWhenComplete,
  expectedRows,
  overviewAlone,
  review,
  rw,
  rwDiffJson,
  shownOnPage,
  watch,
} from './harness.ts'

const SUBJECT = 'spec-base..spec-head'
const FULL = join(REPO, 'spec/conformance/maps/full.json')
/** The same change mapped a level deeper: a chapter at level 2 holds two at level 3 (D-19). */
const DEEP = join(REPO, 'spec/conformance/maps/deep.json')

/** The parts of a map these tests read, written out here and not imported from the app. */
interface Node {
  id: string
  title: string
  covers: string[]
  children: Node[]
}
interface WrittenMap {
  root: Node
  unmapped: string[]
}

/** A place that holds hunks of its own: its address on the page, its heading, its hunks. */
interface Leaf {
  hash: string
  heading: string
  hunks: string[]
}

/** Every leaf of a map, at whatever level it is, in map order: a chapter that holds no chapters, and Unmapped. */
function leavesOf(map: WrittenMap): Leaf[] {
  const leaves: Leaf[] = []
  const source = (node: Node) => `#/node/${encodeURIComponent(node.id)}/source`
  const visit = (node: Node, number: string) => {
    if (node.children.length === 0) leaves.push({ hash: source(node), heading: `${number} ${node.title}`, hunks: node.covers })
    node.children.forEach((child, index) => visit(child, `${number}.${index + 1}`))
  }
  // A map that is the overview alone: the root is the leaf, under the map's own title.
  if (map.root.covers.length > 0) leaves.push({ hash: source(map.root), heading: map.root.title, hunks: map.root.covers })
  map.root.children.forEach((chapter, index) => visit(chapter, `${index + 1}`))
  if (map.unmapped.length > 0) leaves.push({ hash: '#/unmapped/source', heading: 'Unmapped', hunks: map.unmapped })
  return leaves
}

/** The maps the page must draw, of every shape the format allows. */
const DRAWN: { name: string; file: (directory: string) => Promise<string>; byline: string; outline: string[]; coverage: string }[] = [
  {
    name: 'two levels of chapters',
    file: async () => FULL,
    byline: 'Map by example-agent (example-model), Ada',
    outline: ['Overview', '1 Retry logic', '1.1 The call site', '1.2 The limit', '2 Files moved and removed', '3 Housekeeping', 'Unmapped (1)'],
    coverage: '11 hunks: 10 in 3 chapters, 1 unmapped.',
  },
  {
    name: 'three levels of chapters',
    file: async () => DEEP,
    byline: 'Map by example-agent (example-model), Ada',
    outline: [
      'Overview',
      '1 Retry logic',
      '1.1 The call site',
      '1.1.1 The request',
      '1.1.2 The helper',
      '1.2 The limit',
      '2 Files moved and removed',
      '3 Housekeeping',
      'Unmapped (1)',
    ],
    coverage: '11 hunks: 10 in 3 chapters, 1 unmapped.',
  },
  {
    name: 'the overview alone',
    file: (directory) => overviewAlone(directory, SUBJECT),
    byline: 'Map by RW, Ada',
    outline: ['Overview'],
    coverage: '11 hunks: 11 in the overview, 0 unmapped.',
  },
]

/** The diff cut down to some hunks, in the diff's own order. */
function holding(diff: SubjectDiff, hunks: string[]): SubjectDiff {
  const files: FileDiff[] = diff.files
    .map((file) => ({ ...file, hunks: file.hunks.filter((hunk) => hunks.includes(hunk.id)) }))
    .filter((file) => file.hunks.length > 0)
  return { subject: diff.subject, files }
}

const pageHeading = (page: Page) => page.locator('#map-page-heading')

for (const shape of DRAWN) {
test(`the map view draws each leaf's hunks, every hunk once: ${shape.name}`, async ({ page }) => {
  const built = await buildConformance()
  const written = await shape.file(built.directory)
  await rw(built.directory, ['map', 'draft', SUBJECT, '--from', written])
  const diff = await rwDiffJson(built.directory, [SUBJECT])
  const map = JSON.parse(await readFile(written, 'utf8')) as WrittenMap
  const serving = await review(built.directory, [SUBJECT])
  const log = watch(page)
  try {
    await page.goto(serving.link)
    // A map somebody wrote opens as a map, at its overview.
    await expect(pageHeading(page)).toHaveText('Retry failed fetches')
    await expect(page.getByText(shape.byline)).toBeVisible()
    await expect(page.getByRole('navigation', { name: 'Map outline' }).getByRole('button')).toHaveText(shape.outline)
    await expect(page.getByText(shape.coverage)).toBeVisible()

    const seen: string[] = []
    for (const leaf of leavesOf(map)) {
      await page.goto(`${serving.origin}/${leaf.hash}`)
      await expect(pageHeading(page), leaf.hash).toHaveText(`Source of ${leaf.heading}`)
      const expected = holding(diff, leaf.hunks)
      const drawn = await drawnFilesWhenComplete(page, expected)
      expect(drawn.length, `${leaf.heading}: one section per file`).toBe(expected.files.length)
      for (const [index, file] of expected.files.entries()) {
        const section = drawn[index]!
        const name = shownOnPage(file.newPath ?? file.oldPath ?? '')
        expect(section.path, `${leaf.heading}: file ${index}`).toContain(name)
        const rows = expectedRows(file)
        if (rows.length === 0) expect(section.rows, `${name} has no rows`).toBeNull()
        else expect(section.rows, `${leaf.heading}: rows of ${name}`).toEqual(rows)
        for (const hunk of file.hunks) expect(section.text, `${name} shows ${hunk.id}`).toContain(hunk.id)
        // Nothing of the file's other hunks is drawn here.
        const others = diff.files.flatMap((other) => other.hunks.map((hunk) => hunk.id)).filter((id) => !leaf.hunks.includes(id))
        for (const id of others) expect(section.text, `${leaf.heading} does not show ${id}`).not.toContain(id)
      }
      seen.push(...leaf.hunks)
    }
    // Across the leaves and Unmapped, the page drew every hunk of the change exactly once.
    const all = diff.files.flatMap((file) => file.hunks.map((hunk) => hunk.id))
    expect([...seen].sort()).toEqual([...all].sort())

    expect(log.problems, 'no errors on the console').toEqual([])
    const elsewhere = log.requests.filter((url) => !url.startsWith(serving.origin))
    expect(elsewhere, 'no request leaves the local server').toEqual([])
  } finally {
    serving.stop()
    await built.remove()
  }
})
}

test('the keyboard, the zoom levels and the Back button move through the map', async ({ page }) => {
  const built = await buildConformance()
  await rw(built.directory, ['map', 'draft', SUBJECT, '--from', FULL])
  const diff = await rwDiffJson(built.directory, [SUBJECT])
  const serving = await review(built.directory, [SUBJECT])
  try {
    await page.goto(serving.link)
    await expect(pageHeading(page)).toHaveText('Retry failed fetches')

    await page.keyboard.press('d')
    await expect(pageHeading(page)).toHaveText('1 Retry logic')
    await expect(pageHeading(page)).toBeFocused()
    await page.keyboard.press('d')
    await expect(pageHeading(page)).toHaveText('1.1 The call site')
    // The prose cites its lines: the marker opens the quote, which is the file's text.
    await page.getByRole('button', { name: 'Citation 1: src/fetch.txt:1–3 at head' }).click()
    await expect(page.locator('.quote').first()).toHaveText('fn fetch(url) {\n    let page = retry(3, || get(url))\n    return page')
    // A snippet says how far to trust it. An example is its author's text, not run.
    const snippet = page.getByRole('complementary', { name: 'Snippet: rw/example' })
    await expect(snippet).toContainText('Illustrative, not run')
    await expect(snippet.locator('pre')).toHaveText('fetch("https://example.com")')

    await page.keyboard.press('n')
    await expect(pageHeading(page)).toHaveText('1.2 The limit')
    await page.getByRole('button', { name: 'Source', exact: true }).click()
    await expect(pageHeading(page)).toHaveText('Source of 1.2 The limit')
    // The breadcrumbs say the way down to here, and each but the last leads back.
    const crumbs = page.getByRole('navigation', { name: 'Breadcrumbs' })
    await expect(crumbs.getByRole('listitem')).toHaveText(['Overview', '1 Retry logic', '1.2 The limit', 'Source'])
    await crumbs.getByRole('button', { name: '1 Retry logic' }).click()
    await expect(pageHeading(page)).toHaveText('1 Retry logic')
    await page.goBack()
    await expect(pageHeading(page)).toHaveText('Source of 1.2 The limit')
    await page.keyboard.press('n')
    await expect(pageHeading(page)).toHaveText('Source of 2 Files moved and removed')
    await page.goBack()
    await expect(pageHeading(page)).toHaveText('Source of 1.2 The limit')
    await page.keyboard.press('u')
    await page.keyboard.press('u')
    await page.keyboard.press('u')
    await expect(pageHeading(page)).toHaveText('Retry failed fetches')

    // The files in their own order are one key away, each hunk labelled with its place.
    await page.keyboard.press('f')
    const drawn = await drawnFilesWhenComplete(page, diff)
    expect(drawn.length).toBe(diff.files.length)
    await page.locator('section.file', { hasText: 'src/fetch.txt' }).locator('summary').click()
    await expect(page.locator('section.file', { hasText: 'src/fetch.txt' })).toContainText('in 1.1 The call site')
    await expect(page.locator('section.file', { hasText: 'src/fetch.txt' })).toContainText('in 1.2 The limit')
    await page.getByRole('button', { name: 'Map', exact: true }).click()
    await expect(pageHeading(page)).toHaveText('Retry failed fetches')
    // A reload stays where the reader was.
    await page.keyboard.press('d')
    await page.reload()
    await expect(pageHeading(page)).toHaveText('1 Retry logic')
  } finally {
    serving.stop()
    await built.remove()
  }
})

test('a change nobody has mapped opens as files, with the starting map a click away', async ({ page }) => {
  const built = await buildConformance()
  const diff = await rwDiffJson(built.directory, [SUBJECT])
  const serving = await review(built.directory, [SUBJECT])
  try {
    await page.goto(serving.link)
    await expect(page.getByRole('note')).toContainText('Nobody has written a map of this change yet')
    const drawn = await drawnFilesWhenComplete(page, diff)
    expect(drawn.length).toBe(diff.files.length)

    await page.getByRole('button', { name: 'Map', exact: true }).click()
    await expect(page.getByRole('navigation', { name: 'Map outline' }).getByRole('button')).toHaveText([
      'Overview',
      'Unmapped (11)',
    ])
    await expect(page.locator('.map-byline')).toContainText('RW computed this one from the diff')
    await page.keyboard.press('d')
    await page.keyboard.press('d')
    await expect(pageHeading(page)).toHaveText('Source of Unmapped')
    expect((await drawnFilesWhenComplete(page, diff)).length).toBe(diff.files.length)
  } finally {
    serving.stop()
    await built.remove()
  }
})

test('a map that says hostile things is drawn as text', async ({ page }) => {
  const built = await buildConformance()
  const map = JSON.parse(await readFile(FULL, 'utf8'))
  const escape = String.fromCharCode(0x1b)
  const override = String.fromCodePoint(0x202e)
  map.root.title = `Fine${override}<img src=x onerror="document.title='owned'">`
  map.root.body = [{ prose: `<script>document.title='owned'</script> ${escape}[2J [[c1]]` }]
  map.root.children[0].title = '</h2><iframe src="https://example.com"></iframe>'
  // A kind RW has no view for is shown as its fallback text.
  const hostile = map.root.children[0].children[0].body[1].snippet
  hostile.kind = 'acme/widget'
  hostile.provider = 'acme'
  hostile.data = { html: '<img src=x onerror="document.title=\'owned\'">' }
  hostile.fallback = { text: '<a href="javascript:alert(1)">click</a>', url: 'javascript:alert(1)' }
  const file = join(built.directory, '..', 'hostile.json')
  await writeFile(file, JSON.stringify(map))
  await rw(built.directory, ['map', 'draft', SUBJECT, '--from', file])
  const serving = await review(built.directory, [SUBJECT])
  const log = watch(page)
  page.on('dialog', () => log.problems.push('a dialog opened'))
  try {
    await page.goto(serving.link)
    await expect(pageHeading(page)).toHaveText('Fine<U+202E><img src=x onerror="document.title=\'owned\'">')
    await expect(page.locator('.prose').first()).toContainText("<script>document.title='owned'</script> ␛[2J")
    await page.keyboard.press('d')
    await expect(pageHeading(page)).toHaveText('1 </h2><iframe src="https://example.com"></iframe>')
    await page.keyboard.press('d')
    const snippet = page.getByRole('complementary', { name: 'Snippet: acme/widget' })
    await expect(snippet).toContainText('<a href="javascript:alert(1)">click</a>')
    // An address that is not a web address is not made into a link.
    expect(await snippet.getByRole('link').count()).toBe(0)

    expect(await page.title(), 'no script from the map ran').not.toBe('owned')
    expect(await page.locator('main img, main iframe, main script').count()).toBe(0)
    expect(log.problems, 'no errors, no blocked content, no dialogs').toEqual([])
    const elsewhere = log.requests.filter((url) => !url.startsWith(serving.origin))
    expect(elsewhere, 'no request leaves the local server').toEqual([])
  } finally {
    serving.stop()
    await built.remove()
  }
})

test('a title in the outline has the whole width of its row, with its labels beneath, at every level', async ({ page }) => {
  const built = await buildConformance()
  const map = JSON.parse(await readFile(DEEP, 'utf8'))
  // Titles as long as real maps have: a few short of the length that draws a warning.
  const long = (about: string) => `${about}: a title of the length a real map has, most of eighty letters`
  const lengthen = (node: { title: string; level: number; risk?: string; children: never[] }) => {
    node.title = long(node.title)
    if (node.level > 1) node.risk = 'medium'
    node.children.forEach(lengthen)
  }
  map.root.children.forEach(lengthen)
  const file = join(built.directory, '..', 'long-titles.json')
  await writeFile(file, JSON.stringify(map))
  await rw(built.directory, ['map', 'draft', SUBJECT, '--from', file])
  const serving = await review(built.directory, [SUBJECT])
  try {
    await page.goto(serving.link)
    const outline = page.getByRole('navigation', { name: 'Map outline' })
    await expect(outline).toContainText('0 of 2 accepted')
    const rows = await outline.getByRole('listitem').evaluateAll((items) =>
      items.map((item) => {
        const style = getComputedStyle(item)
        const inside = item.getBoundingClientRect().width - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight)
        const [title, ...labels] = [...item.children].map((part) => part.getBoundingClientRect())
        return {
          text: item.textContent,
          depth: Number(item.className.replace('depth-', '')),
          indent: parseFloat(style.paddingLeft),
          // How much of the row's width the title is left with.
          share: title!.width / inside,
          // How far each label starts beneath the title's last line.
          beneath: labels.map((label) => label.top - title!.bottom),
        }
      }),
    )
    // Risk and what is accepted, on the four chapters below level 1.
    expect(rows.filter((row) => row.beneath.length === 2).length, 'rows with both labels').toBeGreaterThanOrEqual(4)
    // Each level is set in a step further than the one above it.
    expect([...new Set(rows.map((row) => row.depth))].sort()).toEqual([0, 1, 2, 3])
    const indentAt = (depth: number) => rows.find((row) => row.depth === depth)!.indent
    expect(indentAt(2), 'level 2 is set in from level 1').toBeGreaterThan(indentAt(1))
    expect(indentAt(3), 'level 3 is set in from level 2').toBeGreaterThan(indentAt(2))
    for (const row of rows) expect(row.indent, `"${row.text}" is set in as its level is`).toBe(indentAt(row.depth))
    for (const row of rows) {
      expect(row.share, `the title of "${row.text}" has its row's width`).toBeGreaterThan(0.99)
      for (const gap of row.beneath) expect(gap, `a label of "${row.text}" is beneath its title`).toBeGreaterThanOrEqual(-1)
    }
  } finally {
    serving.stop()
    await built.remove()
  }
})

test('in a map three levels deep, a digit leads to its level, s to the source, and a chapter takes the risk above it', async ({ page }) => {
  const built = await buildConformance()
  await rw(built.directory, ['map', 'draft', SUBJECT, '--from', DEEP])
  const serving = await review(built.directory, [SUBJECT])
  try {
    await page.goto(serving.link)
    await expect(pageHeading(page)).toHaveText('Retry failed fetches')
    // One button for each level the map has, and one for the source, which is not a level.
    const levels = page.getByRole('navigation', { name: 'Zoom level' })
    await expect(levels.getByRole('button')).toHaveText(['0 Overview', 'Level 1', 'Level 2', 'Level 3', 'Source'])
    const pressed = () => levels.getByRole('button', { pressed: true })
    await expect(pressed()).toHaveText(['0 Overview'])

    // A digit below where the reader is: the first chapter at each step down.
    await page.keyboard.press('3')
    await expect(pageHeading(page)).toHaveText('1.1.1 The request')
    await expect(pressed()).toHaveText(['Level 3'])
    await page.keyboard.press('n')
    await expect(pageHeading(page)).toHaveText('1.1.2 The helper')
    // The source of where the reader is, and its words again.
    await page.keyboard.press('s')
    await expect(pageHeading(page)).toHaveText('Source of 1.1.2 The helper')
    await expect(pressed()).toHaveText(['Level 3', 'Source'])
    await expect(page.getByRole('navigation', { name: 'Breadcrumbs' }).getByRole('listitem')).toHaveText([
      'Overview',
      '1 Retry logic',
      '1.1 The call site',
      '1.1.2 The helper',
      'Source',
    ])
    await expect(page.locator('section.file')).toHaveCount(1)
    await expect(page.locator('section.file .file-path')).toHaveText('src/retry.txt')
    // Neither this chapter nor the one that holds it has a risk of its own. "Retry logic", two levels up, is high risk.
    const part = page.getByRole('region', { name: '1.1.2 The helper' })
    await part.getByRole('button', { name: 'Accept with care all here' }).click()
    const outline = page.getByRole('navigation', { name: 'Map outline' })
    await expect(outline.getByRole('listitem').filter({ hasText: '1.1.2 The helper' })).toContainText('7 of 7 accepted')
    // What is accepted of a chapter is what is accepted of every chapter under it.
    await expect(outline.getByRole('listitem').filter({ hasText: /^1\.1 The call site/ })).toContainText('7 of 9 accepted')
    await page.keyboard.press('s')
    await expect(pageHeading(page)).toHaveText('1.1.2 The helper')

    // A digit above where the reader is: the chapter at that level that holds it.
    await page.keyboard.press('2')
    await expect(pageHeading(page)).toHaveText('1.1 The call site')
    await expect(page.getByRole('region', { name: 'Chapters' }).getByRole('listitem')).toHaveCount(2)
    await page.keyboard.press('1')
    await expect(pageHeading(page)).toHaveText('1 Retry logic')
    // A level this place has nothing at: its button says so, and the key does nothing.
    await page.goto(`${serving.origin}/#/node/files`)
    await expect(pageHeading(page)).toHaveText('2 Files moved and removed')
    await expect(levels.getByRole('button', { name: 'Level 2' })).toBeDisabled()
    await page.keyboard.press('2')
    await expect(pageHeading(page)).toHaveText('2 Files moved and removed')
    await levels.getByRole('button', { name: '0 Overview' }).click()
    await expect(pageHeading(page)).toHaveText('Retry failed fetches')
    await levels.getByRole('button', { name: 'Level 2' }).click()
    await expect(pageHeading(page)).toHaveText('1.1 The call site')
    // The source of a chapter that holds chapters: each leaf under it, beneath its heading.
    await levels.getByRole('button', { name: 'Source', exact: true }).click()
    await expect(pageHeading(page)).toHaveText('Source of 1.1 The call site')
    await expect(page.locator('.map-source-part h3')).toHaveText(['1.1.1 The request', '1.1.2 The helper'])
  } finally {
    serving.stop()
    await built.remove()
  }
})

test('Up, Deeper, Previous and Next are in one row and in the same places on every page, however long the titles', async ({ page }) => {
  const built = await buildConformance()
  const map = JSON.parse(await readFile(FULL, 'utf8'))
  // Titles of very different lengths from one place to the next.
  const long = (about: string) => `${about}: a title of the length a real map has, most of eighty letters`
  map.root.children[0].title = long(map.root.children[0].title)
  map.root.children[0].children[1].title = long(map.root.children[0].children[1].title)
  map.root.children[2].title = long(map.root.children[2].title)
  const file = join(built.directory, '..', 'uneven-titles.json')
  await writeFile(file, JSON.stringify(map))
  await rw(built.directory, ['map', 'draft', SUBJECT, '--from', file])
  const serving = await review(built.directory, [SUBJECT])
  try {
    await page.goto(serving.link)
    await expect(pageHeading(page)).toHaveText('Retry failed fetches')
    const steps = page.locator('.map-steps').getByRole('button')
    const boxes = async () => {
      // Wherever the page has been scrolled to, measured from the top of the page.
      const scrolled = await page.evaluate(() => window.scrollY)
      const all = await steps.evaluateAll((buttons) =>
        buttons.map((button) => {
          const box = button.getBoundingClientRect()
          return { name: button.querySelector('.step-name')!.textContent, left: box.left, top: box.top, width: box.width, height: box.height }
        }),
      )
      return all.map((box) => ({ ...box, top: box.top + scrolled }))
    }
    const visited: { heading: string; boxes: Awaited<ReturnType<typeof boxes>> }[] = []
    // The overview, a chapter with a long title, a sketch, the next sketch, its source, the next source.
    for (const key of ['', 'd', 'd', 'n', 'd', 'n']) {
      if (key) await page.keyboard.press(key)
      await expect(steps).toHaveCount(4)
      visited.push({ heading: (await pageHeading(page).textContent()) ?? '', boxes: await boxes() })
    }
    expect(visited.map((each) => each.heading)).toEqual([
      'Retry failed fetches',
      `1 ${long('Retry logic')}`,
      '1.1 The call site',
      `1.2 ${long('The limit')}`,
      `Source of 1.2 ${long('The limit')}`,
      'Source of 2 Files moved and removed',
    ])
    for (const { heading, boxes: here } of visited) {
      expect(here.map((box) => box.name), heading).toEqual(['Up', 'Deeper', 'Previous', 'Next'])
      // One row: every button starts at the same height and is one line tall.
      for (const box of here) {
        expect(box.top, `${box.name} on "${heading}" is in the row`).toBe(here[0]!.top)
        expect(box.height, `${box.name} on "${heading}" is one line`).toBeLessThan(40)
      }
      // The same columns as on the overview, whose titles are short.
      expect(here.map((box) => [box.left, box.width]), `the columns on "${heading}"`).toEqual(
        visited[0]!.boxes.map((box) => [box.left, box.width]),
      )
    }
    // A title cut short on the screen is whole in the button's name.
    await expect(page.getByRole('button', { name: `Previous: source of 1.2 ${long('The limit')}` })).toBeVisible()
  } finally {
    serving.stop()
    await built.remove()
  }
})

test('a card is wide enough for its summary to be read, and no wider than a narrow page', async ({ page }) => {
  const built = await buildConformance()
  await rw(built.directory, ['map', 'draft', SUBJECT, '--from', FULL])
  const serving = await review(built.directory, [SUBJECT])
  try {
    await page.goto(serving.link)
    const cards = page.getByRole('region', { name: 'Chapters' }).getByRole('listitem')
    // Three chapters and Unmapped.
    await expect(cards).toHaveCount(4)
    const measure = () =>
      cards.evaluateAll((items) => {
        const rem = parseFloat(getComputedStyle(document.documentElement).fontSize)
        return items.map((item) => {
          const card = item.getBoundingClientRect()
          const list = item.parentElement!.getBoundingClientRect()
          return { text: item.textContent, rems: card.width / rem, pastTheList: card.right - list.right }
        })
      })
    // The suite's window has room for two cards of 26rem beside the outline.
    for (const card of await measure()) expect(card.rems, `the width of "${card.text}"`).toBeGreaterThanOrEqual(26)

    // A window narrower than one card: the card is as wide as its list, and does not run past it.
    await page.setViewportSize({ width: 320, height: 800 })
    for (const card of await measure()) {
      expect(card.rems, `the width of "${card.text}"`).toBeLessThan(26)
      expect(card.pastTheList, `"${card.text}" stays inside its list`).toBeLessThanOrEqual(0.5)
    }
  } finally {
    serving.stop()
    await built.remove()
  }
})

test('in a very wide window a page\'s words and its parts stand side by side, and in a narrower one the parts come beneath', async ({ page }) => {
  const built = await buildConformance()
  await rw(built.directory, ['map', 'draft', SUBJECT, '--from', FULL])
  const serving = await review(built.directory, [SUBJECT])
  try {
    await page.goto(serving.link)
    await expect(pageHeading(page)).toHaveText('Retry failed fetches')
    const measure = () =>
      page.evaluate(() => {
        const rem = parseFloat(getComputedStyle(document.documentElement).fontSize)
        const box = (selector: string) => document.querySelector(selector)!.getBoundingClientRect()
        const [words, parts, outline] = [box('.map-words'), box('.map-parts'), box('nav.map-outline')]
        const cards = [...document.querySelectorAll('.map-card')].map((card) => card.getBoundingClientRect().width / rem)
        return {
          wordsRems: words.width / rem,
          wordsRight: words.right,
          wordsBottom: words.bottom,
          wordsTop: words.top,
          partsLeft: parts.left,
          partsTop: parts.top,
          outlineRems: outline.width / rem,
          narrowestCard: Math.min(...cards),
          sideways: document.documentElement.scrollWidth - document.documentElement.clientWidth,
        }
      })

    // The window the maintainer reviews in.
    await page.setViewportSize({ width: 2550, height: 1200 })
    const wide = await measure()
    expect(wide.partsLeft, 'the cards are to the right of the words').toBeGreaterThanOrEqual(wide.wordsRight)
    expect(Math.abs(wide.partsTop - wide.wordsTop), 'and start level with them').toBeLessThanOrEqual(1)
    expect(wide.wordsRems, 'the words keep the width of a line of prose').toBeLessThanOrEqual(46.01)
    expect(wide.narrowestCard, 'a card is still wide enough to read').toBeGreaterThanOrEqual(26)
    expect(wide.outlineRems, 'the outline has more room for its titles').toBeGreaterThan(20)
    expect(wide.sideways, 'nothing runs off the side').toBe(0)

    // A laptop: one column, the cards beneath the words.
    await page.setViewportSize({ width: 1440, height: 1200 })
    const laptop = await measure()
    expect(laptop.partsTop, 'the cards are beneath the words').toBeGreaterThanOrEqual(laptop.wordsBottom)
    expect(laptop.narrowestCard).toBeGreaterThanOrEqual(26)
    expect(laptop.sideways).toBe(0)

    // The same on a chapter and on a sketch, whose parts are its hunks.
    await page.setViewportSize({ width: 2550, height: 1200 })
    for (const key of ['d', 'd']) {
      await page.keyboard.press(key)
      const here = await measure()
      expect(here.partsLeft, await pageHeading(page).textContent() ?? '').toBeGreaterThanOrEqual(here.wordsRight)
    }
    await expect(pageHeading(page)).toHaveText('1.1 The call site')
  } finally {
    serving.stop()
    await built.remove()
  }
})

test('while a long page scrolls, the header, the outline and the name of the file being read stay in view', async ({ page }) => {
  // A window so short that the conformance change is several screens of source, and its outline is taller than the window.
  await page.setViewportSize({ width: 1200, height: 320 })
  const built = await buildConformance()
  await rw(built.directory, ['map', 'draft', SUBJECT, '--from', FULL])
  const serving = await review(built.directory, [SUBJECT])
  try {
    await page.goto(serving.link)
    await expect(pageHeading(page)).toHaveText('Retry failed fetches')
    // The last place in the outline, opened by its address: the outline shows it without being scrolled by hand.
    await page.goto(`${serving.origin}/#/unmapped/source`)
    await expect(pageHeading(page)).toHaveText('Source of Unmapped')
    const outline = page.getByRole('navigation', { name: 'Map outline' })
    const within = async () =>
      outline.evaluate((nav) => {
        const box = nav.getBoundingClientRect()
        const row = nav.querySelector('[aria-current="true"]')!.getBoundingClientRect()
        return { scrolls: nav.scrollHeight > nav.clientHeight, above: box.top - row.top, below: row.bottom - box.bottom }
      })
    // Once what is accepted has arrived, each row of the outline is a line taller than it was first drawn.
    await expect(outline).toContainText('0 of 2 accepted')
    expect((await within()).scrolls, 'the outline is taller than its box').toBe(true)
    await expect.poll(async () => (await within()).below, 'the current place is not below the outline’s box').toBeLessThanOrEqual(0)
    expect((await within()).above, 'the current place is not above the outline’s box').toBeLessThanOrEqual(0)

    // A place whose source is several files. Scroll until the second file's first lines have passed the header.
    await page.goto(`${serving.origin}/#/node/housekeeping/source`)
    await expect(pageHeading(page)).toHaveText('Source of 3 Housekeeping')
    const second = page.locator('section.file').nth(1)
    await second.locator('[data-line]').first().waitFor()
    // The header is as tall as it will be once it has the progress in it.
    await expect(page.getByText(/^Accepted at source:/)).toBeVisible()
    await second.evaluate((section) => window.scrollTo(0, section.getBoundingClientRect().top + window.scrollY - 20))
    await expect.poll(() => page.evaluate(() => window.scrollY)).toBeGreaterThan(200)
    const look = () => page.evaluate(() => {
      const box = (element: Element) => element.getBoundingClientRect()
      const header = box(document.querySelector('header.page-header')!)
      const outline = box(document.querySelector('nav.map-outline')!)
      const file = document.querySelectorAll('section.file')[1]!
      return {
        headerTop: header.top,
        headerBottom: header.bottom,
        outlineTop: outline.top,
        outlineBottom: outline.bottom,
        window: window.innerHeight,
        fileTop: box(file).top,
        nameTop: box(file.querySelector('.file-header')!).top,
        name: file.querySelector('.file-path')!.textContent,
      }
    })
    // The page learns the header's height when it changes, a frame after it does.
    await expect.poll(async () => Math.abs((await look()).nameTop - (await look()).headerBottom)).toBeLessThanOrEqual(1)
    const seen = await look()
    expect(seen.headerTop, 'the header is at the top of the window').toBe(0)
    expect(seen.fileTop, 'the file has scrolled under the header').toBeLessThan(seen.headerBottom)
    expect(Math.abs(seen.nameTop - seen.headerBottom), `the name of ${seen.name} is right beneath the header`).toBeLessThanOrEqual(1)
    expect(seen.outlineTop, 'the outline is beneath the header').toBeGreaterThanOrEqual(seen.headerBottom)
    expect(seen.outlineBottom, 'the outline is inside the window').toBeLessThanOrEqual(seen.window)

    // A move starts the next page at its top, with the keyboard at its heading.
    await page.keyboard.press('p')
    await expect(pageHeading(page)).toHaveText('Source of 2 Files moved and removed')
    await expect(pageHeading(page)).toBeFocused()
    expect(await page.evaluate(() => window.scrollY), 'the page is at its top').toBe(0)
    await expect(page.getByRole('navigation', { name: 'Breadcrumbs' })).toBeInViewport()

    // The lines a sentence cites are listed under the prose, below this window. Its marker brings them into view.
    await page.goto(`${serving.origin}/#/node/retry-call`)
    await expect(pageHeading(page)).toHaveText('1.1 The call site')
    const marker = page.getByRole('button', { name: 'Citation 2: src/fetch.txt:2 at base' })
    await expect(marker).toHaveAttribute('aria-expanded', 'false')
    await expect(page.getByRole('list', { name: 'Cited lines' }).getByRole('listitem').nth(1)).not.toBeInViewport()
    await marker.click()
    await expect(marker).toHaveAttribute('aria-expanded', 'true')
    await expect(page.locator('.quote', { hasText: 'let page = get(url)' })).toBeInViewport()
  } finally {
    serving.stop()
    await built.remove()
  }
})

test('a hunk is accepted and commented on beneath its last line, and a comment is read beneath the line it is about', async ({ page }) => {
  const built = await buildConformance()
  await rw(built.directory, ['map', 'draft', SUBJECT, '--from', FULL])
  // A comment about the one changed line of the hunk, and one about a line that was there before the change.
  await rw(built.directory, ['comments', 'add', SUBJECT, '--at', 'src/fetch.txt:2', '--body', 'About the new line 2.'])
  await rw(built.directory, ['comments', 'add', SUBJECT, '--at', 'src/fetch.txt:4', '--side', 'base', '--body', 'About the old line 4.'])
  const serving = await review(built.directory, [SUBJECT])
  try {
    await page.goto(serving.link)
    await expect(pageHeading(page)).toHaveText('Retry failed fetches')
    // The source of "1.1 The call site": lines 1 to 5 of fetch.txt, of which line 2 changed.
    await page.goto(`${serving.origin}/#/node/retry-call/source`)
    const file = page.locator('section.file', { hasText: 'src/fetch.txt' })
    const row = file.getByRole('group', { name: /^Hunk of src\/fetch\.txt, / })
    await expect(row.getByRole('button', { name: 'Accept' })).toBeVisible()
    await expect(row.getByRole('button', { name: 'Comment' })).toBeVisible()
    await expect(file.getByRole('list', { name: 'Comments on src/fetch.txt, new line 2' })).toContainText('About the new line 2.')
    await expect(file.getByRole('list', { name: 'Comments on src/fetch.txt, old line 4' })).toContainText('About the old line 4.')

    // Where each is, against the lines the renderer drew.
    const measure = () =>
      file.evaluate((section) => {
        const root = [...section.querySelectorAll('*')].find((element) => element.shadowRoot)!.shadowRoot!
        const lines = [...root.querySelectorAll('[data-line]')].map((line) => ({
          type: line.getAttribute('data-line-type'),
          number: Number(line.getAttribute('data-line')),
          top: line.getBoundingClientRect().top,
          bottom: line.getBoundingClientRect().bottom,
        }))
        const box = (name: string) => section.querySelector(`[aria-label="${name}"]`)!.getBoundingClientRect()
        return {
          lines,
          row: box([...section.querySelectorAll('[role="group"]')][0]!.getAttribute('aria-label')!),
          onNew: box('Comments on src/fetch.txt, new line 2'),
          onOld: box('Comments on src/fetch.txt, old line 4'),
        }
      })
    const seen = await measure()
    const added = seen.lines.find((line) => line.type === 'change-addition' && line.number === 2)!
    const after = (number: number) => seen.lines.find((line) => line.type === 'context' && line.number === number)!
    const last = seen.lines.at(-1)!
    expect(last.number, 'the hunk ends at line 5').toBe(5)
    // The thread about new line 2 is between that line and line 3.
    expect(seen.onNew.top, 'beneath the line it is about').toBeGreaterThanOrEqual(added.bottom - 1)
    expect(seen.onNew.bottom, 'above the next line').toBeLessThanOrEqual(after(3).top + 1)
    // Line 4 did not change, so it is drawn once, and the thread about old line 4 is beneath it.
    expect(seen.onOld.top).toBeGreaterThanOrEqual(after(4).bottom - 1)
    expect(seen.onOld.bottom).toBeLessThanOrEqual(after(5).top + 1)
    // The hunk's row is beneath its last line, and nothing of the diff is beneath the row.
    expect(seen.row.top, 'the row is beneath the last line').toBeGreaterThanOrEqual(last.bottom - 1)
    expect(seen.row.top - last.bottom, 'right beneath it').toBeLessThan(8)

    // The box to write in opens in that row, so the lines stay on the screen above it.
    await row.getByRole('button', { name: 'Comment' }).click()
    const box = await row.getByRole('textbox', { name: 'Comment' }).boundingBox()
    expect(box!.y, 'the box is beneath the hunk').toBeGreaterThanOrEqual((await measure()).lines.at(-1)!.bottom - 1)

    // It is written and left from the keyboard, which goes back to the button that opened it.
    await expect(row.getByRole('textbox', { name: 'Comment' })).toBeFocused()
    await page.keyboard.type('n is a letter here, not a move')
    await page.keyboard.press('Escape')
    await expect(row.getByRole('button', { name: 'Comment' })).toBeFocused()
    await expect(pageHeading(page)).toHaveText('Source of 1.1 The call site')
    await page.keyboard.press('Enter')
    await expect(row.getByRole('textbox', { name: 'Comment' })).toHaveValue('n is a letter here, not a move')
    await page.keyboard.press('ControlOrMeta+Enter')
    await expect(file.getByRole('list', { name: 'Comments on src/fetch.txt, new line 2' })).toContainText('n is a letter here, not a move')
    await expect(row.getByRole('button', { name: 'Comment' })).toBeFocused()
  } finally {
    serving.stop()
    await built.remove()
  }
})

test('accepting a hunk does not draw the diffs on the page again', async ({ page }) => {
  const built = await buildConformance()
  await rw(built.directory, ['map', 'draft', SUBJECT, '--from', FULL])
  const serving = await review(built.directory, [SUBJECT])
  try {
    await page.goto(serving.link)
    await expect(pageHeading(page)).toHaveText('Retry failed fetches')
    // A chapter's source: three files under two sketches.
    await page.goto(`${serving.origin}/#/node/retry/source`)
    await expect(pageHeading(page)).toHaveText('Source of 1 Retry logic')
    await expect(page.getByRole('group', { name: /^Hunk of / })).toHaveCount(3)
    // Mark the first line the renderer drew in each file. A mark lives on the element, so one drawn anew has none.
    const marked = await page.evaluate(() => {
      const roots = [...document.querySelectorAll('section.file')].map(
        (section) => [...section.querySelectorAll('*')].find((element) => element.shadowRoot)!.shadowRoot!,
      )
      for (const root of roots) (root.querySelector('[data-line]') as Element & { seen?: boolean }).seen = true
      return roots.length
    })
    expect(marked).toBe(3)
    const kept = () =>
      page.evaluate(
        () =>
          [...document.querySelectorAll('section.file')].filter((section) => {
            const root = [...section.querySelectorAll('*')].find((element) => element.shadowRoot)!.shadowRoot!
            return (root.querySelector('[data-line]') as Element & { seen?: boolean }).seen === true
          }).length,
      )

    // One hunk, then everything on the page, then a comment: each changes what the rows say and none the lines.
    const first = page.getByRole('group', { name: /^Hunk of src\/fetch\.txt, / }).first()
    await first.getByRole('button', { name: 'Accept' }).click()
    await expect(first).toContainText('accepted, read with care')
    expect(await kept(), 'after accepting one hunk').toBe(3)
    await page.keyboard.press('a')
    await expect(page.getByRole('navigation', { name: 'Map outline' })).toContainText('9 of 9 accepted')
    expect(await kept(), 'after accepting all of them').toBe(3)
    await first.getByRole('button', { name: 'Comment' }).click()
    await first.getByRole('textbox', { name: 'Comment' }).fill('Why three?')
    await first.getByRole('button', { name: 'Save' }).click()
    await expect(page.getByRole('list', { name: /^Comments on src\/fetch\.txt/ })).toContainText('Why three?')
    expect(await kept(), 'after a comment').toBe(3)
  } finally {
    serving.stop()
    await built.remove()
  }
})

test('what is accepted on the page is what rw brain status says, and it is kept', async ({ page }) => {
  const built = await buildConformance()
  await rw(built.directory, ['map', 'draft', SUBJECT, '--from', FULL])
  const status = async () =>
    JSON.parse(await rw(built.directory, ['brain', 'status', SUBJECT, '--json'])) as {
      accepted: number
      total: number
      hunks: { id: string; accepted: number; total: number; scrutiny?: number }[]
    }
  const before = await status()
  expect(before.accepted).toBe(0)
  const serving = await review(built.directory, [SUBJECT])
  const log = watch(page)
  const progress = page.getByText(/^Accepted at source:/)
  try {
    await page.goto(serving.link)
    await expect(progress).toHaveText(`Accepted at source: 0 of ${before.total}`)

    // The source of "1.1 The call site": one hunk of fetch.txt, and retry.txt.
    await page.goto(`${serving.origin}/#/node/retry-call/source`)
    await expect(pageHeading(page)).toHaveText('Source of 1.1 The call site')
    // The hunk's own row, which is where it is accepted.
    const fetch = page.getByRole('group', { name: /^Hunk of src\/fetch\.txt, / })
    await expect(fetch).toContainText('not accepted')
    await fetch.getByRole('button', { name: 'Accept' }).click()
    await expect(fetch).toContainText('accepted, read with care')
    await expect(progress).toHaveText(`Accepted at source: 2 of ${before.total}`)

    // The command line sees the same brain: that hunk, read with care, since its chapter is high risk.
    let now = await status()
    expect(now.accepted).toBe(2)
    expect(now.hunks.filter((hunk) => hunk.accepted > 0).map((hunk) => hunk.scrutiny)).toEqual([3])

    // `a` accepts everything this page shows; a reload shows it is kept.
    await page.keyboard.press('a')
    await expect(progress).toHaveText(`Accepted at source: 9 of ${before.total}`)
    await page.reload()
    await expect(progress).toHaveText(`Accepted at source: 9 of ${before.total}`)
    await expect(page.getByRole('navigation', { name: 'Map outline' })).toContainText('9 of 9 accepted')
    now = await status()
    expect(now.accepted).toBe(9)

    // Forgetting on the command line shows on the page. (That it does without a
    // reload is shown in events.spec.ts.)
    await rw(built.directory, ['brain', 'forget', SUBJECT, '--chapter', 'retry-call'])
    await page.reload()
    await expect(progress).toHaveText(`Accepted at source: 0 of ${before.total}`)
    expect(log.problems, 'no errors on the console').toEqual([])
  } finally {
    serving.stop()
    await built.remove()
  }
})

test('a comment written on the page is the comment rw comments export prints', async ({ page }) => {
  const built = await buildConformance()
  await rw(built.directory, ['map', 'draft', SUBJECT, '--from', FULL])
  const serving = await review(built.directory, [SUBJECT])
  const log = watch(page)
  try {
    await page.goto(`${serving.link}`)
    await expect(pageHeading(page)).toHaveText('Retry failed fetches')
    await page.goto(`${serving.origin}/#/node/retry-call/source`)
    await expect(pageHeading(page)).toHaveText('Source of 1.1 The call site')

    // On a hunk: the comment is about its changed line.
    const fetch = page.getByRole('group', { name: /^Hunk of src\/fetch\.txt, / })
    await fetch.getByRole('button', { name: 'Comment' }).click()
    await fetch.getByRole('textbox', { name: 'Comment' }).fill('Why three? <b>Make it a setting.</b>')
    await fetch.getByRole('button', { name: 'Save' }).click()
    const thread = page.getByRole('list', { name: 'Comments on src/fetch.txt' }).getByRole('listitem')
    await expect(thread).toContainText('src/fetch.txt:2 at head')
    await expect(thread.locator('.comment-body')).toHaveText('Why three? <b>Make it a setting.</b>')
    expect(await page.locator('main b').count(), 'a comment is drawn as text').toBe(0)

    // On a chapter.
    await page.keyboard.press('u')
    await page.keyboard.press('u')
    await expect(pageHeading(page)).toHaveText('1 Retry logic')
    const chapter = page.getByRole('region', { name: 'Comments on this chapter' })
    await chapter.getByRole('button', { name: 'Comment on this chapter' }).click()
    await chapter.getByRole('textbox').fill('Say what happens when every try fails.')
    await chapter.getByRole('button', { name: 'Save' }).click()
    await expect(chapter).toContainText('Say what happens when every try fails.')

    // The command line has both, about the same lines and the same chapter.
    const listed = JSON.parse(await rw(built.directory, ['comments', 'list', SUBJECT, '--json'])) as {
      comments: { comment: { body: string; anchors: Record<string, unknown>[] }; placed: boolean }[]
    }
    expect(listed.comments.map((each) => each.comment.body)).toEqual([
      'Why three? <b>Make it a setting.</b>',
      'Say what happens when every try fails.',
    ])
    expect(listed.comments[0]!.comment.anchors[0]).toMatchObject({
      file: 'src/fetch.txt',
      side: 'head',
      range: [2, 2],
      quote: '    let page = retry(3, || get(url))',
    })
    expect(listed.comments[1]!.comment.anchors[0]).toMatchObject({ node: 'retry' })
    const exported = await rw(built.directory, ['comments', 'export', SUBJECT, '--format', 'md'])
    expect(exported).toContain('## 1. On `src/fetch.txt`, line 2, after the change')
    expect(exported).toContain('    let page = retry(3, || get(url))')
    expect(exported).toContain('## 2. On the chapter `retry` of the map')

    // A comment resolved on the command line shows as resolved after a reload.
    const id = (await rw(built.directory, ['comments', 'list', SUBJECT])).split(/\s+/)[0]!
    await rw(built.directory, ['comments', 'resolve', id, SUBJECT])
    await page.goto(`${serving.origin}/#/node/retry-call/source`)
    await page.reload()
    await expect(page.getByRole('list', { name: 'Comments on src/fetch.txt' }).getByRole('listitem')).toContainText('resolved')
    expect(log.problems, 'no errors on the console').toEqual([])
  } finally {
    serving.stop()
    await built.remove()
  }
})

test('each of RW\'s snippet kinds has its view, and any other kind its fallback', async ({ page }) => {
  const built = await buildConformance()
  const snippets = join(REPO, 'spec/conformance/maps/snippets.json')
  await rw(built.directory, ['map', 'draft', SUBJECT, '--from', snippets])
  const diff = await rwDiffJson(built.directory, [SUBJECT])
  const serving = await review(built.directory, [SUBJECT])
  const log = watch(page)
  try {
    await page.goto(serving.link)
    await expect(pageHeading(page)).toHaveText('Retry failed fetches')
    await page.goto(`${serving.origin}/#/node/retry-call`)
    await expect(pageHeading(page)).toHaveText('1.1 The call site')

    // rw/diff: the hunk it names, drawn from RW's hunks, row for row.
    const diffSnippet = page.getByRole('complementary', { name: 'Snippet: rw/diff' })
    await expect(diffSnippet).toContainText('Derived, not run')
    const map = JSON.parse(await readFile(snippets, 'utf8'))
    const hunk = map.root.children[0].children[0].body[2].snippet.data.hunk as string
    const expected = { subject: diff.subject, files: diff.files.map((file) => ({ ...file, hunks: file.hunks.filter((each) => each.id === hunk) })).filter((file) => file.hunks.length > 0) }
    const drawn = await drawnFilesWhenComplete(page, expected)
    expect(drawn.length).toBe(1)
    expect(drawn[0]!.rows).toEqual(expectedRows(expected.files[0]!))

    // rw/context and rw/example: the text itself.
    const context = page.getByRole('complementary', { name: 'Snippet: rw/context' })
    await expect(context).toContainText('The loop the call now runs in.')
    await expect(context.locator('pre')).toHaveText('    loop {\n        if let Ok(value) = action() {\n            return value\n        }\n    }')
    const example = page.getByRole('complementary', { name: 'Snippet: rw/example' })
    await expect(example).toContainText('Illustrative, not run')
    await expect(example.locator('pre')).toHaveText('fetch("https://example.com")')

    // rw/test and rw/finding, on the next sketch.
    await page.keyboard.press('n')
    await expect(pageHeading(page)).toHaveText('1.2 The limit')
    await expect(page.getByRole('complementary', { name: 'Snippet: rw/test' })).toContainText('Test limit_is_three. RW has not run it.')
    const finding = page.getByRole('complementary', { name: 'Snippet: rw/finding' })
    await expect(finding).toContainText('Reported by another system')
    await expect(finding).toContainText('The limit is a bare number.')

    // A kind RW has no view for: its fallback, and nothing of its data.
    await page.goto(`${serving.origin}/#/node/files`)
    const other = page.getByRole('complementary', { name: 'Snippet: linear/issue' })
    await expect(other).toContainText('LIN-123: Fetches should retry')
    await expect(other).toContainText('RW has no view for this kind')
    expect(log.problems, 'no errors on the console').toEqual([])
  } finally {
    serving.stop()
    await built.remove()
  }
})

// No page in this one, and it is here for what `rw` it runs. A map's revision
// ID depends on how a number is read from text. The Rust tests are built with
// a test-only dependency that makes serde_json read numbers exactly, whether
// or not RW asks for that itself, so they cannot tell. These tests run the
// `rw` that is built as it is shipped.
test('the built rw gives a map that holds an awkward number the ID a second implementation gives it', async () => {
  const built = await buildConformance()
  try {
    const file = join(REPO, 'spec/conformance/raw/number-that-needs-care.json')
    const text = await readFile(file, 'utf8')
    // RFC 8785's own sample, as it is written, not as a parser would write it back.
    expect(text).toContain('333333333.33333329')
    const report = JSON.parse(await rw(built.directory, ['map', 'validate', SUBJECT, '--from', file, '--json'])) as {
      valid: boolean
      revision: string
    }
    expect(report.valid).toBe(true)

    // scripts/map-revision.mjs shares no code with RW. It is handed the text.
    const second = spawnSync(process.execPath, [join(REPO, 'scripts/map-revision.mjs')], {
      input: `[${text}]`,
      encoding: 'utf8',
    })
    expect(second.status, second.stderr).toBe(0)
    const [theirs] = JSON.parse(second.stdout) as { canonical: string; revision: string }[]
    expect(theirs.canonical).toContain('"x-number-that-needs-care":333333333.3333333}')
    expect(report.revision).toBe(theirs.revision)
  } finally {
    await built.remove()
  }
})
