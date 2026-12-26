import type { ReactNode } from 'react'

/** One stop on the way down: a tick with its name on the sounding line, the words in a narrow column, the rest in a wide one. */
export function Section({ id, name, title, stretch, size, about, children }: { id: string; name: string; title: string; stretch: number; size: number; about: ReactNode; children: ReactNode }) {
  return (
    <section id={id} className="stop" aria-labelledby={`${id}-title`}>
      <div className="tick" aria-hidden="true"><i /><span>{name}</span></div>
      <div className="about">
        <h2 id={`${id}-title`} style={{ fontStretch: `${stretch}%`, fontSize: size }}>{title}</h2>
        {about}
      </div>
      {children}
    </section>
  )
}
