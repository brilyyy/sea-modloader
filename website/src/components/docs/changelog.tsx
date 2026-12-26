import type { Page } from '@/lib/pages'
import { useProse } from '@/lib/prose'
import { at } from '@/lib/site'
import { Turn } from './turn'
import { Water } from './water'

const day = new Intl.DateTimeFormat('en-GB', { day: 'numeric', month: 'long', year: 'numeric', timeZone: 'UTC' })

/** The newest version is at the surface, and the older ones lie deeper. The water gets darker on the way down, see docs.css. */
export function Changelog({ page }: { page: Page }) {
  const prose = useProse(), releases = page.releases!
  return (
    <main id="content" tabIndex={-1} className="bench log" {...prose}>
      <Water d={0} />
      <Turn path="/changelog">
        <div className="page-head"><h1 tabIndex={-1}>What changed in Sea</h1><p className="lead">The newest version is at the surface. Dive for the older ones. All of them are previews.</p></div>
        <div className="releases">
          <span className="rope" aria-hidden="true"><img src="/ball.svg" alt="" width="28" height="28" /></span>
          {releases.map((r, i) => (
            <section key={r.version} id={`v${r.version}`} aria-labelledby={`h${r.version}`} style={at(i / (releases.length - 1))}>
              <div className="number"><h2 id={`h${r.version}`}><a href={`#v${r.version}`}>{r.version}</a></h2><time dateTime={r.date}>{day.format(new Date(r.date))}</time></div>
              <div className="prose" dangerouslySetInnerHTML={{ __html: r.html }} />
            </section>
          ))}
        </div>
      </Turn>
    </main>
  )
}
