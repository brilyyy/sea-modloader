import * as m from 'motion/react-m'
import type { KeyboardEvent } from 'react'

/** A row of tabs. The panels belong to the caller; the tab's id is `${id}-${tab}`. */
export function Tabs({ id, tabs, current, pick, panel, ...label }: { id: string; tabs: [string, string][]; current: string; pick: (tab: string) => void; panel: (tab: string) => string; 'aria-label'?: string; 'aria-labelledby'?: string }) {
  const onKey = (e: KeyboardEvent<HTMLDivElement>) => {
    const i = tabs.findIndex(([tab]) => tab === current)
    const to = { ArrowRight: i + 1, ArrowLeft: i - 1, Home: 0, End: tabs.length - 1 }[e.key]
    if (to === undefined) return
    e.preventDefault()
    const at = (to + tabs.length) % tabs.length
    pick(tabs[at]![0])
    ;(e.currentTarget.children[at] as HTMLElement).focus()
  }
  return (
    <m.div layoutScroll className="tabs" role="tablist" {...label} onKeyDown={onKey}>
      {tabs.map(([tab, name]) => (
        <button key={tab} type="button" role="tab" id={`${id}-${tab}`} aria-controls={panel(tab)} aria-selected={tab === current} tabIndex={tab === current ? 0 : -1} className={tab === current ? undefined : 'js-only'} onClick={() => pick(tab)}>
          {name}
          {/* one line that moves to the chosen tab */}
          {tab === current && <m.span layoutId={`${id}-line`} layoutDependency={current} className="line-under" aria-hidden="true" />}
        </button>
      ))}
    </m.div>
  )
}
