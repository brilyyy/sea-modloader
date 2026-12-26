import test from 'node:test'
import assert from 'node:assert/strict'
import { createSea } from './sea.js'

const seconds = (sea, s) => { for (let i = 0; i < s * 120; i++) sea.step() }

test('settles at rest on flat water, 42 % under', () => {
  const sea = createSea({ flat: true }); sea.ball.p[1] = 1; seconds(sea, 40)
  assert.ok(Math.hypot(...sea.ball.v) < 0.01, `speed ${sea.ball.v}`); assert.ok(Math.abs(sea.ball.p[1] - 0.08) < 0.05, `height ${sea.ball.p[1]}`)
})
test('stays in its range after strong pushes, on moving water', () => {
  const sea = createSea({ range: [2, 0.4] }); let far = [0, 0, 0]
  for (let n = 0; n < 60; n++) { sea.push(((n * 7919) % 41) - 20, (n % 5) * 4, ((n * 104729) % 41) - 20); for (let i = 0; i < 90; i++) { sea.step(); far = far.map((f, j) => Math.max(f, Math.abs(sea.ball.p[j]))) } }
  assert.ok(far[0] <= 2.5 + 1e-9 && far[2] <= 0.5 + 1e-9 && far[1] <= 1.1, `farthest ${far}`)
  seconds(sea, 30); assert.ok(Math.abs(sea.ball.p[0]) < 1.6 && Math.abs(sea.ball.p[1]) < 0.5, `later ${sea.ball.p}`)
})
test('rides and turns with the waves', () => {
  const sea = createSea(); let lo = 9, hi = -9, turn = 0
  for (let i = 0; i < 120 * 30; i++) { sea.step(); lo = Math.min(lo, sea.ball.p[1]); hi = Math.max(hi, sea.ball.p[1]); turn = Math.max(turn, Math.hypot(...sea.ball.w)) }
  assert.ok(hi - lo > 0.08, `bob ${hi - lo}`); assert.ok(turn > 0.02, `turn ${turn}`)
})
test('same path at 60 and 120 Hz', () => {
  const a = createSea(), b = createSea(); a.push(2, 0, 0); b.push(2, 0, 0)
  for (let i = 0; i < 600; i++) a.advance(1 / 60 + 1e-9); for (let i = 0; i < 1200; i++) b.advance(1 / 120 + 1e-9)
  assert.ok(Math.abs(a.ball.p[0] - b.ball.p[0]) < 0.02)
})
