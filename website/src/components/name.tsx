// The copyright, printed as a sticker: the sea stands in the letters, and a ball floats where the dot of the i was.
import { useRef } from 'react'
import { useSeen } from '@/lib/use-seen'

/** A surface of waves 200 wide, and the water below it; one wave more on the right, so that it can move on by one. */
const water = (y: number, high: number) => `M0 ${y} q50 ${-high} 100 0 ${'t100 0 '.repeat(11)}V260 H0Z`

export function Name() {
  const svg = useRef<SVGSVGElement>(null), seen = useSeen(svg)
  const word = { x: 500, y: 172, textAnchor: 'middle', children: 'brılyyy' } as const
  return (
    <>
      <span className="sr-only">Copyright (c) 2026 brilyyy</span>
      <svg ref={svg} viewBox="0 0 1000 290" className={`name ${seen ? 'full' : ''}`} aria-hidden="true">
        <defs><clipPath id="name-cut"><text {...word} /></clipPath></defs>
        <text {...word} className="die" />
        <text {...word} className="paper" />
        <g clipPath="url(#name-cut)">
          <g className="tide">
            <path className="wave back" d={water(78, 13)} fill="#4FA8EE" />
            <path className="wave" d={water(96, 11)} fill="#00A38D" />
          </g>
        </g>
        <circle cx="412" cy="44" r="38" className="die" />
        <image href="/ball.svg" x="386" y="18" width="52" height="52" />
        <text x="500" y="280" textAnchor="middle" className="year">Copyright (c) 2026</text>
      </svg>
    </>
  )
}
