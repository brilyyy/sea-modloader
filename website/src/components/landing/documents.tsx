import { Link } from '@tanstack/react-router'
import { groups } from '@/lib/site'
import { Section } from './section'

export function Documents() {
  return (
    <Section id="docs" name="Docs" title="Read the rest" flip animal={['coral-brain', 150]} about={<p>The docs cover the whole script API, the Rust SDK and what we know about the game's exe.</p>}>
      <ul className="documents demo">
        {groups.map((g) => (
          <li key={g.name}>
            <Link to={g.pages[0]!.path}>
              <span className="name">{g.name}</span>
              <span className="inside">{g.pages.map((p) => p.name).join(', ')}</span>
            </Link>
          </li>
        ))}
      </ul>
    </Section>
  )
}
