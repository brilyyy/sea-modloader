import { Link } from '@tanstack/react-router'
import * as m from 'motion/react-m'
import { useState } from 'react'
import home from 'virtual:home'
import { SPRING } from '@/lib/motion'
import { useProse } from '@/lib/prose'
import { at, depth, functionCount, groups } from '@/lib/site'
import { Demo } from '../landing/demo'
import { Testers } from '../testers'
import { Turn } from './turn'
import { Water } from './water'

export function Home() {
  const [on, setOn] = useState(0), task = home.tasks[on]!
  const prose = useProse()
  return (
    <main id="content" tabIndex={-1} className="home" {...prose}>
      <Water d={0} />
      <Turn path="/docs">
        <div className="tasks-top"><Testers /></div>
        <section className="tasks" aria-labelledby="tasks">
          <h1 id="tasks" tabIndex={-1}>What do you want to do?</h1>
          <p className="new-here">New here? <a href="/docs/install">Install Sea</a> first.</p>
          <ul>
            {home.tasks.map((t, i) => (
              <li key={t.name} className={i ? undefined : 'first'}>
                <Link to={t.to} onPointerEnter={(e) => e.pointerType === 'mouse' && setOn(i)} onFocus={() => setOn(i)}>
                  {on === i && <m.img layoutId="task" layoutDependency={on} transition={SPRING} src="/ball.svg" alt="" width="20" height="20" />}
                  <b>{t.name}</b><code>{t.code}</code>
                </Link>
              </li>
            ))}
          </ul>
          <div className="shows" aria-hidden="true" inert>
            <Demo key={task.name} data={task.demo} steps={task.steps} picture />
            <m.p key={on} initial={{ opacity: 0 }} animate={{ opacity: 1 }}>{task.says}</m.p>
            {on === 0 && <figure className="code"><figcaption>Say this to your agent</figcaption><pre>{home.prompt}</pre></figure>}
          </div>
        </section>
        <section className="down" aria-labelledby="all">
          <h2 id="all">All pages</h2>
          <p>Looking for one function? <a href="/docs/functions">Filter all {functionCount} of them</a>.</p>
          <ol>
            {groups.map((g, i) => (
              <li key={g.name} style={at(depth(i))}>
                <h3>{g.name}</h3>
                <ul>{g.pages.map((p) => <li key={p.path}><Link to={p.path}>{p.name}</Link></li>)}</ul>
              </li>
            ))}
          </ol>
        </section>
      </Turn>
    </main>
  )
}
