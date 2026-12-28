import { useRef, type ReactNode } from 'react'
import { useSeen } from '@/lib/use-seen'
import { Animal } from '../animal'

/** One stop on the way down: a tick with its name on the sounding line, a title in the water, and an album page. */
export function Section({ id, name, title, animal, flip, about, children }: { id: string; name: string; title: string; animal?: [string, number]; flip?: boolean; about: ReactNode; children: ReactNode }) {
  // the ball hangs at half height, and the tick is a little below the top of its section
  const stop = useRef<HTMLElement>(null), here = useSeen(stop, '-42% 0px -58%')
  return (
    <section ref={stop} id={id} className={`stop ${flip ? 'flip' : ''}`} aria-labelledby={`${id}-title`}>
      <div className={here ? 'tick here' : 'tick'} aria-hidden="true"><i /><span>{name}</span></div>
      <h2 id={`${id}-title`}>{title}</h2>
      {animal && <Animal name={animal[0]} width={animal[1]} />}
      <div className="about">{about}</div>
      {children}
    </section>
  )
}
