import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";

export interface SegmentOption<T extends string> {
  id: T;
  label: string;
}

interface SegmentedPillProps<T extends string> {
  options: SegmentOption<T>[];
  value: T;
  onChange: (next: T) => void;
  ariaLabel: string;
  role?: "tablist" | "group";
  size?: "sm" | "md";
  fullWidth?: boolean;
  className?: string;
}

/**
 * Spring sliding segmented pill where one solid accent thumb glides physically
 * behind the active label via GPU-composited `transform: translateX(...) scaleX(...)`.
 */
export function SegmentedPill<T extends string>({
  options,
  value,
  onChange,
  ariaLabel,
  role = "group",
  size = "md",
  fullWidth = false,
  className = "",
}: SegmentedPillProps<T>) {
  const containerRef = useRef<HTMLDivElement>(null);
  const btnRefs = useRef<Map<T, HTMLButtonElement>>(new Map());
  const [thumb, setThumb] = useState<{ x: number; w: number; ready: boolean }>({
    x: 0,
    w: 0,
    ready: false,
  });

  const measure = useCallback(() => {
    const container = containerRef.current;
    const activeBtn = btnRefs.current.get(value);
    if (!container || !activeBtn) return;
    const cRect = container.getBoundingClientRect();
    const bRect = activeBtn.getBoundingClientRect();
    setThumb({
      x: bRect.left - cRect.left,
      w: bRect.width,
      ready: true,
    });
  }, [value]);

  useLayoutEffect(() => {
    measure();
  }, [measure, options.length]);

  useEffect(() => {
    const container = containerRef.current;
    if (!container) return;
    const ro = new ResizeObserver(measure);
    ro.observe(container);
    return () => ro.disconnect();
  }, [measure]);

  return (
    <div
      ref={containerRef}
      role={role}
      aria-label={ariaLabel}
      className={`seg-pill seg-pill-${size} ${fullWidth ? "is-full" : ""} ${className}`.trim()}
    >
      <span
        className={`seg-pill-thumb ${thumb.ready ? "is-ready" : ""}`}
        aria-hidden="true"
        style={{
          width: `${Math.max(1, thumb.w)}px`,
          transform: `translate3d(${thumb.x}px, 0, 0)`,
        }}
      />
      {options.map((opt) => {
        const active = opt.id === value;
        return (
          <button
            key={opt.id}
            ref={(el) => {
              if (el) btnRefs.current.set(opt.id, el);
              else btnRefs.current.delete(opt.id);
            }}
            type="button"
            role={role === "tablist" ? "tab" : undefined}
            aria-selected={role === "tablist" ? active : undefined}
            aria-pressed={role === "group" ? active : undefined}
            className={`seg-pill-btn ${active ? "is-active" : ""}`}
            onClick={() => onChange(opt.id)}
          >
            {opt.label}
          </button>
        );
      })}
    </div>
  );
}
