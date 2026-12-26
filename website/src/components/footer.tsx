import { Link } from '@tanstack/react-router'
import { useRef } from 'react'
import { groups, RELEASE } from '@/lib/site'
import { useSeen } from '@/lib/use-seen'
import { Logo } from './logo'
import { Name } from './name'
import { Seabed } from './seabed'

export function Footer({ landing }: { landing: boolean }) {
  const footer = useRef<HTMLElement>(null)
  const seen = useSeen(footer)
  return (
    <>
      {!landing && (
        <div className="sand-edge" aria-hidden="true">
          <img src="/sand-edge.svg" alt="" className="max-sm:hidden" />
          <img src="/sand-edge-small.svg" alt="" className="sm:hidden" />
        </div>
      )}
      <footer ref={footer} className={`site-footer ${seen ? 'awake' : ''}`}>
        <div className="foot">
          <div className="flex flex-col gap-4">
            <Logo />
            <p>Sea is a fan project. It has no ties to Konami and contains no game files.</p>
            <p>
              <a href="https://github.com/pes-modding/sider7" className="underline">sider</a> inspired Sea. All of Sea's code is its own.
            </p>
            <p>
              Sea is under the GPL. Your mods can have <Link to="/docs/$" params={{ _splat: 'credits' }} className="underline">any license</Link>.
            </p>
          </div>
          <nav aria-label="Footer">
            <div>
              <h2>Docs</h2>
              <ul>
                {groups.map((g) => (
                  <li key={g.name}><Link to={g.pages[0]!.path}>{g.name}</Link></li>
                ))}
              </ul>
            </div>
            <div>
              <h2>Project</h2>
              <ul>
                <li><Link to="/benchmark">Benchmark</Link></li>
                <li><Link to="/changelog">Changelog</Link></li>
                <li><a href={RELEASE}>Download</a></li>
                <li><a href="/llms.txt">llms.txt</a></li>
              </ul>
            </div>
          </nav>
        </div>
        <p className="copyright"><Name /></p>
        <Seabed />
      </footer>
    </>
  )
}
