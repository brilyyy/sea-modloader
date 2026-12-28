// The sand floor with its shells and coral. It moves only while it is on the screen and not paused.
import { useRef } from 'react'
import small from '@/assets/floor-small.svg?raw'
import wide from '@/assets/floor.svg?raw'
import '@/assets/floor.css'
import { Animal } from '../animal'
import { useSeen } from '@/lib/use-seen'

const fit = (svg: string, className: string) => svg.replace('<svg', `<svg class="${className}" preserveAspectRatio="xMidYMax slice"`)
const html = fit(wide, 'l') + fit(small, 's')

export function Floor({ paused }: { paused: boolean }) {
  const floor = useRef<HTMLDivElement>(null)
  const seen = useSeen(floor)
  return (
    <div ref={floor} className={`floor ${seen && !paused ? 'awake' : ''}`} aria-hidden="true">
      <div dangerouslySetInnerHTML={{ __html: html }} />
      {/* they flee when the ball lands, see [data-landed] */}
      <span className="school"><Animal name="fish-school" width={150} /></span>
    </div>
  )
}
