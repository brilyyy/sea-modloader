import { useEffect, useState, type RefObject } from 'react'

/** Whether the element is on the screen, for drawings that move only then. `margin` makes the screen smaller. */
export function useSeen(element: RefObject<Element | null>, margin?: string) {
  const [seen, setSeen] = useState(false)
  useEffect(() => {
    const observer = new IntersectionObserver(([e]) => setSeen(e!.isIntersecting), { rootMargin: margin })
    observer.observe(element.current!)
    return () => observer.disconnect()
  }, [element, margin])
  return seen
}
