import { cva, type VariantProps } from 'class-variance-authority'
import { Slot } from 'radix-ui'
import type { ComponentProps } from 'react'

const buttonVariants = cva(
  'inline-flex min-h-12 cursor-pointer items-center justify-center rounded-md text-[17px] leading-7 font-bold transition-colors duration-[120ms] active:translate-y-px disabled:cursor-not-allowed disabled:opacity-50',
  {
    variants: {
      variant: {
        primary: 'bg-primary px-5 py-2.5 text-primary-foreground hover:bg-primary-hover',
        secondary: 'border-2 border-foreground px-5 py-2.5 hover:bg-foreground hover:text-background',
        ghost: 'py-2.5 underline underline-offset-4 hover:no-underline',
      },
    },
    defaultVariants: { variant: 'primary' },
  },
)

export function Button({ variant, asChild, className = '', ...props }: ComponentProps<'button'> & VariantProps<typeof buttonVariants> & { asChild?: boolean }) {
  const Comp = asChild ? Slot.Root : 'button'
  return <Comp className={`${buttonVariants({ variant })} ${className}`} {...(!asChild && { type: 'button' })} {...props} />
}
