import { cva, type VariantProps } from 'class-variance-authority'
import { Slot } from 'radix-ui'
import type { ComponentProps } from 'react'

const buttonVariants = cva(
  'inline-flex min-h-13 cursor-pointer items-center justify-center rounded-lg text-[17px] leading-6 font-bold transition-[translate,background-color] duration-[120ms] active:translate-y-px disabled:cursor-not-allowed disabled:opacity-50',
  {
    variants: {
      variant: {
        primary: 'bg-coral px-6 py-3 font-display text-[19px] font-normal text-ink hover:bg-coral-light',
        ink: 'bg-foreground px-6 py-3 font-display text-[19px] font-normal text-background hover:bg-foreground/85',
        secondary: 'border-2 border-foreground px-5 py-2.5 hover:bg-foreground hover:text-background',
      },
    },
    defaultVariants: { variant: 'primary' },
  },
)

export function Button({ variant, asChild, className = '', ...props }: ComponentProps<'button'> & VariantProps<typeof buttonVariants> & { asChild?: boolean }) {
  const Comp = asChild ? Slot.Root : 'button'
  return <Comp className={`${buttonVariants({ variant })} ${className}`} {...(!asChild && { type: 'button' })} {...props} />
}
