import { Link, useRouterState } from '@tanstack/react-router'
import { RELEASE, trimSlash } from '@/lib/site'
import { Icon } from './icon'
import { Logo } from './logo'
import { Pages } from './docs/menu-pages'
import { Dialog, DialogClose, DialogContent } from './ui/dialog'

export default function Menu({ open, close, restoreFocus }: { open: boolean; close: () => void; restoreFocus: (e: Event) => void }) {
  const path = useRouterState({ select: (s) => trimSlash(s.location.pathname) })
  return (
    <Dialog open={open} onOpenChange={(o) => !o && close()}>
      <DialogContent open={open} enter={{ x: 24 }} title="Menu" className="menu" onCloseAutoFocus={restoreFocus}>
        <div className="flex h-16 shrink-0 items-center justify-between px-5">
          <Logo />
          <DialogClose className="icon-button" aria-label="Close"><Icon name="close" /></DialogClose>
        </div>
        <Link to="/benchmark" className="header-link min-h-14 px-12" onClick={close}>Benchmark</Link>
        <Link to="/changelog" className="header-link min-h-14 px-12" onClick={close}>Changelog</Link>
        <Link to="/" hash="make" className="header-link min-h-14 px-12" onClick={close}>Build a mod</Link>
        <a href={RELEASE} className="header-link min-h-14 px-12">Download</a>
        <div className="px-9 pb-10"><Pages path={path} onPick={close} /></div>
      </DialogContent>
    </Dialog>
  )
}
