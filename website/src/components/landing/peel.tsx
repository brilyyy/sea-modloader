// The sticker over the match. It folds along a real line: the middle between its corner and where that corner is held.
import { useEffect, useId, useRef, useState, type PointerEvent } from 'react'
import { still } from '@/lib/motion'

type Point = [number, number]
const W = 560, H = 430, R = 22
const CORNER: Point = [W, 0], GONE: Point = [-W, 2 * H] // with the corner at GONE the fold has left the sticker
const REST = 0.075
const along = (t: number): Point => [CORNER[0] + (GONE[0] - CORNER[0]) * t, CORNER[1] + (GONE[1] - CORNER[1]) * t]
const travelled = ([x, y]: Point) => {
  const dx = GONE[0] - CORNER[0], dy = GONE[1] - CORNER[1]
  return Math.max(0, Math.min(1, ((x - CORNER[0]) * dx + (y - CORNER[1]) * dy) / (dx * dx + dy * dy)))
}
const round = (cx: number, cy: number, from: number): Point[] => [0, 1, 2, 3, 4].map((i) => [cx + R * Math.cos(from + (i * Math.PI) / 8), cy + R * Math.sin(from + (i * Math.PI) / 8)])
const EDGE: Point[] = [...round(R, R, Math.PI), ...round(W - R, R, -Math.PI / 2), ...round(W - R, H - R, 0), ...round(R, H - R, Math.PI / 2)]
const list = (points: Point[]) => points.map((p) => p.map((v) => v.toFixed(1)).join()).join(' ')

export function fold(held: Point) {
  const n: Point = [CORNER[0] - held[0], CORNER[1] - held[1]], mid: Point = [(CORNER[0] + held[0]) / 2, (CORNER[1] + held[1]) / 2]
  const length = n[0] * n[0] + n[1] * n[1] || 1
  const side = ([x, y]: Point) => ((mid[0] - x) * n[0] + (mid[1] - y) * n[1]) / length // more than 0: still stuck
  const cut = (sign: number) => EDGE.flatMap((a, i): Point[] => {
    const b = EDGE[(i + 1) % EDGE.length]!, sa = side(a) * sign, sb = side(b) * sign, k = sa / (sa - sb)
    return [...(sa >= 0 ? [a] : []), ...(sa * sb < 0 ? [[a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k] as Point] : [])]
  })
  const turned = cut(-1).map((q): Point => { const s = 2 * side(q); return [q[0] + s * n[0], q[1] + s * n[1]] })
  return { stuck: list(cut(1)), turned: list(turned), mid }
}

export function Peel() {
  const id = useId(), svg = useRef<SVGSVGElement>(null), raf = useRef(0)
  const [held, setHeld] = useState<Point>(along(REST)), t = travelled(held)
  useEffect(() => () => cancelAnimationFrame(raf.current), [])
  const go = (to: number) => {
    cancelAnimationFrame(raf.current)
    const from = held, end = along(to), start = performance.now()
    if (still()) return setHeld(end)
    const step = (now: number) => {
      const k = Math.min(1, (now - start) / 480), e = 1 - (1 - k) ** 4
      setHeld([from[0] + (end[0] - from[0]) * e, from[1] + (end[1] - from[1]) * e])
      if (k < 1) raf.current = requestAnimationFrame(step)
    }
    raf.current = requestAnimationFrame(step)
  }
  const at = (e: PointerEvent): Point => {
    const p = new DOMPoint(e.clientX, e.clientY).matrixTransform(svg.current!.getScreenCTM()!.inverse())
    return [Math.min(p.x, W - 8), Math.max(p.y, 8)]
  }
  const grab = {
    onPointerDown: (e: PointerEvent) => { cancelAnimationFrame(raf.current); e.currentTarget.setPointerCapture(e.pointerId) },
    onPointerMove: (e: PointerEvent) => { if (e.currentTarget.hasPointerCapture(e.pointerId)) setHeld(at(e)) },
    onPointerUp: () => go(t > 0.4 ? 1 : REST),
    onPointerCancel: () => go(REST),
  }
  const { stuck, turned, mid } = fold(held)
  return (
    <>
      <div className="slot">
        <span className="number" aria-hidden="true">101</span>
        <picture>
          <source media="(max-width:640px)" srcSet="/game/match-small.webp" width="960" height="540" />
          <img src="/game/match.webp" width="1920" height="1080" alt="Arsenal against Aston Villa in FL_2027, on a green pitch, without mods" fetchPriority="high" />
        </picture>
        <svg ref={svg} viewBox={`0 0 ${W} ${H}`} className="peel" aria-hidden="true">
          <defs>
            <clipPath id={`${id}s`}><polygon points={stuck} /></clipPath>
            <linearGradient id={`${id}b`} gradientUnits="userSpaceOnUse" x1={mid[0]} y1={mid[1]} x2={held[0]} y2={held[1]}>
              <stop stopColor="#A9BFCB" /><stop offset=".22" stopColor="#FFFFFF" /><stop offset="1" stopColor="#DCE8EE" />
            </linearGradient>
          </defs>
          <g clipPath={`url(#${id}s)`}><image href="/art/snow-sticker.svg" width={W} height={H} /></g>
          <g className="flap" style={{ opacity: Math.min(1, Math.max(0, (0.82 - t) / 0.3)) }}>
            <polygon points={turned} fill={`url(#${id}b)`} />
          </g>
          {t < 0.9 && <circle className="grab js-only" cx={held[0]} cy={held[1]} r="64" {...grab} />}
        </svg>
      </div>
      <label className="peel-by-hand js-only">
        Peel the sticker
        <input type="range" min={REST * 100} max="100" step="any" value={Math.max(REST, t) * 100} onChange={(e) => { cancelAnimationFrame(raf.current); setHeld(along(+e.target.value / 100)) }} aria-valuetext={t > 0.9 ? 'off' : `${Math.round(t * 100)}%`} />
      </label>
    </>
  )
}
