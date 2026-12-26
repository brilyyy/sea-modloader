import { AnimatePresence } from 'motion/react'
import * as m from 'motion/react-m'
import { Dialog as Primitive } from 'radix-ui'
import { useRef, type ComponentProps, type ReactNode } from 'react'
import { motionReady } from '@/lib/motion'

export const Dialog = Primitive.Root
export const DialogClose = Primitive.Close

/** A modal box over a scrim. The title is for screen readers only. It stays until it has left the screen. */
export function DialogContent({ open, title, enter = {}, children, ...props }: ComponentProps<typeof Primitive.Content> & { open: boolean; title: string; enter?: { x?: number; y?: number }; children: ReactNode }) {
  // decided while closed, so that the box is not rebuilt under the reader when Motion arrives
  const animated = useRef(motionReady)
  if (!open) animated.current = motionReady
  const inside = <><Primitive.Title className="sr-only">{title}</Primitive.Title>{children}</>
  if (!animated.current) {
    return (
      <Primitive.Portal>
        <Primitive.Overlay className="scrim" />
        <Primitive.Content aria-describedby={undefined} {...props}>{inside}</Primitive.Content>
      </Primitive.Portal>
    )
  }
  const away = { opacity: 0, ...enter }
  return (
    <AnimatePresence>
      {open && (
        <Primitive.Portal forceMount>
          <Primitive.Overlay forceMount asChild>
            <m.div className="scrim" initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }} />
          </Primitive.Overlay>
          <Primitive.Content forceMount asChild aria-describedby={undefined} {...props}>
            <m.div initial={away} animate={{ opacity: 1, x: 0, y: 0 }} exit={away}>
              {inside}
            </m.div>
          </Primitive.Content>
        </Primitive.Portal>
      )}
    </AnimatePresence>
  )
}
