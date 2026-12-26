// The search dialog and the menu. Their code is loaded when one is first opened.
import { useRouterState } from '@tanstack/react-router'
import { createContext, lazy, Suspense, use, useEffect, useRef, useState, type ReactNode } from 'react'

const SearchDialog = lazy(() => import('./search-dialog'))
const Menu = lazy(() => import('./menu'))

type Open = 'search' | 'menu' | null
const Context = createContext({ openSearch: () => {}, openMenu: () => {} })
export const useOverlays = () => use(Context)

export function Overlays({ children }: { children: ReactNode }) {
  const [open, setOpen] = useState<Open>(null)
  const [used, setUsed] = useState<Set<Open>>(new Set())
  // the dialogs have no Radix trigger, so we remember where the focus has to go back to
  const opener = useRef<HTMLElement>(null)
  const restoreFocus = (event: Event) => {
    event.preventDefault()
    opener.current?.focus()
  }
  const show = (which: Open) => {
    if (!document.activeElement?.closest('[role=dialog]')) opener.current = document.activeElement as HTMLElement
    setUsed((u) => new Set(u).add(which))
    setOpen(which)
  }
  const href = useRouterState({ select: (s) => s.location.href })
  useEffect(() => setOpen(null), [href])
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key.toLowerCase() !== 'k' || !(e.metaKey || e.ctrlKey)) return
      e.preventDefault()
      show('search')
    }
    addEventListener('keydown', onKey)
    return () => removeEventListener('keydown', onKey)
  }, [])

  return (
    <Context value={{ openSearch: () => show('search'), openMenu: () => show('menu') }}>
      {children}
      <Suspense>
        {used.has('search') && <SearchDialog open={open === 'search'} close={() => setOpen(null)} restoreFocus={restoreFocus} />}
        {used.has('menu') && <Menu open={open === 'menu'} close={() => setOpen(null)} restoreFocus={restoreFocus} />}
      </Suspense>
    </Context>
  )
}
