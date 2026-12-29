import { useId } from "react";
import { buildG2SquirclePath } from "./g2";

interface BrandMarkProps {
  size?: number;
}

/**
 * Crisp geometric Glide brand mark cut to a G2 continuous squircle (`smoothing = 0.6`).
 */
export function BrandMark({ size = 34 }: BrandMarkProps) {
  const gradId = useId();
  const sheenId = useId();
  const squircle = buildG2SquirclePath(size, size, size * 0.3, 0.6, 0);
  const innerRim = buildG2SquirclePath(size, size, Math.max(0, size * 0.3 - 0.5), 0.6, 0.5);

  return (
    <svg
      width={size}
      height={size}
      viewBox={`0 0 ${size} ${size}`}
      aria-hidden="true"
      className="brand-mark"
    >
      <defs>
        <linearGradient id={gradId} x1="0" y1="0" x2="1" y2="1">
          <stop offset="0%" stopColor="#5E1B75" />
          <stop offset="55%" stopColor="#4347C7" />
          <stop offset="100%" stopColor="#8F94FF" />
        </linearGradient>
        <linearGradient id={sheenId} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor="rgba(255,255,255,0.42)" />
          <stop offset="100%" stopColor="rgba(255,255,255,0.06)" />
        </linearGradient>
      </defs>
      <path d={squircle} fill={`url(#${gradId})`} />
      {/* Dual spatial trackpad planes gliding smoothly */}
      <g transform={`scale(${size / 36})`}>
        <rect
          x="8.5"
          y="10.5"
          width="19"
          height="15"
          rx="4.2"
          fill="none"
          stroke="rgba(255,255,255,0.52)"
          strokeWidth="1.6"
        />
        <line
          x1="12.6"
          y1="13.5"
          x2="12.6"
          y2="22.5"
          stroke="#C6FF66"
          strokeWidth="1.8"
          strokeLinecap="round"
        />
        <circle cx="20.4" cy="18" r="3.4" fill="#FFFFFF" />
        <circle cx="20.4" cy="18" r="1.4" fill="#4347C7" />
      </g>
      <path d={innerRim} fill="none" stroke={`url(#${sheenId})`} strokeWidth="1" />
    </svg>
  );
}
