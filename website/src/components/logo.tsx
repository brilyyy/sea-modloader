import { Link } from '@tanstack/react-router'

export function Logo() {
  return (
    <Link to="/" className="logo">
      <img src="/logo.svg" width="36" height="36" alt="" />
      Sea
    </Link>
  )
}
