import { useEffect, useState, type RefObject } from 'react'

/** Whether the element is on the screen, for drawings that move only then. */
export function useSeen(element: RefObject<Element | null>) {
  const [seen, setSeen] = useState(false)
  useEffect(() => {
    const observer = new IntersectionObserver(([e]) => setSeen(e!.isIntersecting))
    observer.observe(element.current!)
    return () => observer.disconnect()
  }, [element])
  return seen
}
