// One demo: the words come from view(state) as React elements, the picture is drawn on a canvas that React never touches.
// The demo's code is loaded when it is less than a screen away. It is drawn while it can be seen and nothing is paused.
import * as m from 'motion/react-m'
import { useEffect, useLayoutEffect, useRef, useState, type MouseEvent, type ReactNode } from 'react'
import { toml } from '@tanstack/highlight/languages/toml'
import { highlighter, luau } from '../../../content/highlight.ts'
import type { Code, Demo as Module, DemoData, Mark, State, View } from '@/demos/types.ts'
import { benchmark } from '@/lib/site'
import { useFade } from '@/lib/use-fade'
import { Tabs } from './tabs'

const highlight = highlighter([luau, toml])
type Engrave = (ctx: CanvasRenderingContext2D, w: number, h: number, inks: string[], t: number, paint: (g: CanvasRenderingContext2D) => void) => void

let loading: Promise<{ demos: Module[]; engrave: Engrave }> | undefined
const load = () => (loading ??= Promise.all([import('../../demos/all.js'), import('../../demos/engrave.js')])
  .then(([all, engraver]) => ({ demos: all.default(benchmark) as unknown as Module[], engrave: engraver.createEngraver() as Engrave }))
  .catch((error) => { loading = undefined; throw error }))

type Props = { data: DemoData; paused?: boolean; above?: ReactNode; steps?: [string, string?][]; picture?: boolean }

