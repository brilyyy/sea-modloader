import * as m from 'motion/react-m'
import { useEffect, useState, type ReactNode } from 'react'
import { arrived, comes, ENTER } from '@/lib/motion'
import { at, depthOf } from '@/lib/site'

/** The text of one page: the first is simply there, one you go to comes up out of the water. Give it the path as key.
    It has its depth from the start: letters that change their width on the way would move all lines. */
export function Turn({ path, children }: { path: string; children: ReactNode }) {
  const [moved] = useState(() => comes(path))
  useEffect(() => {
    if (moved) document.querySelector<HTMLElement>('#content h1')?.focus({ preventScroll: true })
    arrived(path)
  }, [path, moved])
  return <m.div className="turning" style={at(depthOf(path))} initial={moved && { opacity: 0, y: 12 }} animate={{ opacity: 1, y: 0 }} transition={ENTER}>{children}</m.div>
}
