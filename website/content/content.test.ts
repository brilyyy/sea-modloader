import test from 'node:test'
import { globSync, readFileSync } from 'node:fs'
import assert from 'node:assert/strict'
import { fileURLToPath } from 'node:url'
import { parseBenchmark, parseRun } from './benchmark.ts'
import { parseChangelog } from './changelog.ts'
import { PLUGIN } from './landing.ts'
import { loadContent } from './load.ts'
import { createSlugger, renderMarkdown } from './markdown.ts'

test('heading ids match GitHub', () => {
  const slug = createSlugger()
  assert.equal(slug('Overlay, keys and saved values'), 'overlay-keys-and-saved-values')
  assert.equal(slug('ctx.store.get(key), ctx.store.set(key, value)'), 'ctxstoregetkey-ctxstoresetkey-value')
  assert.equal(slug('Setting'), 'setting')
  assert.equal(slug('Setting'), 'setting-1')
})

test('links are resolved, or stay text', () => {
  const { html } = renderMarkdown('[a](x.md) [b](starter)', (href) => (href === 'x.md' ? '/docs/x' : null))
  assert.equal(html, '<p><a href="/docs/x">a</a> b</p>\n')
})

test('hidden Rust lines, file names, tables', () => {
  const { html } = renderMarkdown('In `a/b.toml`:\n\n```toml\nx = 1\n```\n\n```rust,no_run\n# fn main() {}\nlet a;\n```\n\n## T\n\n| n | v |\n|---|--:|\n| a | 1 |', () => null)
  assert.match(html, /<span>a\/b\.toml<\/span>/)
  assert.doesNotMatch(html, /main/)
  assert.match(html, /aria-label="T"/)
  assert.match(html, /<td class="right">1<\/td>/)
})

test('benchmark values', () => {
  assert.deepEqual(parseRun('**22.7** (22.7–23.4)'), { median: 22.7, low: 22.7, high: 23.4 })
  assert.deepEqual(parseRun('8.4'), { median: 8.4, low: 8.4, high: 8.4 })
  assert.throws(() => parseBenchmark('| a |\n|---|'), /Results table/)
})

test('the changelog begins with the current version', () => {
  const text = '# Changelog\n\n## 1.1.0 (2026-01-02)\n\n### New\n\n- A thing\n\n## 1.0.0 (2026-01-01)\n\nFirst.\n'
  const read = parseChangelog(text, '1.1.0', (href) => href)
  assert.deepEqual(read.map((r) => [r.version, r.date]), [['1.1.0', '2026-01-02'], ['1.0.0', '2026-01-01']])
  assert.match(read[0]!.html, /<h3>New<\/h3>/)
  assert.throws(() => parseChangelog(text, '1.2.0', (href) => href), /newest version is 1\.1\.0/)
  assert.throws(() => parseChangelog('## soon\n\n- A thing', '1.1.0', (href) => href), /cannot read/)
})

test('the repository builds, so every internal link and anchor leads somewhere', () => {
  const { site, search } = loadContent(fileURLToPath(new URL('../..', import.meta.url)))
  assert.equal(site.benchmark.load.length, 5)
  assert.ok(search.length > 50)
})

test('the code and the lists of "Build your own mod" are true to the documents', () => {
  const read = (file: string) => readFileSync(new URL(`../../${file}`, import.meta.url), 'utf8')
  const plugins = read('docs/PLUGINS.md')
  // every line of the shortened lib.rs, apart from the one that replaces the document's `match`
  for (const line of PLUGIN.split('\n').map((l) => l.trim().replace(/;$/, '')).filter((l) => l.length > 2 && !l.startsWith('if let'))) assert.ok(plugins.includes(line), line)
  for (const said of ['Event::Key("F6")', 'full access to the game and your computer', 'Sea cannot sandbox it', '## Memory services (`unsafe`)', '`hook(', '`rewrite(', '`mount(', '`overlay(', '`image(', '`bind(', '`sound(', '`timer(', '`emit(', '`call(', '`store_set(', '`game_rule(', '`camera(', '`video(', '| `MatchInfo` |', '| `Score` |']) assert.ok(plugins.includes(said), said)
  const scripting = read('docs/SCRIPTING.md')
  for (const said of ['ctx.on("match_info"', 'ctx.on("score"', 'ctx.rewrite', 'ctx.mount', 'ctx.overlay.image', 'ctx.key', 'ctx.sound', 'ctx.every', 'ctx.store', 'ctx.game.rule', 'ctx.game.camera', 'ctx.emit', 'ctx.call', 'sea/sea.d.luau']) assert.ok(scripting.includes(said), said)
})

test('no dashes in the texts of the start page and the 404 page', () => {
  const files = globSync('{components,demos,routes}/**/*.{js,ts,tsx}', { cwd: fileURLToPath(new URL('../src', import.meta.url)) })
  assert.ok(files.length > 20)
  for (const file of files) assert.doesNotMatch(readFileSync(new URL(`../src/${file}`, import.meta.url), 'utf8'), /[\u2013\u2014]/, file)
})

test('every link of llms.txt and of the Markdown leads to a file that is written', () => {
  const { texts } = loadContent(fileURLToPath(new URL('../..', import.meta.url)))
  const links = (text: string) => [...text.replace(/^```[\s\S]*?^```/gm, '').matchAll(/\]\((\/[^)#]*)/g)].map((m) => m[1]!)
  assert.ok(links(texts['/llms.txt']!).length >= 10)
  for (const [file, text] of Object.entries(texts)) {
    for (const link of links(text)) assert.ok(link in texts, `${file}: ${link}`)
    assert.doesNotMatch(text.replace(/^```[\s\S]*?^```/gm, ''), /\]\((?!\/|#|[a-z]+:)/, file)
  }
})
