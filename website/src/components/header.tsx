import { Link } from '@tanstack/react-router'
import { useEffect, useState } from 'react'
import { RELEASE } from '@/lib/site'
import { Icon } from './icon'
import { Logo } from './logo'
import { useOverlays } from './overlays'

export function Header() {
  const { openSearch, openMenu } = useOverlays()
  const [shortcut, setShortcut] = useState('Ctrl K')
  useEffect(() => {
    if (/Mac|iPhone|iPad/.test(navigator.userAgent)) setShortcut('⌘K')
  }, [])
  return (
    <header className="site-header">
      <Logo />
      <nav aria-label="Main" className="main-nav">
        <Link to="/docs/$" params={{ _splat: '' }} className="header-link">Docs</Link>
        <Link to="/benchmark" className="header-link">Benchmark</Link>
        <Link to="/changelog" className="header-link max-xl:hidden">Changelog</Link>
        <Link to="/" hash="make" className="header-link max-lg:hidden">Build a mod</Link>
        <a href={RELEASE} className="header-link max-lg:hidden">Download</a>
      </nav>
      <button type="button" className="search-field js-only" onClick={openSearch} aria-keyshortcuts="Control+K Meta+K">
        <Icon name="search" />
        <span>Search the docs</span>
        <kbd>{shortcut}</kbd>
      </button>
      <div className="ml-auto flex lg:hidden">
        <button type="button" className="icon-button js-only" onClick={openSearch} aria-label="Search the docs"><Icon name="search" /></button>
        <button type="button" className="icon-button js-only" onClick={openMenu} aria-label="Open the menu"><Icon name="menu" /></button>
      </div>
    </header>
  )
}
