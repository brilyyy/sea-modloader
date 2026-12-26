// Loads three.js and the scene after the first paint, on the start page only, and takes it down again.
import { useEffect, useRef, type RefObject } from 'react'
import type { Scene } from './scene.ts'

export function useScene(landing: RefObject<HTMLElement | null>, paused: boolean) {
  const scene = useRef<Scene>(null)
  const pausedNow = useRef(paused)

  useEffect(() => {
    pausedNow.current = paused
    scene.current?.setPaused(paused)
  }, [paused])

  useEffect(() => {
    const calm = matchMedia('(prefers-reduced-motion: reduce)')
    const saveData = (navigator as { connection?: { saveData?: boolean } }).connection?.saveData
    let gone = false
    let asked = false
    const start = () => {
      if (asked || calm.matches || saveData) return
      asked = true
      void document.fonts.ready.then(() => (window.requestIdleCallback ?? setTimeout)(async () => {
        const { mountScene } = await import('./scene.ts')
        if (gone || !landing.current) return
        scene.current = mountScene(landing.current)
        scene.current?.setPaused(pausedNow.current)
      }))
    }
    start()
    calm.addEventListener('change', start)
    return () => {
      gone = true
      calm.removeEventListener('change', start)
      scene.current?.destroy()
      scene.current = null
    }
  }, [landing])
}
