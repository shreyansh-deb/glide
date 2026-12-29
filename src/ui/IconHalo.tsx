import type { ReactNode } from "react";

/** Generates a smooth 8-lobe scalloped organic badge path centered inside a 48x48 viewBox. */
function buildScallopPath(lobes = 8, outerR = 22.5, innerR = 19.2, cx = 24, cy = 24): string {
  const steps = lobes * 2;
  const pts: Array<[number, number]> = [];
  for (let i = 0; i < steps; i++) {
    const angle = (i / steps) * Math.PI * 2 - Math.PI / 2;
    const r = i % 2 === 0 ? outerR : innerR;
    pts.push([cx + Math.cos(angle) * r, cy + Math.sin(angle) * r]);
  }
  const mid = (a: [number, number], b: [number, number]): [number, number] => [
    (a[0] + b[0]) * 0.5,
    (a[1] + b[1]) * 0.5,
  ];
  const firstMid = mid(pts[pts.length - 1], pts[0]);
  const segs: string[] = [`M ${firstMid[0].toFixed(2)} ${firstMid[1].toFixed(2)}`];
  for (let i = 0; i < pts.length; i++) {
    const curr = pts[i];
    const next = pts[(i + 1) % pts.length];
    const m = mid(curr, next);
    segs.push(`Q ${curr[0].toFixed(2)} ${curr[1].toFixed(2)} ${m[0].toFixed(2)} ${m[1].toFixed(2)}`);
  }
  segs.push("Z");
  return segs.join(" ");
}

const OUTER_SCALLOP = buildScallopPath(8, 23, 19.8);
const INNER_SCALLOP = buildScallopPath(8, 17.5, 15.1);

export type HaloTone = "accent" | "teal" | "blue" | "plum" | "bronze" | "lime" | "coral";

interface IconHaloProps {
  tone?: HaloTone;
  size?: number;
  children: ReactNode;
}

/**
 * Concentric organic 8-lobe scalloped icon badge with two soft tint layers
 * (`10%` and `20%` composited over the solid card fill — zero blur).
 */
export function IconHalo({ tone = "accent", size = 38, children }: IconHaloProps) {
  return (
    <span
      className={`icon-halo halo-${tone}`}
      style={{ width: size, height: size }}
    >
      <svg
        viewBox="0 0 48 48"
        width={size}
        height={size}
        className="icon-halo-svg"
        aria-hidden="true"
      >
        <path d={OUTER_SCALLOP} fill="currentColor" fillOpacity="0.11" />
        <path d={INNER_SCALLOP} fill="currentColor" fillOpacity="0.19" />
      </svg>
      <span className="icon-halo-fg">{children}</span>
    </span>
  );
}

interface ScallopedSwatchProps {
  color: string;
  label: string;
  selected: boolean;
  onClick: () => void;
}

/** Tactile 8-lobe scalloped swatch chip for selecting Glide's 5 accent palettes. */
export function ScallopedSwatch({
  color,
  label,
  selected,
  onClick,
}: ScallopedSwatchProps) {
  return (
    <button
      type="button"
      className={`accent-swatch-btn ${selected ? "is-selected" : ""}`}
      aria-pressed={selected}
      aria-label={`Accent palette: ${label}`}
      onClick={onClick}
      style={{ ["--swatch-color" as string]: color }}
    >
      <span className="accent-swatch-shape" aria-hidden="true">
        <svg viewBox="0 0 48 48" width="36" height="36">
          <path d={OUTER_SCALLOP} fill={color} fillOpacity={selected ? "0.28" : "0.14"} />
          <path d={INNER_SCALLOP} fill={color} />
        </svg>
      </span>
      <span className="accent-swatch-label">{label}</span>
    </button>
  );
}
