import { Link } from '@tanstack/react-router'
import { useEffect, useRef, useState } from 'react'
import { linkExamples } from '@/lib/examples'
import type { Page } from '@/lib/pages'
import { at, depth, groups, pages } from '@/lib/site'
import type { Fn } from '../../../content/split.ts'
import { Demo } from '../landing/demo'
import { Frame } from './frame'

export function DocPage({ page }: { page: Page }) {
  const text = useRef<HTMLDivElement>(null), i = pages.findIndex((p) => p.path === page.path)
  useEffect(() => linkExamples(text.current!), [page])
  const cut = page.demo ? page.html.indexOf('</p>') + 4 : 0 // the demo stands after the first paragraph
  const top = page.entries.filter((e) => !e.id), next = pages[i + 1], before = pages[i - 1]
  return (
    <Frame path={page.path} d={depth(page.group)} group={groups[page.group]!.name} title={page.title} about={page.about} headings={page.headings}
      head={<><Copy page={page} />{top.length > 0 && <div className={`entries ${top.length > 1 ? 'several' : ''}`}>{top.map((e) => <Entry key={e.key} fn={e} says={top.length > 1} />)}</div>}</>}>
      <div ref={text} key={page.path} className="prose text">
        {cut > 0 && <div dangerouslySetInnerHTML={{ __html: page.html.slice(0, cut) }} />}
        {page.demo && <div className="in-page" data-demo={page.demo.id}><Demo data={page.demo} /></div>}
        <div dangerouslySetInnerHTML={{ __html: withFacts(page.html.slice(cut), page.entries) }} />
      </div>
      <nav aria-label="Before and after" className="onward">
        {before ? <Link to={before.path} className="back"><small>Before</small>{before.name}</Link> : <span />}
        {next && (
          <Link to={next.path} className="next" style={at(depth(next.group))}>
            <small>{next.group === page.group ? 'Next' : `Next, one level deeper: ${groups[next.group]!.name}`}</small><b>{next.name}</b><span>{next.about}</span>
          </Link>
        )}
      </nav>
    </Frame>
  )
}

const esc = (s: string) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;')
const facts = (e: Fn) => {
  const rows = [['Since', e.since && `Sea ${e.since}`], ['Limits', e.limits.join('. ')], ['In a plugin', e.plugin.map((p) => `<code>${esc(p)}</code>`).join('<br>')]].filter(([, v]) => v)
  return rows.length ? `<dl class="facts">${rows.map(([k, v]) => `<div><dt>${k}</dt><dd>${v}</dd></div>`).join('')}</dl>` : ''
}
/** Below a heading that is a call come its facts. */
const withFacts = (html: string, entries: Fn[]) => entries.reduce((out, e) => (e.id ? out.replace(new RegExp(`(<h([23]) id="${e.id}")(.*?</h\\2>)`), (_, open, _n, rest) => `${open} class="call"${rest}${facts(e)}`) : out), html)

function Entry({ fn, says }: { fn: Fn; says: boolean }) {
  return (
    <div className="entry">
      {fn.signatures.map((s) => <p key={s} className="signature"><code>{s}</code></p>)}
      {says && <p>{fn.does}</p>}
      <div dangerouslySetInnerHTML={{ __html: facts(fn) }} />
    </div>
  )
}

function Copy({ page }: { page: Page }) {
  const [done, setDone] = useState('')
  const markdown = `# ${page.title}\n\n${page.markdown.replace(/^##? .*\n+/, '')}`
  const prompt = `Read sea/AGENTS.md first. Then use this page of the Sea docs:\n\n${markdown}\n\nMake a mod that `
  const copy = async (what: string, text: string) => {
    try { await navigator.clipboard.writeText(text); setDone(what) } catch { setDone('blocked') }
    setTimeout(() => setDone(''), 2500)
  }
  return (
    <p className="copy-page js-only" aria-live="polite">
      <button type="button" onClick={() => copy('agent', prompt)}>{done === 'agent' ? 'Copied. Paste it and say what you want' : 'Copy for your agent'}</button>
      <button type="button" onClick={() => copy('markdown', markdown)}>{done === 'markdown' ? 'Copied' : 'Copy as Markdown'}</button>
      {done === 'blocked' && <span>Your browser did not allow it.</span>}
    </p>
  )
}

