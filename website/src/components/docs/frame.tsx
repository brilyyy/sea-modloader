// What every page of the docs shares: the water at the top, the menu on the left, the headings on the right.
import * as m from 'motion/react-m'
import { useEffect, useRef, type ReactNode } from 'react'
import { useProse } from '@/lib/prose'
import { useReading } from '@/lib/reading'
import type { Heading } from '../../../content/split.ts'
import { Pages } from './menu-pages'
import { Turn } from './turn'
import { Water } from './water'

const Html = ({ html }: { html: string }) => <span dangerouslySetInnerHTML={{ __html: html }} />

type Props = { path: string; d: number; group?: string; title: string; about: ReactNode; head?: ReactNode; headings: Heading[]; children: ReactNode }

/** Shell of a page. `head` lies on the water; the text begins where the water has gone. */
export function Frame({ path, d, group, title, about, head, headings, children }: Props) {
  const reading = useReading(headings.map((h) => h.id), path)
  const bar = useRef<HTMLDetailsElement>(null), sheet = useRef<HTMLDialogElement>(null)
  const prose = useProse()
  const shut = () => bar.current?.removeAttribute('open')
  useEffect(() => { sheet.current?.close(); shut() }, [path])
  const here = headings.find((h) => h.id === reading.current) ?? headings[0]
  const section = here && (here.within ?? headings.indexOf(here)) // small headings are listed only while you read in their section
  const list = (
    <ol>
      {headings.map((h) => (
        <li key={h.id} data-id={h.id} data-level={h.level} hidden={h.within !== undefined && h.within !== section}><a href={`#${h.id}`} aria-current={here === h ? 'location' : undefined} onClick={shut}><Html html={h.html} /></a></li>
      ))}
    </ol>
  )
  return (
    <div className="docs2">
      <Water d={d} />
      <div className="side"><Pages path={path} /></div>
      <div className="reading-bar">
        <button type="button" className="all-pages js-only" onClick={() => sheet.current?.showModal()}>Pages</button>
        <details ref={bar} onKeyDown={(e) => e.key === 'Escape' && shut()}>
          <summary aria-label={`On this page: ${here ? here.html.replace(/<[^>]+>/g, '') : title}`}><span className="now">{here ? <Html html={here.html} /> : title}</span><span className="turn" aria-hidden="true" /></summary>
          <nav aria-label="On this page">{headings.length ? list : <p>This page has no parts.</p>}</nav>
        </details>
        <span className="way" aria-hidden="true"><m.img src="/ball.svg" alt="" width="12" height="12" style={{ left: reading.along }} /></span>
      </div>
      <dialog ref={sheet} className="sheet" aria-label="Pages" onClick={(e) => e.target === sheet.current && sheet.current.close()}>
        <button type="button" className="shut" onClick={() => sheet.current?.close()}>Close</button>
        <Pages path={path} onPick={() => sheet.current?.close()} />
      </dialog>
      <main id="content" tabIndex={-1} {...prose}>
        <Turn key={path} path={path}>
          <div className="page-head">
            {group && <p className="in-group">{group}</p>}
            <h1 tabIndex={-1}>{title}</h1>
            <p className="lead">{about}</p>
            {head}
          </div>
          {children}
        </Turn>
      </main>
      <div className="toc">
        {headings.length > 0 && (
          <nav key={path} aria-label="On this page" ref={reading.list}>
            <span className="rail" aria-hidden="true"><m.i style={{ height: reading.y }} /><m.img src="/ball.svg" alt="" width="16" height="16" style={{ y: reading.y }} /></span>
            {list}
          </nav>
        )}
      </div>
    </div>
  )
}
