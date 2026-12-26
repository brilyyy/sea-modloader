// node --test content/split.test.ts
import assert from 'node:assert/strict'
import { test } from 'node:test'
import path from 'node:path'
import { loadDocs } from './split.ts'

const { pages, fns, moved } = loadDocs(path.resolve(import.meta.dirname, '../..')) // throws when a part is missing, used twice or linked wrongly
const page = (p: string) => pages.find((x) => x.path === p.split('#')[0])

test('every address on a page leads to a page and a heading', () => {
  const hrefs = pages.flatMap((p) => [...p.html.matchAll(/href="([/#][^"]*)"/g)].map((m) => (m[1]![0] === '#' ? p.path + m[1] : m[1]!)))
  for (const href of [...hrefs, ...Object.values(moved)]) {
    if (/^\/(benchmark|changelog|docs|docs\/functions)$/.test(href)) continue
    const [, hash] = href.split('#')
    assert.ok(page(href), href)
    if (hash) assert.ok(page(href)!.html.includes(`id="${hash}"`), href)
  }
})
test('old anchors arrive', () => {
  assert.equal(moved['/docs/scripting#game-rules'], '/docs/scripting/game-rules')
  assert.equal(moved['/docs/scripting#kit-rules'], '/docs/scripting/game-rules#kit-rules')
  assert.equal(moved['/docs/scripting#at-a-glance'], '/docs/functions')
  assert.equal(moved['/docs#install'], '/docs/install#install')
  assert.equal(moved['/docs/scripting#how-scripts-run'], undefined) // still there
})
test('functions carry what the documents say', () => {
  const fn = (key: string) => fns.find((x) => x.key === key)!
  assert.equal(fn('ctx.provide').since, '0.18.0')
  assert.equal(fn('ctx.toml').since, '0.14.0')
  assert.equal(fn('ctx.rewrite').since, undefined) // only its wildcard is new
  assert.equal(fn('ctx.overlay.image').since, undefined) // only its option is new
  assert.equal(fn('ctx.key').id, 'ctxkeyname-fn')
  assert.deepEqual(fn('ctx.game.uniform').plugin, ['uniform(json)'])
  assert.ok(fn('ctx.overlay.is_open'))
  assert.equal(new Set(fns.map((x) => x.key)).size, fns.length)
})

test('small headings', () => {
  const rules = pages.find((p) => p.path === '/docs/scripting/game-rules')!, at = (id: string) => rules.headings.find((h) => h.id === id)!
  assert.equal(at('online-matches').within, undefined) // directly below the title: always listed
  assert.equal(rules.headings[at('choosing-kits').within!]!.id, 'kit-rules')
  assert.match(rules.html, /<section class="gaps"><h3 class="minor"/)
  assert.match(pages.find((p) => p.path === '/docs/scripting')!.html, /table-box limits/)
})
