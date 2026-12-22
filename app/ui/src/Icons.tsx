// Small one-color line icons, drawn here so nothing is fetched or added as a
// dependency. They take the color of the text around them.

type Props = { size?: number };

function Svg({ size = 16, children }: Props & { children: React.ReactNode }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="2"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      {children}
    </svg>
  );
}

/** A price tag. */
export const TagIcon = (p: Props) => (
  <Svg {...p}>
    <path d="M20.6 13.4 13.4 20.6a2 2 0 0 1-2.8 0L3 13V3h10l7.6 7.6a2 2 0 0 1 0 2.8Z" />
    <circle cx="7.5" cy="7.5" r="1.5" />
  </Svg>
);

/** A clock, for dates and countdowns. */
export const ClockIcon = (p: Props) => (
  <Svg {...p}>
    <circle cx="12" cy="12" r="9" />
    <path d="M12 7v5l3 2" />
  </Svg>
);

/** A rising line, for market prices. */
export const TrendIcon = (p: Props) => (
  <Svg {...p}>
    <path d="M3 17l6-6 4 4 8-8" />
    <path d="M15 7h6v6" />
  </Svg>
);

/** A shop front, for the official LEGO price. */
export const StoreIcon = (p: Props) => (
  <Svg {...p}>
    <path d="M4 10v10h16V10" />
    <path d="M2 10l2-6h16l2 6Z" />
    <path d="M10 20v-6h4v6" />
  </Svg>
);

/** A heartbeat, for data health. */
export const PulseIcon = (p: Props) => (
  <Svg {...p}>
    <path d="M3 12h4l3-8 4 16 3-8h4" />
  </Svg>
);

/** A globe, for network requests. */
export const GlobeIcon = (p: Props) => (
  <Svg {...p}>
    <circle cx="12" cy="12" r="9" />
    <path d="M3 12h18M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18" />
  </Svg>
);

/** A stack of boxes, for the catalog. */
export const BoxIcon = (p: Props) => (
  <Svg {...p}>
    <path d="M21 8 12 3 3 8v8l9 5 9-5Z" />
    <path d="M3 8l9 5 9-5M12 13v8" />
  </Svg>
);