/** `steps` are clicked when the code arrives; `picture` shows the picture and the log only. */
export function Demo({ data, paused = false, above, steps, picture }: Props) {
  const { id, height } = data
  const tabbed = data.tabs.length > 1
  const root = useRef<HTMLDivElement>(null)
  const [{ tab, view }, show] = useState<{ tab: string; view: View }>({ tab: data.tabs[0]![0], view: data.view })
  const controls = useRef<{ act(name: string, arg?: string): void; run(): void }>(null)
  const pausedNow = useRef(paused)
  const panel = useFade<HTMLDivElement>(tab)
  const outcome = useFade<HTMLSpanElement>(view.result)
  const log = useFade<HTMLElement>(view.log ?? '')
  const focused = useRef<{ button: HTMLElement; place: Element | null }>(null)

  useEffect(() => {
    const el = root.current!, box = el.querySelector<HTMLElement>('.picture')!, canvas = box.querySelector('canvas')!, ctx = canvas.getContext('2d')!
    const calm = matchMedia('(prefers-reduced-motion: reduce)')
    let demo: Module, engrave: Engrave, s: State, raf = 0, last = 0, time = 0, seen = false, size = '', shown = data.tabs[0]![0] + JSON.stringify(data.view), gone = false

    const ready = () => load().then((m) => {
      if (demo || gone) return
      demo = m.demos.find((d) => d.id === id)!
      engrave = m.engrave
      s = demo.initial()
      if (s.tab !== data.tabs[0]![0]) s = demo.act(s, 'tab', data.tabs[0]![0])
      for (const [act, arg] of steps ?? []) s = demo.act(s, act, arg)
      if (steps) {
        if (calm.matches) settle()
        else write()
      }
    })
    const write = () => {
      const view = demo.view(s), next = s.tab + JSON.stringify(view)
      if (next === shown) return // React renders only when the words change, not with every picture
      shown = next
      const button = document.activeElement as HTMLElement
      if (el.contains(button)) focused.current = { button, place: button.closest('[data-part]') }
      show({ tab: s.tab, view })
    }
    const draw = () => {
      const w = box.clientWidth, dpr = Math.min(devicePixelRatio || 1, 2), now = `${w} ${dpr}`
      if (!demo || !w) return
      if (now !== size) { size = now; canvas.width = w * dpr; canvas.height = height * dpr }
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0)
      ctx.clearRect(0, 0, w, height)
      engrave(ctx, w, height, demo.inks(s), time, (g) => demo.paint(g, s, time, w, height))
      demo.over?.(ctx, s, time, w, height)
      el.classList.add('drawn')
    }
    const frame = (now: number) => {
      raf = requestAnimationFrame(frame)
      const dt = last ? Math.min(0.1, (now - last) / 1000) : 0
      last = now
      time += dt
      s = demo.tick(s, dt)
      write()
      draw()
    }
    const run = () => {
      cancelAnimationFrame(raf)
      raf = 0
      last = 0
      if (!demo || !seen) return
      if (!document.hidden && !pausedNow.current && !calm.matches) raf = requestAnimationFrame(frame)
      else draw()
    }
    const settle = () => { // without motion: straight to the end
      if (s.play) s = { ...s, play: false }
      for (let i = 0; i < 100; i++) s = demo.tick(s, 0.1)
      write()
      draw()
    }
    controls.current = {
      act: (name, arg) => void ready().then(() => {
        s = demo.act(s, name, arg)
        if (raf) write()
        else settle()
      }),
      run,
    }

    const near = new IntersectionObserver(([e]) => { if (e!.isIntersecting) void ready().then(run) }, { rootMargin: '100%' })
    near.observe(box)
    const visible = new IntersectionObserver(([e]) => { seen = e!.isIntersecting; run() }, { rootMargin: '80px' })
    visible.observe(box)
    const fit = new ResizeObserver(() => { if (seen && !raf) draw() })
    fit.observe(box)
    document.addEventListener('visibilitychange', run)
    calm.addEventListener('change', run)
    return () => {
      gone = true
      cancelAnimationFrame(raf)
      near.disconnect()
      visible.disconnect()
      fit.disconnect()
      document.removeEventListener('visibilitychange', run)
      calm.removeEventListener('change', run)
    }
  }, [data, id, height])

  useEffect(() => {
    pausedNow.current = paused
    controls.current?.run()
  }, [paused])

  // a button that had the focus can be gone ("Play again" takes the place of the goals)
  useLayoutEffect(() => {
    const had = focused.current
    focused.current = null
    if (had && !had.button.isConnected) (had.place?.querySelector<HTMLElement>('[data-act]') ?? root.current!.querySelector<HTMLElement>('[aria-selected=true]'))?.focus({ preventScroll: true })
  }, [view])

  const act = (name: string, arg?: string) => controls.current?.act(name, arg)
  const onClick = (e: MouseEvent) => {
    const button = (e.target as Element).closest<HTMLElement>('button[data-act]')
    if (button) act(button.dataset.act!, button.dataset.arg)
  }

  return (
    <div ref={root} className={picture ? 'demo only-picture' : 'demo'} data-demo={id} onClick={onClick}>
      {above}
      {tabbed && <Tabs id={id} tabs={data.tabs} current={tab} pick={(next) => act('tab', next)} panel={() => `${id}-panel`} aria-labelledby={`${id}-title`} />}
      <div ref={panel} {...(tabbed && { id: `${id}-panel`, role: 'tabpanel', 'aria-labelledby': `${id}-${tab}` })} className={data.beside ? 'beside' : undefined}>
        <p className={view.plain ? 'hint plain' : 'hint js-only'}><Html html={view.hint} /></p>
        <div className="picture" style={{ height }}>
          {data.still !== false && <picture>
            <source media="(max-width:640px)" srcSet={`/demos/${id}-small.webp`} />
            <img className="still" src={`/demos/${id}.webp`} alt="" width={data.beside ? 488 : 864} height={height} loading="lazy" />
          </picture>}
          <canvas aria-hidden="true" />
          <div data-part="marks">{view.marks.map((m, i) => <Label key={m.act ? `${m.act}.${m.arg}` : i} mark={m} />)}</div>
        </div>
        <div className="acts js-only" data-part="buttons">
          {view.buttons.map((b) => (
            <span key={`${b.act}.${b.arg}`} className="contents">
              <m.button type="button" whileTap={{ scale: 0.96 }} className={`act ${b.main ? 'main' : ''} ${b.key ? 'key' : ''} ${b.motion ? 'motion' : ''}`} data-act={b.act} data-arg={b.arg} aria-pressed={b.pressed}>{b.text}</m.button>
              {b.note && <span className="note">{b.note}</span>}
            </span>
          ))}
        </div>
        <p className="outcome" aria-live="polite"><span ref={outcome} dangerouslySetInnerHTML={{ __html: view.result }} /></p>
        {view.log && <p className="log"><code ref={log}>{view.log}</code></p>}
        {view.explain && (
          <div className="explain">
            {['What does it mean?', 'How does it work?'].map((question, i) => (
              <div key={question}>
                <h3>{question}</h3>
                <p dangerouslySetInnerHTML={{ __html: view.explain![i]! }} />
              </div>
            ))}
          </div>
        )}
        <div className="codes" data-part="code">{view.code.map((c, i) => <CodeBox key={i} {...c} />)}</div>
        {view.note && <p className="note-below" dangerouslySetInnerHTML={{ __html: view.note }} />}
      </div>
    </div>
  )
}

