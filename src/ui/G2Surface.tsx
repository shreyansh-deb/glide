import { useEffect, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { buildG2SquirclePath } from "./g2";

interface G2SurfaceProps {
  radius: number;
  smoothing?: number;
  className?: string;
  style?: CSSProperties;
  /** Shows the subtle 1px G2 hairline SVG stroke (never uses CSS border). */
  rim?: boolean;
  /** Stroke width in CSS px. */
  rimWidth?: number;
  children: ReactNode;
}

export function G2Surface({
  radius,
  smoothing = 0.6,
  className = "",
  style,
  rim = true,
  rimWidth = 1,
  children,
}: G2SurfaceProps) {
  const ref = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState({ width: 0, height: 0 });

  useEffect(() => {
    const el = ref.current;
    if (!el) return;

    const update = (w: number, h: number) => {
      const rw = Math.round(w * 2) / 2;
      const rh = Math.round(h * 2) / 2;
      setSize((prev) =>
        prev.width === rw && prev.height === rh ? prev : { width: rw, height: rh }
      );
    };

    const rect = el.getBoundingClientRect();
    update(rect.width, rect.height);

    const observer = new ResizeObserver((entries) => {
      for (const entry of entries) {
        const box = entry.borderBoxSize?.[0];
        if (box) {
          update(box.inlineSize, box.blockSize);
        } else {
          update(entry.contentRect.width, entry.contentRect.height);
        }
      }
    });
    observer.observe(el);
    return () => observer.disconnect();
  }, []);

  const hasSize = size.width > 1 && size.height > 1;
  const clipPathD = hasSize
    ? buildG2SquirclePath(size.width, size.height, radius, smoothing, 0)
    : "";
  const strokePathD = hasSize
    ? buildG2SquirclePath(size.width, size.height, Math.max(0, radius - 0.5), smoothing, 0.5)
    : "";

  return (
    <div
      ref={ref}
      className={`g2-surface ${className}`}
      style={{
        ...style,
        clipPath: clipPathD ? `path("${clipPathD}")` : undefined,
        WebkitClipPath: clipPathD ? `path("${clipPathD}")` : undefined,
        borderRadius: !hasSize ? `${radius}px` : undefined,
      }}
    >
      {children}
      {rim && hasSize && strokePathD && (
        <svg
          className="g2-rim-overlay"
          viewBox={`0 0 ${size.width} ${size.height}`}
          width={size.width}
          height={size.height}
          preserveAspectRatio="none"
          aria-hidden="true"
        >
          <path
            d={strokePathD}
            fill="none"
            stroke="var(--rim-hairline)"
            strokeWidth={rimWidth}
          />
        </svg>
      )}
    </div>
  );
}
