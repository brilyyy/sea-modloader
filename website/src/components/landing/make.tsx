import { Link } from '@tanstack/react-router'
import { useState } from 'react'
import landing from 'virtual:landing'
import { Demo } from './demo'
import { useFade } from '@/lib/use-fade'
import { Section } from './section'
import { Tabs } from './tabs'

const TABS: [string, string][] = [['agent', 'With an agent'], ['luau', 'Luau script'], ['rust', 'Rust plugin'], ['use', 'What you can use']]

// each item is in docs/SCRIPTING.md or docs/PLUGINS.md; true: only for plugins
const USE: [string, boolean?][] = [['Teams, stadium, tournament and kits of the match'], ['Goals and the clock'], ["Files from the game's CPKs"], ['Text and pictures on the screen'], ['Keys, sounds and timers'], ['Values that survive a restart'], ['Weather, stadium, camera and other match settings'], ['Messages between mods'], ['Game memory and function hooks', true]]

export function Make({ paused }: { paused: boolean }) {
  const [tab, setTab] = useState('agent')
  const agent = landing.demos.find((d) => d.id === 'agent')!
  const panels = useFade<HTMLDivElement>(tab)
  const panel = (id: string) => ({ role: 'tabpanel', id: `make-${id}-panel`, 'aria-labelledby': `make-${id}`, hidden: tab !== id })
  return (
    <Section
      id="make"
      name="Build"
      title="Tell your agent what you want"
      stretch={77}
      size={30}
      about={
        <>
          <p>Every Sea mod is a folder of plain files, and Sea ships with a guide your coding agent can read. Save a script and the running game picks it up in <b>about two seconds</b>.</p>
          <Link to="/docs/$" params={{ _splat: 'scripting' }}>Scripting guide</Link>
        </>
      }
    >
      <div className="demo">
        <Tabs id="make" tabs={TABS} current={tab} pick={setTab} panel={(id) => `make-${id}-panel`} aria-labelledby="make-title" />
        <div ref={panels}>
          <div {...panel('agent')}>
            <div className="codes prompt" dangerouslySetInnerHTML={{ __html: landing.prompt }} />
            <Demo data={agent} paused={paused} above={<p className="say-once">These are drawings you can play with. The game itself looks better.</p>} />
            <p className="note-below">A new mod needs one restart of the game. Your agent reads the log, but only you can see the screen.</p>
          </div>
          <div {...panel('luau')}>
            <div className="codes" dangerouslySetInnerHTML={{ __html: landing.luau }} />
            <p className="note-below">Your editor can complete and check <code>ctx</code> with <code>sea/sea.d.luau</code>.</p>
          </div>
          <div {...panel('rust')}>
            <div className="warn">
              <span className="mark-x" aria-hidden="true" />
              <p>A plugin has <b>full access to your computer</b>. Sea can't sandbox it.</p>
            </div>
            <div className="codes" dangerouslySetInnerHTML={{ __html: landing.rust + landing.cargo }} />
          </div>
          <div {...panel('use')}>
            <ul className="uses">
              {USE.map(([item, only]) => <li key={item}>{item} {only && <span className="badge">plugins only</span>}</li>)}
            </ul>
          </div>
        </div>
      </div>
    </Section>
  )
}
