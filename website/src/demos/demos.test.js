// The rules of each demo. Run by `node --test`.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { parseBenchmark } from '../../content/benchmark.ts'
import demos from './all.js'
import files, { winner } from './files.js'
import rules, { conditions } from './rules.js'
import limits, { LIMIT } from './limits.js'
import plugins, { screens } from './plugins.js'
const run = (d, s, acts) => acts.reduce((s, [a, b]) => d.act(s, a, b), s), wait = (d, s, sec) => { for (let i = 0; i < sec * 20; i++) s = d.tick(s, 0.05); return s }
const all = demos(parseBenchmark(readFileSync(new URL('../../../BENCHMARK.md', import.meta.url), 'utf8')))

test('files: layer first, then the order of the mods; an empty file falls through', () => {
  let s = run(files, files.initial(), [['tab', 'two']]); assert.deepEqual(winner(s), { layer: 2, mod: 0 })
  s = files.act(s, 'swap'); assert.deepEqual(winner(s), { layer: 2, mod: 1 })
  assert.deepEqual(winner(files.act(s, 'cell', '0.1')), { layer: 1, mod: 0 }) // a mount of the second mod beats replace_cpk of the first
  assert.deepEqual(winner(files.act(s, 'tab', 'empty')), { layer: 2, mod: 0 })
  s = files.act(files.act(s, 'tab', 'new'), 'disk'); assert.equal(winner(s), null); assert.deepEqual(winner(wait(files, s, 2.1)), { layer: 2, mod: 0 })
})
test('rules: they count only for their home team, and only once saved; a mistake keeps the old version', () => {
  let s = rules.initial(); assert.equal(conditions(s).weather, 'snow')
  assert.equal(conditions(rules.act(s, 'home', '102')).weather, 'fine')
  s = rules.act(s, 'set', 'weather'); assert.equal(conditions(s).weather, 'snow'); assert.equal(conditions(rules.act(s, 'save')).weather, 'fine')
  s = run(rules, s, [['tab', 'mistake'], ['save']]); assert.equal(s.live.weather, 'rain'); assert.equal(s.log, 'failed')
})
test('limits: an endless loop is stopped at its limit, a short script ends by itself', () => {
  const s = wait(limits, limits.act(limits.initial(), 'run'), 5); assert.equal(s.state, 'stopped'); assert.equal(s.ms, 50)
  assert.equal(wait(limits, run(limits, s, [['loop'], ['run']]), 5).state, 'done')
})
test('memory: the read that passes the limit fails, the other tanks stay; replacing files fills no tank', () => {
  let s = run(limits, limits.initial(), [['tab', 'memory'], ...Array(7).fill(['read'])]); assert.equal(s.used, 28); assert.equal(s.failed, false)
  const over = limits.act(s, 'read'); assert.equal(over.failed, true); assert.ok(over.used < LIMIT); assert.deepEqual(over.others, s.others)
  const pack = limits.act(s, 'pack'); assert.equal(pack.used, s.used); assert.deepEqual(pack.others, s.others)
})
test('memory: the limit is the one in docs/SCRIPTING.md', () => {
  assert.match(readFileSync(new URL('../../../docs/SCRIPTING.md', import.meta.url), 'utf8'), new RegExp(`with ${LIMIT} MiB of memory`))
})
test('plugins: only with native: and only after a restart', () => {
  let s = run(plugins, plugins.initial(), [['mods']]); assert.deepEqual(screens(s.live), [4]); s = plugins.act(s, 'start'); assert.equal(screens(s.live).length, 5)
})
test('benchmark: the sentences say what BENCHMARK.md says', () => {
  const bench = all.at(-1), said = (tab) => bench.view(bench.act(bench.initial(), 'tab', tab)).result
  assert.match(said('load'), /3\.7 s faster.*about 1\.3 s/)
  assert.match(said('cpu'), /3 % more with files and 8 % more with modules/)
})
test('every control of every demo works in any order', () => {
  let seed = 7; const rnd = (n) => (seed = (seed * 48271) % 2147483647) % n
  for (const d of all) {
    let s = d.initial()
    for (let i = 0; i < 1500; i++) {
      const view = d.view(s), text = JSON.stringify(view); assert.doesNotMatch(text, /undefined|NaN|\[object/, d.id)
      const acts = [
        ...d.tabs.map(([id]) => ['tab', id]),
        ...[...view.buttons, ...view.marks].filter((b) => b.act).map((b) => [b.act, b.arg]),
        ...view.code.flatMap((c) => [...c.code.matchAll(/‹(\w+)(?::([^|]*))?\|[^›]*›/g)].map((m) => [m[1], m[2] ?? ''])),
      ]
      s = d.act(s, ...acts[rnd(acts.length)]); if (rnd(3) === 0) s = wait(d, s, 0.5)
    }
  }
})
