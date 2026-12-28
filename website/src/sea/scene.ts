// The floating ball on the page: where it may swim, what pointer and scroll do, when to draw.
import { createSea } from './sea.js'
import { createWater } from './water.js'

export type Scene = { setPaused(paused: boolean): void; destroy(): void }

// asked on a canvas of its own, because three.js logs errors when it has to find out itself
function hasWebGL() {
  const context = document.createElement('canvas').getContext('webgl2')
  context?.getExtension('WEBGL_lose_context')?.loseContext()
  return Boolean(context)
}

/** Returns null without WebGL: the still picture stays. */
export function mountScene(landing: HTMLElement): Scene | null {
  if (!hasWebGL()) return null
  const $ = <T extends Element>(selector: string) => landing.querySelector<T>(selector)!
  const hero = $<HTMLElement>('.hero'), page = $<HTMLElement>('.spread'), sky = $<HTMLElement>('.sky'), diver = $<HTMLElement>('.diver'), line = $<HTMLElement>('.line')
  const small = matchMedia('(max-width:1023px)'), calm = matchMedia('(prefers-reduced-motion: reduce)'), night = matchMedia('(prefers-color-scheme: dark)')
  const canvas = document.createElement('canvas') // our own, so that a new visit starts with a new WebGL context
  $('.water').append(canvas)
  const sea = createSea()
  const water = createWater(canvas, sea)
  water.setNight(night.matches)

  const px = (name: string) => {
    const probe = document.createElement('div')
    probe.style.cssText = `position:absolute;visibility:hidden;width:var(${name})`
    document.body.append(probe)
    const width = probe.getBoundingClientRect().width
    probe.remove()
    return width
  }

  let S = { w: 0, waterline: 0, horizon: 0, ball: 1, lightX: 0 }
  let home: number | undefined, reach = 1
  let under = false, paused = false, seen = true, last = 0, raf = 0
  let pose = { p: [0, 0, 0], q: [0, 0, 0, 1], t: 0 }

  const layout = () => {
    S = { w: hero.clientWidth, waterline: px('--waterline'), horizon: px('--horizon'), ball: px('--ball'), lightX: px('--line') }
    water.layout({ ...S, h: S.waterline + 90, dprMax: small.matches ? 1.5 : 2 })
    // the ball's room: from the edge of the album to the edge of the screen
    const end = page.getBoundingClientRect().right
    const left = end + S.ball / 2 + 4, right = S.w - S.ball / 2 - 2, fresh = home === undefined
    home = water.toSea(S.lightX) as number
    reach = Math.max(1, Math.min(S.lightX - left, right - S.lightX)) / 1.25 / S.ball
    sea.setHome([home, water.homeZ], [reach, 0.05])
    if (fresh) {
      sea.ball.p = [home, 0.08, water.homeZ]
      for (let i = 0; i < 120 * 8; i++) sea.step() // start with waves that are already moving
      pose = sea.advance(0.0084)
    } else {
      sea.ball.p[0] = home
      sea.ball.p[2] = water.homeZ
    }
  }

  const draw = () => {
    const dip = Math.max(120, S.waterline - innerHeight / 2) // the floating ball is at half height
    const near = Math.min(1, Math.max(0, scrollY / Math.max(1, dip)))
    sky.style.setProperty('--dip', `${water.setSink(scrollY / S.waterline) - S.horizon}px`) // the light on the horizon goes with it
    sea.setHome([home!, water.homeZ], [reach, 0.05], 1 + 14 * near ** 2) // the line pulls it in before it dives
    const dive = scrollY > dip + 1
    if (dive !== under) handOver(dive)
    water.showBall(!under)
    water.render(pose)
  }

  // over the last part of the page the drawn ball goes from mid screen down to the floor, so that the footer needs no extra height
  const land = () => {
    const half = innerHeight / 2 - diver.offsetHeight / 2
    const k = Math.min(1, Math.max(0, 1 - (document.documentElement.scrollHeight - innerHeight - scrollY) / (innerHeight * 0.6)))
    diver.style.top = k ? `${half + k * k * (3 - 2 * k) * (innerHeight - half)}px` : ''
    // an attribute, because React writes the classes
    landing.toggleAttribute('data-landed', line.getBoundingClientRect().bottom - diver.getBoundingClientRect().bottom < 2)
  }

  // the drawn ball takes place, size and tilt of the floating one, then sinks along the line
  const handOver = (dive: boolean) => {
    under = dive
    diver.getAnimations().forEach((a) => a.cancel())
    diver.style.opacity = dive ? '1' : '0'
    if (!dive) return sea.push(0, 1.2, 0) // it pops up again
    const at = water.toPage(pose.p), box = diver.getBoundingClientRect(), o = hero.getBoundingClientRect(), z = pose.q as [number, number, number, number]
    const roll = Math.atan2(2 * (z[3] * z[2] + z[0] * z[1]), 1 - 2 * (z[1] ** 2 + z[2] ** 2))
    diver.animate(
      [{ transform: `translate(${at.x - (box.x + box.width / 2)}px,${at.y + o.y - (box.y + box.height / 2)}px) scale(${at.size / box.width}) rotate(${-roll}rad)` }, { transform: 'none' }],
      { duration: 420, easing: 'cubic-bezier(.2,.7,.2,1)' },
    )
    sea.ripple(pose.p[0]!, pose.p[2]!, 0.14)
  }

  const frame = (now: number) => {
    pose = sea.advance((now - (last || now)) / 1000)
    last = now
    draw()
    raf = requestAnimationFrame(frame)
  }
  const run = () => {
    cancelAnimationFrame(raf)
    raf = 0
    last = 0
    if (!paused && seen && !document.hidden && !calm.matches) raf = requestAnimationFrame(frame)
    else draw()
  }

  // listeners are on the page, so nothing is covered and every click still arrives
  const stop = new AbortController()
  const listen = { passive: true, signal: stop.signal }
  let from: { x: number; y: number; t: number } | undefined
  const at = (e: PointerEvent) => {
    const o = hero.getBoundingClientRect(), b = water.toPage(pose.p)
    return { dx: e.clientX - b.x, dy: e.clientY - o.y - b.y, size: b.size, x: e.clientX, y: e.clientY - o.y }
  }
  addEventListener('pointermove', (e) => {
    const k = at(e), v = from ? [e.clientX - from.x, e.clientY - from.y] : [0, 0], dt = from ? Math.max(8, e.timeStamp - from.t) : 16
    from = { x: e.clientX, y: e.clientY, t: e.timeStamp }
    if (paused || e.pointerType === 'touch' || under || Math.hypot(k.dx, k.dy) > k.size * 0.62) return
    const c = 16 / dt / k.size
    sea.push(Math.max(-1.6, Math.min(1.6, v[0]! * c * 1.6)), Math.max(-0.5, Math.min(1, -v[1]! * c)), 0)
  }, listen)
  addEventListener('pointerdown', (e) => {
    const k = at(e), d = Math.hypot(k.dx, k.dy) / k.size
    if (under || paused) return
    if (d < 0.75) sea.push(k.dx > 0 ? -1.8 : 1.8, 2.1, 0) // a tap kicks it away from the finger
    else if (k.y > S.horizon + 30 && k.y < S.waterline && !(e.target as Element).closest('a,button,[role="dialog"]')) {
      const s = ((k.y - S.horizon) * S.ball) / (S.waterline - S.horizon)
      sea.ripple((k.x - S.w / 2) / s, (water.homeZ * S.ball) / s, 0.12)
    }
  }, listen)
  document.addEventListener('visibilitychange', run, listen)
  addEventListener('scroll', land, listen)
  addEventListener('resize', land, listen)
  calm.addEventListener('change', run, listen)
  night.addEventListener('change', () => { water.setNight(night.matches); run() }, listen)

  layout()
  const resize = new ResizeObserver(() => {
    layout()
    if (!raf) draw()
  })
  resize.observe(hero)
  const visible = new IntersectionObserver(([e]) => {
    seen = e!.isIntersecting
    run()
  })
  visible.observe(canvas)
  run()
  canvas.classList.add('on')
  document.documentElement.classList.add('live')
  land() // the page may open further down

  return {
    setPaused(next) {
      paused = next
      run()
    },
    destroy() {
      cancelAnimationFrame(raf)
      stop.abort()
      resize.disconnect()
      visible.disconnect()
      diver.getAnimations().forEach((a) => a.cancel())
      diver.style.top = ''
      landing.removeAttribute('data-landed')
      water.dispose()
      water.renderer.forceContextLoss()
      canvas.remove()
      document.documentElement.classList.remove('live')
    },
  }
}
