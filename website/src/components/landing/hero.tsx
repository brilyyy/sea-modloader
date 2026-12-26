import { useScroll, useTransform, useReducedMotion } from 'motion/react'
import * as m from 'motion/react-m'
import { useEffect, useRef } from 'react'
import { handover } from '@/lib/handover'
import { RELEASE, version } from '@/lib/site'
import { Icon } from '../icon'
import { Testers } from '../testers'
import { Button } from '../ui/button'

export function Hero({ paused, togglePause }: { paused: boolean; togglePause: () => void }) {
  // on the way up the brand moves over to the header's logo, which takes its place
  const way = useRef<ReturnType<typeof handover>>(undefined)
  const still = useReducedMotion()
  const { scrollY } = useScroll()
  const gone = () => (way.current && !still ? Math.min(1, Math.max(0, scrollY.get() / way.current.end)) : 0)
  const x = useTransform(scrollY, () => gone() * (way.current?.x ?? 0))
  const scale = useTransform(scrollY, () => 1 + gone() * ((way.current?.scale ?? 1) - 1))
  const opacity = useTransform(scrollY, () => 1 - Math.min(1, gone() * 2))
  useEffect(() => {
    const measure = () => { way.current = handover() }
    measure()
    void document.fonts.ready.then(measure)
    addEventListener('resize', measure)
    return () => removeEventListener('resize', measure)
  }, [])
  return (
    <div className="hero">
      <picture>
        <source media="(max-width:640px)" srcSet="/hero-still-small.webp" width="1170" height="1302" />
        <img className="photo" src="/hero-still-wide.webp" width="5120" height="1072" alt="" fetchPriority="high" />
      </picture>
      <div className="water" aria-hidden="true" />
      <div className="masthead">
        <m.p className="brand" style={{ x, scale, originX: 0 }}>
          <img src="/logo.svg" width="72" height="72" alt="" />
          <span className="word">Sea</span>
          <m.span className="release" style={{ opacity }}>{version} preview</m.span>
        </m.p>
        <h1>Endless <br className="br-small" />modding <br />possibilities</h1>
      </div>
      <div className="intro">
        <p>A mod loader and mod engine for FL_2027. Write your own mods, or let your agent write them.</p>
        <div className="actions">
          <Button asChild><a href={RELEASE}>Download</a></Button>
          <Button asChild variant="ghost"><a href="#make" onClick={() => document.getElementById('make-agent')?.click()}>Build with an agent</a></Button>
        </div>
        <Testers />
      </div>
      <button type="button" className="icon-button pause js-only" onClick={togglePause} aria-label={paused ? 'Resume the animation' : 'Pause the animation'}>
        <Icon name={paused ? 'play' : 'pause'} />
      </button>
    </div>
  )
}