const Html = ({ html }: { html: string }) => <span dangerouslySetInnerHTML={{ __html: html }} />

/** Words that lie on a picture; with `act` they are a button. */
function Label({ mark }: { mark: Mark }) {
  const props = {
    className: ['mark', mark.kind === 'fixed' ? 'always' : mark.kind, /* `fixed` is a utility class */ mark.act && 'cell', mark.on && 'on', mark.off && 'off', mark.dim && 'dim', mark.plain && 'plain', mark.wide && 'wide'].filter(Boolean).join(' '),
    style: { left: `${mark.x}%`, top: mark.y, width: mark.w && `${mark.w}%`, height: mark.h },
  }
  const inside = <Html html={mark.sub ? `${mark.text} <small>${mark.sub}</small>` : mark.text} />
  const travel = { layout: 'position' as const, layoutDependency: `${mark.x},${mark.y}` }
  return mark.act
    ? <m.button type="button" {...props} {...travel} data-act={mark.act} data-arg={mark.arg} aria-label={mark.label}>{inside}</m.button>
    : <m.span {...props} {...travel}>{inside}</m.span>
}

const VALUE = /‹(\w+)(?::([^|]*))?\|([^›]*)›/

/** ‹act:arg|text› is a value that can be changed: a real button inside the code. */
function CodeBox({ file, lang, code }: Code) {
  const parts = code.split(/(‹[^›]*›)/)
  const copy = (e: MouseEvent<HTMLButtonElement>) => {
    e.stopPropagation() // the file as it is, not as it looks
    const button = e.currentTarget
    void navigator.clipboard?.writeText(code.replace(new RegExp(VALUE, 'g'), '$3')).then(() => {
      button.textContent = 'Copied'
      setTimeout(() => (button.textContent = 'Copy'), 2000)
    })
  }
  return (
    <figure className="code">
      <figcaption><span>{file}</span><button type="button" className="copy js-only" aria-live="polite" onClick={copy}>Copy</button></figcaption>
      <pre tabIndex={0}>
        <code>
          {parts.map((part, i) => {
            const value = part.match(VALUE)
            if (!value) return <Html key={i} html={highlight(part, lang)} />
            const [, act, arg = '', text = ''] = value
            // the button is a box: its own lines start at its left edge, so the indent before it comes off
            const indent = parts[i - 1]!.split('\n').at(-1)!.length
            return (
              <button key={i} type="button" className="value" data-act={act} data-arg={arg} aria-label={`Change ${text.replace(/\s+/g, ' ') || 'the empty list'}`}>
                <Html html={highlight(text.replaceAll(`\n${' '.repeat(indent)}`, '\n'), lang)} />
              </button>
            )
          })}
        </code>
      </pre>
    </figure>
  )
}
