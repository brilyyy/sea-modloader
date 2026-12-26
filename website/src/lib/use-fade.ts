import { useAnimate } from 'motion/react-mini'
import { useEffect, useRef } from 'react'
import { ENTER } from './motion'

/** Fades an element in when `value` changes, never on the first paint: it shows that something is new. */
export function useFade<E extends Element>(value: unknown) {
  const [scope, animate] = useAnimate<E>()
  const last = useRef(value)
  useEffect(() => {
    if (last.current === value) return
    last.current = value
    if (scope.current && value !== '') animate(scope.current, { opacity: [0, 1] }, ENTER)
  }, [value, scope, animate])
  return scope
}
