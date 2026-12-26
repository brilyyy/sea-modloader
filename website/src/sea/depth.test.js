import { test } from 'node:test'
import assert from 'node:assert/strict'
import { lookAt } from './depth.js'

test('light above, marine snow below, and no jumps between', () => {
  assert.equal(lookAt(0).caustic, 1); assert.equal(lookAt(0).snow, 0)
  assert.ok(lookAt(0.45).dust > 0.9 && lookAt(0.45).bubble > 0.9)
  assert.equal(lookAt(0.8).shaft, 0); assert.equal(lookAt(0.8).snow, 1)
  assert.equal(lookAt(1).floor, 1); assert.deepEqual(lookAt(-1), lookAt(0))
  for (let d = 0; d < 1; d += 0.01) for (const [k, v] of Object.entries(lookAt(d))) assert.ok(Math.abs(lookAt(d + 0.01)[k] - v) < 0.2, `${k} at ${d}`)
})
