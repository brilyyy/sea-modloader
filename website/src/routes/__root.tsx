/// <reference types="vite/client" />
import { createRootRoute, HeadContent, Outlet, Scripts, useRouterState } from '@tanstack/react-router'
import { LazyMotion, MotionConfig } from 'motion/react'
import type { ReactNode } from 'react'
import { Footer } from '@/components/footer'
import { Header } from '@/components/header'
import { NotFound } from '@/components/not-found'
import { Overlays } from '@/components/overlays'
import { ENTER, loadMotion, SPRING } from '@/lib/motion'
import { at, depthOf, SITE, trimSlash } from '@/lib/site'
import styles from '@/styles.css?url'

export const Route = createRootRoute({
  head: ({ matches }) => ({
    meta: [
      { charSet: 'utf-8' },
      { name: 'viewport', content: 'width=device-width, initial-scale=1' },
      { name: 'color-scheme', content: 'dark' },
      // one match alone is the root answering for an unknown address
      { title: matches.length === 1 ? 'There is no page here | Sea' : 'Sea, a mod loader for FL_2027' },
      { name: 'description', content: 'Change files, rules and matches in FL_2027 while the game runs. Write the mods yourself or let your coding agent do it.' },
      { property: 'og:site_name', content: 'Sea' },
      { property: 'og:type', content: 'website' },
      { property: 'og:title', content: 'Sea, a mod loader for FL_2027' },
      { property: 'og:description', content: 'Free and open source. Change kits, faces, weather and more, and write your own mods.' },
      { property: 'og:image', content: `${SITE}/social.png` },
      { property: 'og:image:width', content: '1200' },
      { property: 'og:image:height', content: '630' },
      { property: 'og:image:alt', content: 'Sea. Endless modding possibilities.' },
      { name: 'twitter:card', content: 'summary_large_image' },
    ],
    links: [
      { rel: 'preload', href: '/fonts/anybody.woff2', as: 'font', type: 'font/woff2', crossOrigin: 'anonymous' },
      { rel: 'preload', href: '/fonts/atkinson.woff2', as: 'font', type: 'font/woff2', crossOrigin: 'anonymous' },
      { rel: 'stylesheet', href: styles },
      { rel: 'icon', href: '/logo.svg', type: 'image/svg+xml' },
    ],
  }),
  shellComponent: Document,
  component: Layout,
  notFoundComponent: NotFound,
})

function Document({ children }: { children: ReactNode }) {
  // the depth of the page: colour of the water and width of the letters, and they glide from one to the next
  const d = useRouterState({ select: (s) => depthOf(trimSlash(s.location.pathname)) })
  return (
    <html lang="en" style={at(d)}>
      <head>
        <HeadContent />
        {/* without JavaScript: no buttons that would do nothing, and the header links on every width */}
        <noscript>
          <style>{'.js-only,[data-copy]{display:none!important}.main-nav{display:flex!important;margin-left:auto}.brandless .logo{visibility:visible!important;opacity:1!important}.site-header.landing{position:absolute!important;background:none!important}.demo .value{border:0;background:none;padding:0}.demo .value,.demo .mark{pointer-events:none}.demo .beside>.codes{grid-row:1/span 6}.chart .bar{transform:none!important}.sand-name :is(.tide,.drop){transform:none!important;opacity:1!important}'}</style>
        </noscript>
      </head>
      <body>
        {children}
        <Scripts />
      </body>
    </html>
  )
}

function Layout() {
  const landing = useRouterState({ select: (s) => trimSlash(s.location.pathname) === '/' })
  return (
    <LazyMotion features={loadMotion} strict>
      <MotionConfig reducedMotion="user" transition={{ ...ENTER, layout: SPRING }}>
        <Overlays>
          <a href="#content" className="skip-link">Skip to the content</a>
          <Header />
          <Outlet />
          <Footer landing={landing} />
        </Overlays>
      </MotionConfig>
    </LazyMotion>
  )
}
