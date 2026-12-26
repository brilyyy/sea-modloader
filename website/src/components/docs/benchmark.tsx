import { animate, useInView } from 'motion/react'
import * as m from 'motion/react-m'
import { useEffect, useRef, useState } from 'react'
import { SPRING, still } from '@/lib/motion'
import type { Page } from '@/lib/pages'
import { useProse } from '@/lib/prose'
import { benchmark } from '@/lib/site'
import { Turn } from './turn'
import { Water } from './water'

// the columns of the Results table in BENCHMARK.md are the rows of each chart
const NAMES = ['No loader', 'sider, files', 'Sea, files', 'sider, modules', 'Sea, modules']
const CHARTS = [
  { id: 'load', title: 'Loading a match: Sea is faster', unit: 'Kick Off to the pitch, seconds. Less is better.', max: 28, short: 's' },
  { id: 'fps', title: 'Frame rate: no difference', unit: 'Frames per second in open play. More is better.', max: 124, short: 'fps' },
  { id: 'cpu', title: 'CPU: sider uses less', unit: 'CPU in play, % of one core. Less is better.', max: 366, short: '%' },
  { id: 'start', title: 'Starting the game: no practical difference', unit: 'Start to the ENTER screen, seconds. Less is better.', max: 42, short: 's' },
] as const
const kind = (n: string) => (n.startsWith('Sea') ? 'sea' : n.startsWith('sider') ? 'sider' : 'none')

export function Benchmark({ page }: { page: Page }) {
  const prose = useProse()
  return (
    <main id="content" tabIndex={-1} className="bench" {...prose}>
      <Water d={0.5} />
      <Turn path="/benchmark">
        <div className="page-head"><h1 tabIndex={-1}>Sea and sider {benchmark.sider} in the same match</h1><p className="lead">Same mods, same match, same computer. Choose a bar to see its three runs.</p></div>
        <div className="prose" dangerouslySetInnerHTML={{ __html: page.html }} />
        <ul className="key"><li><i className="bar sea" />Sea {benchmark.sea}</li><li><i className="bar sider" />sider {benchmark.sider}</li><li><i className="bar none" />No loader</li></ul>
        <div className="four">{CHARTS.map((c) => <Chart key={c.id} chart={c} />)}</div>
        <div className="prose" dangerouslySetInnerHTML={{ __html: page.after! }} />
      </Turn>
    </main>
  )
}

/** Counts up to the measured number; the text in the HTML is that number from the start. */
function Count({ to, run }: { to: number; run: boolean }) {
  const el = useRef<HTMLElement>(null)
  useEffect(() => {
    const number = el.current! // the ref is empty by the time the page goes away
    if (!run || still()) return
    const places = String(to).split('.')[1]?.length ?? 0
    const count = animate(0, to, { duration: 0.9, ease: 'easeOut', onUpdate: (v) => (number.textContent = v.toFixed(places)), onComplete: () => (number.textContent = String(to)) })
    return () => { count.stop(); number.textContent = String(to) }
  }, [to, run])
  return <b ref={el}>{to}</b>
}

function Chart({ chart: { id, title, unit, max, short } }: { chart: (typeof CHARTS)[number] }) {
  const runs = benchmark[id], [on, setOn] = useState<number>()
  const figure = useRef<HTMLElement>(null), seen = useInView(figure, { once: true, amount: 0.4 })
  const x = (v: number) => `${(v / max) * 100}%`, picked = on === undefined ? undefined : runs[on]!
  return (
    <figure ref={figure} className={`chart ${seen ? 'seen' : ''}`} onPointerLeave={() => setOn(undefined)}>
      <figcaption><h2>{title}</h2><p>{unit}</p></figcaption>
      <div className="plot">
        {runs.map((r, i) => {
          const all = [r.low, r.median, r.high], choose = () => setOn(i)
          return ( // a real button: hover, focus and tap all do the same
            <button key={i} type="button" className={`run ${on === i ? 'on' : ''} ${picked && on !== i ? 'dim' : ''}`} onPointerEnter={choose} onFocus={choose} onBlur={() => setOn(undefined)} onClick={choose} aria-label={`${NAMES[i]}: ${r.median} ${short}. Runs: ${all.join(', ')}`}>
              <span>{NAMES[i]}</span>
              <span className="track"><i className={`bar ${kind(NAMES[i]!)}`} style={{ width: x(r.median) }} />{all.map((v, n) => <i key={n} className="tick-run" style={{ left: x(v) }} />)}</span>
              <Count to={r.median} run={seen} />
            </button>
          )
        })}
        {/* the chosen median as a line through all bars, to compare them */}
        {picked && <span className="rule-box" aria-hidden="true"><m.span className="rule" initial={false} animate={{ left: x(picked.median) }} transition={SPRING} /></span>}
      </div>
      <p className="values" aria-hidden="true">{picked ? <><b>{NAMES[on!]}</b>Runs: {picked.low}, {picked.median} and {picked.high} {short}</> : 'The bar is the median. The lines are the three runs.'}</p>
    </figure>
  )
}
