import { useEffect, useRef } from 'react'
import { mountLight } from '@/sea/light'

/** The water at the top of a page, `d` deep. */
export function Water({ d }: { d: number }) {
  const canvas = useRef<HTMLCanvasElement>(null), light = useRef<ReturnType<typeof mountLight>>(undefined)
  useEffect(() => { light.current = mountLight(canvas.current!); return () => light.current?.destroy() }, [])
  useEffect(() => light.current?.to(d), [d])
  return <div className="top-water" aria-hidden="true"><canvas ref={canvas} /></div>
}
