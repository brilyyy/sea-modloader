const PATHS = {
  search: 'M13.5 8.5C13.5 11.26 11.26 13.5 8.5 13.5C5.74 13.5 3.5 11.26 3.5 8.5C3.5 5.74 5.74 3.5 8.5 3.5C11.26 3.5 13.5 5.74 13.5 8.5M12.2 12.2L17 17',
  menu: 'M3 7H17M3 13H17',
  close: 'M5 5L15 15M15 5L5 15',
  down: 'M5 8L10 13L15 8',
  pause: 'M7 5V15M13 5V15',
  play: 'M7 5L15 10L7 15Z',
}

export function Icon({ name }: { name: keyof typeof PATHS }) {
  return (
    <svg width="20" height="20" viewBox="0 0 20 20" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" aria-hidden="true" className="icon">
      <path d={PATHS[name]} />
    </svg>
  )
}
