// A 2x1 brick seen from the front, drawn in SVG. Used as the logo, and as the
// picture of a set: we do not load set photos from the web (every image
// would be a request outside the network log), so each set gets a brick in a
// color picked from its number.

const COLORS = ["#d01012", "#ffcf00", "#0055bf"];

/** Same set number, same color, every time. */
export function brickColor(key: string): string {
  let hash = 0;
  for (const char of key) hash = (hash * 31 + char.charCodeAt(0)) >>> 0;
  return COLORS[hash % COLORS.length];
}

export function Brick({ color, size = 40 }: { color: string; size?: number }) {
  return (
    <svg
      width={size}
      height={size * 0.8}
      viewBox="0 0 50 40"
      aria-hidden="true"
      style={{ flex: "none" }}
    >
      {/* studs */}
      <rect x="8" y="2" width="12" height="8" rx="1.5" fill={color} />
      <rect x="30" y="2" width="12" height="8" rx="1.5" fill={color} />
      <rect x="8" y="2" width="12" height="8" rx="1.5" fill="#0a2a66" opacity="0.14" />
      <rect x="30" y="2" width="12" height="8" rx="1.5" fill="#0a2a66" opacity="0.14" />
      {/* body */}
      <rect x="1" y="9" width="48" height="30" rx="3" fill={color} />
      <rect x="1" y="33" width="48" height="6" rx="2" fill="#0a2a66" opacity="0.2" />
      <rect x="5" y="12" width="40" height="2" rx="1" fill="#fff" opacity="0.28" />
    </svg>
  );
}
