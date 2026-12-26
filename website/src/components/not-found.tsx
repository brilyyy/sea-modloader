import { Link, useRouter, useRouterState } from '@tanstack/react-router'
import { useEffect, useState } from 'react'
import { near } from '@/lib/near'
import { trimSlash } from '@/lib/site'
import { useOverlays } from './overlays'
import { Button } from './ui/button'

export function NotFound() {
  const { openSearch } = useOverlays()
  // the address is only known in the browser: 404.html is one file for all of them
  const path = useRouterState({ select: (s) => trimSlash(s.location.pathname) })
  const [asked, setAsked] = useState('')
  const router = useRouter()
  useEffect(() => {
    // a plugin page that is gone
    if (path.startsWith('/docs/plugins/')) void router.navigate({ to: '/docs/$', params: { _splat: 'plugins' }, replace: true })
    setAsked(path)
  }, [path, router])
  const found = asked ? near(asked) : []
  return (
    <main id="content" tabIndex={-1} className="sea-page lost">
      <div className="depth" />
      <div className="sky" />
      <div className="hero">
        <picture>
          <source media="(max-width:640px)" srcSet="/sea-still-small.webp" width="1170" height="1500" />
          <img className="photo" src="/sea-still-wide.webp" width="5120" height="1240" alt="" />
        </picture>
        <img className="far-ball" src="/ball.svg" alt="" />
        <h1>There <br className="br-small" />is no <br className="br-small" />page here</h1>
        <p className="lead">
          {found.length ? <>Nothing at <code>{asked}</code>. Did you mean one of these?</> : 'The address may be mistyped, or the page has a new name. Search finds every heading of the docs.'}
        </p>
        {found.length > 0 && <ul className="near">{found.map((p) => <li key={p.path}><Link to={p.path}>{p.name}</Link> {p.about}</li>)}</ul>}
        <div className="actions">
          <Button className="js-only" onClick={openSearch}>Search the docs</Button>
          <Button asChild variant="secondary"><Link to="/docs/$" params={{ _splat: '' }}>Docs home</Link></Button>
        </div>
      </div>
    </main>
  )
}
