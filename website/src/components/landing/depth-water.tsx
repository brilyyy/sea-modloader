import { useEffect, useRef } from 'react'
import { mountDepthWater } from '@/sea/depth-water.js'

export function DepthWater({ paused }: { paused: boolean }) {
  const canvas = useRef<HTMLCanvasElement>(null)
  const water = useRef<ReturnType<typeof mountDepthWater>>(undefined)
  useEffect(() => {
    water.current = mountDepthWater(canvas.current!.closest('main')!, canvas.current!)
    return () => water.current?.destroy()
  }, [])
  useEffect(() => water.current?.setPaused(paused), [paused])
  return <canvas ref={canvas} className="depth-water" aria-hidden="true" />
}
