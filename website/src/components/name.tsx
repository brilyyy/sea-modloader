// The copyright: the name is dug into the sand of the footer. The tide fills it, and a ball floats where the dot of the i was.
import { useRef } from 'react'
import { useSeen } from '@/lib/use-seen'

/** A surface of waves 200 wide, and the water below it; one wave more on the right, so that it can move on by one. */
const water = (y: number, high: number) => `M0 ${y} q50 ${-high} 100 0 t100 0 t100 0 t100 0 t100 0 t100 0 t100 0 t100 0 t100 0 t100 0 t100 0 t100 0 V260 H0Z`
const light = (y: number) => `M0 ${y} q50 -12 100 0 t100 0 t100 0 t100 0 t100 0 t100 0 t100 0 t100 0 t100 0 t100 0 t100 0 t100 0`

export function Name() {
  const svg = useRef<SVGSVGElement>(null), seen = useSeen(svg)
  const word = { x: 500, y: 172, textAnchor: 'middle', children: 'brılyyy' } as const
  const year = { x: 512, y: 51, textLength: 458, children: 'Copyright (c) 2026' } as const // over the three y, from the l to the end of the word
  return (
    <>
      <span className="sr-only">Copyright (c) 2026 brilyyy</span>
      <svg ref={svg} viewBox="0 0 1000 226" className={`sand-name ${seen ? 'full' : ''}`} aria-hidden="true">
        <defs>
          <clipPath id="name-dug"><text {...word} /></clipPath>
          <linearGradient id="name-water" gradientUnits="userSpaceOnUse" x1="0" x2="0" y1="56" y2="216"><stop stopColor="#5FD0C8" /><stop offset=".3" stopColor="#2A9DA2" /><stop offset="1" stopColor="#0E5C78" /></linearGradient>
          {/* the shadow that the upper edge throws into the letters */}
          <filter id="name-shade" x="-5%" y="-10%" width="110%" height="120%">
            <feComponentTransfer in="SourceAlpha"><feFuncA type="linear" slope="-1" intercept="1" /></feComponentTransfer>
            <feOffset dx="2" dy="7" /><feGaussianBlur stdDeviation="4" result="edge" />
            <feFlood floodColor="#0B1512" floodOpacity=".8" /><feComposite in2="edge" operator="in" /><feComposite in2="SourceAlpha" operator="in" />
          </filter>
          <filter id="name-heap" x="-5%" y="-15%" width="110%" height="135%"><feGaussianBlur stdDeviation="7" /></filter>
        </defs>
        {/* sand thrown up around the letters, their lit lower edge, and the wet ground in them */}
        <text {...word} className="heap" filter="url(#name-heap)" />
        <text {...word} className="rim" y={175} />
        <text {...word} className="ground" />
        <g clipPath="url(#name-dug)">
          <g className="tide">
            <path className="wave back" d={water(58, 13)} fill="#A9DDD9" />
            <path className="wave" d={water(62, 11)} fill="url(#name-water)" />
            <g className="lights" fill="none" stroke="#C9F2EC" strokeLinecap="round">
              <path className="wave slow" d={light(92)} strokeWidth="3" opacity=".5" />
              <path className="wave back" d={light(120)} strokeWidth="2.5" opacity=".32" />
              <path className="wave slow" d={light(150)} strokeWidth="2" opacity=".22" />
              <path className="wave back" d={light(186)} strokeWidth="2" opacity=".14" />
            </g>
          </g>
        </g>
        <text {...word} filter="url(#name-shade)" />
        <text {...year} className="year cut" y={49.5} />
        <text {...year} className="year" />
        <g className="drop"><image className="bob" href="/ball.svg" x="373" y="9" width="54" height="54" /></g>
      </svg>
    </>
  )
}
