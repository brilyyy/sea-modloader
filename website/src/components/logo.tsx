import { Link } from '@tanstack/react-router'

export function Logo() {
  return (
    <Link to="/" className="logo flex min-h-11 items-center gap-3 text-[22px] font-semibold font-display [font-stretch:150%]">
      <img src="/logo.svg" width="36" height="36" alt="" />
      Sea
    </Link>
  )
}
