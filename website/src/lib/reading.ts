// How far you have read: the ball sinks along the list of headings, from one to the next as their text passes.
import { useMotionValue, useSpring, useTransform } from 'motion/react'
import { useEffect, useRef, useState } from 'react'
import { SPRING } from './motion'

export function useReading(ids: string[], page: string) {
  const list = useRef<HTMLElement>(null), [current, setCurrent] = useState(ids[0])
  const y = useMotionValue(0), part = useMotionValue(0), key = ids.join(' ')
  const wait = useRef<ReturnType<typeof setTimeout>>(undefined)
  useEffect(() => {
    const update = () => {
      const texts = ids.map((id) => document.getElementById(id)).filter((e) => e !== null)
      const foot = document.getElementById('content')!.getBoundingClientRect().bottom
      const tops = [...texts.map((e) => e.getBoundingClientRect().top), foot]
      // near the end the last headings cannot rise to the reading line any more, so the line comes down to them
      const left = Math.max(0, foot - innerHeight), line = innerHeight * (left < innerHeight ? 1 - 0.7 * (left / innerHeight) : 0.3)
      const i = Math.min(tops.findLastIndex((top) => top <= line), texts.length - 1)
      // the name changes only when the scrolling rests on it a moment, so fast scrolling does not flicker
      clearTimeout(wait.current)
      wait.current = setTimeout(() => setCurrent(texts[Math.max(0, i)]?.id), 80)
      part.set(scrollY + left > 0 ? scrollY / (scrollY + left) : 1)
      const last = [...(list.current?.querySelectorAll<HTMLElement>('li:not([hidden])') ?? [])].at(-1)
      if (!last) return
      const place = (n: number) => {
        const row = list.current!.querySelector<HTMLElement>(`[data-id="${texts[n]?.id}"]:not([hidden])`)
        return row ? row.offsetTop : last.offsetTop + last.offsetHeight - 12
      }
      const share = i < 0 ? 0 : Math.max(0, Math.min(1, (line - tops[i]!) / Math.max(1, tops[i + 1]! - tops[i]!)))
      y.set(i < 0 ? place(0) : place(i) + (place(i + 1) - place(i)) * share)
    }
    update()
    addEventListener('scroll', update, { passive: true })
    addEventListener('resize', update)
    return () => { clearTimeout(wait.current); removeEventListener('scroll', update); removeEventListener('resize', update) }
  }, [key, page, current]) // the joined ids stand for the array; a new current heading can show other rows
  const along = useTransform(useSpring(part, SPRING), (v) => `calc(${v * 100}% - ${v * 12}px)`)
  return { list, current, y: useSpring(y, SPRING), along }
}
