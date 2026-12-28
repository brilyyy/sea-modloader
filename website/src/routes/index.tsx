import { createFileRoute } from '@tanstack/react-router'
import { useRef, useState, type CSSProperties } from 'react'
import { DepthWater } from '@/components/landing/depth-water'
import { DemoSection } from '@/components/landing/demo-section'
import { Documents } from '@/components/landing/documents'
import { Floor } from '@/components/landing/floor'
import { Hero } from '@/components/landing/hero'
import { Install } from '@/components/landing/install'
import { Make } from '@/components/landing/make'
import { useProse } from '@/lib/prose'
import { useScene } from '@/sea/use-scene'

export const Route = createFileRoute('/')({ component: Landing })

function Landing() {
  const landing = useRef<HTMLElement>(null)
  const [paused, setPaused] = useState(false)
  useScene(landing, paused)
  const prose = useProse()
  return (
    <main id="content" tabIndex={-1} ref={landing} className={`landing ${paused ? 'paused' : ''}`} {...prose}>
      <div className="depth" />
      <div className="sky" />
      <Hero paused={paused} togglePause={() => setPaused(!paused)} />
      <div className="line" aria-hidden="true">
        <i />
        <span className="puff">{[-2, -1, 0, 1, 2].map((n) => <b key={n} style={{ '--n': n } as CSSProperties} />)}</span>
        <img className="diver" src="/ball.svg" alt="" />
      </div>
      <Make paused={paused} />
      {['files', 'rules', 'events', 'limits', 'plugins'].map((id) => <DemoSection key={id} id={id} paused={paused} />)}
      <DemoSection id="benchmark" paused={paused} />
      <Install />
      <Documents />
      <Floor paused={paused} />
      <DepthWater paused={paused} />
    </main>
  )
}
