import landing from 'virtual:landing'
import { Demo } from './demo'
import { Section } from './section'

/** The stop of one demo: its words on the left, the demo on the right. */
export function DemoSection({ id, paused }: { id: string; paused: boolean }) {
  const data = landing.demos.find((d) => d.id === id)!
  const [label, href] = data.link
  return (
    <Section
      id={id}
      name={data.stop}
      title={data.title}
      stretch={data.stretch}
      size={data.size}
      about={
        <>
          <p dangerouslySetInnerHTML={{ __html: data.text }} />
          <a href={href}>{label}</a>
        </>
      }
    >
      <Demo data={data} paused={paused} />
    </Section>
  )
}

