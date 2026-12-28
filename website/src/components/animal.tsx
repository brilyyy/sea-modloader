/** Something from the sea as a die-cut sticker. */
export function Animal({ name, width, className = '' }: { name: string; width: number; className?: string }) {
  return <img src={`/art/seabed/${name}.svg`} alt="" width={width} className={`animal ${className}`} decoding="async" />
}
