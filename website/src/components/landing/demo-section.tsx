import type { ComponentProps } from 'react'
import landing from 'virtual:landing'
import { Demo } from './demo'
import { Section } from './section'

const PAGES: Record<string, Pick<ComponentProps<typeof Section>, 'name' | 'animal' | 'flip'>> = {
  files: { name: 'Files', animal: ['fish-small', 170] },
  rules: { name: 'Scripts', animal: ['coral-branch', 110], flip: true },
  events: { name: 'Events', animal: ['fish-school', 180] },
  limits: { name: 'Limits', animal: ['urchin', 120], flip: true },
  plugins: { name: 'Plugins', animal: ['jellyfish', 104] },
  benchmark: { name: 'Benchmark', animal: ['conch', 160], flip: true },
}

/** The page of one demo: its words on one side, the demo on the other. */
export function DemoSection({ id, paused }: { id: string; paused: boolean }) {
  const data = landing.demos.find((d) => d.id === id)!
  const [label, href] = data.link
  return (
    <Section id={id} title={data.title} {...PAGES[id]!} about={<><p dangerouslySetInnerHTML={{ __html: data.text }} /><a href={href}>{label}</a></>}>
      <Demo data={data} paused={paused} />
    </Section>
  )
}
