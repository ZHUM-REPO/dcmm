/** The DCMM mark: a stack of mod layers with a keyhole. */
export function Logo({ size = 32 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 1024 1024" role="img" aria-label="DCMM">
      <rect x="40" y="40" width="944" height="944" rx="212" fill="var(--surface-2)" />
      <rect x="46" y="46" width="932" height="932" rx="206" fill="none" stroke="var(--accent-line)" strokeWidth="14" />
      <path d="M206 668 512 822 818 668" fill="none" stroke="var(--accent)" strokeOpacity=".55" strokeWidth="64" strokeLinecap="round" strokeLinejoin="round" />
      <path d="M206 524 512 678 818 524" fill="none" stroke="var(--accent)" strokeOpacity=".8" strokeWidth="64" strokeLinecap="round" strokeLinejoin="round" />
      <path d="M512 196 838 362 512 528 186 362Z" fill="var(--accent)" stroke="var(--accent)" strokeWidth="40" strokeLinejoin="round" />
      <circle cx="512" cy="336" r="46" fill="var(--on-accent)" />
      <path d="M490 356h44l22 86h-88z" fill="var(--on-accent)" />
    </svg>
  );
}
