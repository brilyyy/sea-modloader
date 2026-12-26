import { Link } from '@tanstack/react-router'
import { at, depth, groups } from '@/lib/site'
import { Section } from './section'

export function Documents() {
  return (
    <Section id="docs" name="Docs" title="Read the rest" stretch={62} size={35} about={<p>The docs cover the whole script API, the Rust SDK and what we know about the game's exe.</p>}>
      <ul className="documents demo">
        {groups.map((g, i) => (
          <li key={g.name} style={at(depth(i))}>
            <Link to={g.pages[0]!.path}>
              <span className="name">{g.name}</span>
            </Link>
          </li>
        ))}
      </ul>
    </Section>
  )
}
