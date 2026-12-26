import { Link, useNavigate } from '@tanstack/react-router'
import { AnimatePresence } from 'motion/react'
import * as m from 'motion/react-m'
import { useEffect, useState } from 'react'
import fns from 'virtual:functions'
import { at, depth, groups } from '@/lib/site'
import type { Fn } from '../../../content/split.ts'
import { Frame } from './frame'

/** Every word must be somewhere in the entry. */
const matches = (fn: Fn, query: string) => {
  const text = [...fn.signatures, fn.does, ...fn.plugin, ...fn.limits, fn.since, groups[fn.group]!.name].join(' ').toLowerCase()
  return query.toLowerCase().split(/\s+/).every((w) => text.includes(w))
}

export function Functions({ q = '' }: { q?: string }) {
  const navigate = useNavigate()
  // the address keeps the words, so a filtered list can be linked; the page is prerendered without them
  const [query, setQuery] = useState('')
  useEffect(() => setQuery(q), [q])
  const type = (words: string) => {
    setQuery(words)
    void navigate({ to: '.', search: (words ? { q: words } : {}) as never, replace: true, resetScroll: false })
  }
  const found = fns.filter((f) => matches(f, query.trim())), used = groups.map((_, i) => i).filter((i) => found.some((f) => f.group === i))
  return (
    <Frame path="/docs/functions" d={0} title="All functions" about={<>Everything a script can do with <code>ctx</code>. Type what you want to do.</>} headings={used.map((i) => ({ id: `group-${i}`, level: 2 as const, html: groups[i]!.name }))}
      head={
        <div className="filter">
          <input type="search" value={query} onChange={(e) => type(e.target.value)} placeholder="score, file, sound" aria-label="Filter the functions" />
          <p role="status">{query.trim() ? `${found.length} of ${fns.length}` : `${fns.length} functions`}</p>
        </div>
      }>
      <div className="index">
        <AnimatePresence initial={false} mode="popLayout">
          {used.map((i) => (
            <m.section key={i} layout="position" exit={{ opacity: 0 }} style={at(depth(i))} aria-labelledby={`group-${i}`}>
              <h2 id={`group-${i}`} tabIndex={-1}>{groups[i]!.name}</h2>
              <ul>
                <AnimatePresence initial={false} mode="popLayout">
                  {found.filter((f) => f.group === i).map((f) => (
                    <m.li key={f.key} layout="position" initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }}>
                      <Link to={f.path} hash={f.id || undefined}>{f.signatures.map((s) => <code key={s}><Hit text={s} query={query} /></code>)}</Link>
                      <p><Hit text={f.does} query={query} />{f.plugin.length > 0 && <small>In a plugin: {f.plugin.map((p) => <code key={p}><Hit text={p.replace(/\(.*/, '')} query={query} /></code>)}</small>}</p>
                      <p className="fact">{f.since && <span>Since Sea {f.since}</span>}{f.limits.map((l) => <span key={l}>{l}</span>)}</p>
                    </m.li>
                  ))}
                </AnimatePresence>
              </ul>
            </m.section>
          ))}
        </AnimatePresence>
        {!found.length && <p className="none">No function matches “{query}”. Try <button type="button" onClick={() => type('goals')}>goals</button> or <button type="button" onClick={() => type('weather')}>weather</button>, or <button type="button" onClick={() => type('')}>show all functions</button>.</p>}
      </div>
    </Frame>
  )
}

function Hit({ text, query }: { text: string; query: string }) {
  const words = query.trim().split(/\s+/).filter(Boolean).map((w) => w.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'))
  if (!words.length) return text
  return text.split(new RegExp(`(${words.join('|')})`, 'gi')).map((part, i) => (i % 2 ? <mark key={i}>{part}</mark> : part))
}
