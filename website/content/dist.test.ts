// Names in private/names.txt, one pattern per line, may stand nowhere on the built site. Runs on dist/, so build first.
import assert from 'node:assert/strict'
import { existsSync, readdirSync, readFileSync } from 'node:fs'
import path from 'node:path'
import { test } from 'node:test'

const dist = path.join(import.meta.dirname, '..', 'dist', 'client')

const names = path.join(import.meta.dirname, '..', '..', 'private', 'names.txt')

test('nothing private is named in the built site', { skip: !existsSync(dist) || !existsSync(names) }, () => {
  const pattern = new RegExp(readFileSync(names, 'utf8').trim().split('\n').join('|'), 'i')
  for (const file of readdirSync(dist, { recursive: true, encoding: 'utf8' })) {
    if (!/\.(html|js|css|json|md|txt|svg)$/.test(file)) continue
    assert.doesNotMatch(readFileSync(path.join(dist, file), 'utf8'), pattern, file)
  }
})
