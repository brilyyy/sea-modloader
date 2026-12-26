// The menu of the docs: two pages that are always there, and the groups, which open and close.
import { Link } from '@tanstack/react-router'
import { useEffect, useRef, useState, type MouseEvent, type ReactNode } from 'react'
import { animate, GROUP, motionReady, still } from '@/lib/motion'
import { at, depth, groups, pageAt } from '@/lib/site'

// which groups stand open, for when a page of another kind makes the menu anew
const opened = new Map<string, boolean>()

export function Pages({ path, onPick }: { path: string; onPick?: () => void }) {
  const current = pageAt(path)
  const link = (to: string, name: string) => (
    <Link to={to} className="page-link" aria-current={to === path ? 'page' : undefined} activeOptions={{ exact: true, includeHash: false }} onClick={onPick}>
      {name}
    </Link>
  )
  return (
    <nav aria-label="Pages" className="pages">
      <ul className="pinned"><li>{link('/docs', 'Docs home')}</li><li>{link('/docs/functions', 'All functions')}</li></ul>
      {groups.map((g, i) => (
        <Group key={g.name} name={g.name} d={depth(i)} current={current ? current.group === i : i === 0 && !opened.size}>
          {g.pages.map((p) => <li key={p.path}>{link(p.path, p.name)}</li>)}
        </Group>
      ))}
    </nav>
  )
}

/** The group you are in opens by itself; the others stay as you left them. */
function Group({ name, d, current, children }: { name: string; d: number; current: boolean; children: ReactNode }) {
  const details = useRef<HTMLDetailsElement>(null), [first] = useState(() => opened.get(name) ?? current)
  const move = (open: boolean) => {
    const el = details.current!, list = el.querySelector('ul')!
    el.dataset.open = String(open)
    opened.set(name, open)
    if (!motionReady || still()) { el.open = open; return }
    const from = el.open ? list.offsetHeight : 0
    el.open = true
    list.style.overflow = 'hidden'
    void animate(list, { height: [`${from}px`, `${open ? list.scrollHeight : 0}px`] }, GROUP).then(() => {
      if (el.dataset.open !== String(open)) return
      el.open = open
      list.style.height = list.style.overflow = ''
    })
  }
  useEffect(() => {
    if (!current) return
    if (details.current!.open) opened.set(name, true)
    else move(true)
  }, [current])
  const toggle = (e: MouseEvent) => {
    e.preventDefault()
    const el = details.current!
    move(!(el.dataset.open ? el.dataset.open === 'true' : el.open))
  }
  return (
    <details ref={details} open={first} style={at(d)}>
      <summary onClick={toggle}><span className="group">{name}</span></summary>
      <ul>{children}</ul>
    </details>
  )
}
