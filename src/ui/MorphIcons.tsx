/**
 * Shared-geometry stateful morphing vector icons (zero abrupt icon swaps).
 */

interface MorphPlayPauseProps {
  paused: boolean;
  size?: number;
}

/** Smoothly morphs between Pause bars (active) and Play triangle (paused). */
export function MorphPlayPause({ paused, size = 14 }: MorphPlayPauseProps) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      className={`morph-icon morph-play-pause ${paused ? "is-paused" : "is-playing"}`}
      aria-hidden="true"
    >
      <rect className="morph-bar morph-bar-l" x="6.5" y="5" width="3.8" height="14" rx="1.6" fill="currentColor" />
      <rect className="morph-bar morph-bar-r" x="13.7" y="5" width="3.8" height="14" rx="1.6" fill="currentColor" />
      <path
        className="morph-tri"
        d="M8 5.4c0-.9 1-1.45 1.8-.98l10.2 6.08a1.15 1.15 0 0 1 0 1.98l-10.2 6.08c-.8.47-1.8-.08-1.8-.98V5.4Z"
        fill="currentColor"
      />
    </svg>
  );
}

interface MorphVolumeIconProps {
  level: number; // 0..=1
  size?: number;
}

/** Volume icon whose acoustic arcs stroke in and out smoothly with level. */
export function MorphVolumeIcon({ level, size = 16 }: MorphVolumeIconProps) {
  const muted = level <= 0.01;
  const low = level > 0.01;
  const high = level >= 0.52;

  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="2.1"
      strokeLinecap="round"
      strokeLinejoin="round"
      className="morph-icon"
      aria-hidden="true"
    >
      <polygon points="11 5 6 9 2.5 9 2.5 15 6 15 11 19 11 5" fill="currentColor" fillOpacity="0.16" />
      <path
        d="M15.4 8.6a5 5 0 0 1 0 6.8"
        className={`morph-arc ${low ? "is-on" : ""}`}
        pathLength={1}
      />
      <path
        d="M18.9 5.3a9.6 9.6 0 0 1 0 13.4"
        className={`morph-arc ${high ? "is-on" : ""}`}
        pathLength={1}
      />
      <path
        d="M16 9l5 6m0-6-5 6"
        className={`morph-mute-x ${muted ? "is-on" : ""}`}
        pathLength={1}
      />
    </svg>
  );
}

interface MorphChevronProps {
  open: boolean;
  size?: number;
}

/** Mechanical 180-degree chevron synced with Ease-Out Resize accordions. */
export function MorphChevron({ open, size = 16 }: MorphChevronProps) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="2.2"
      strokeLinecap="round"
      strokeLinejoin="round"
      className={`morph-chevron ${open ? "is-open" : ""}`}
      aria-hidden="true"
    >
      <path d="m6 9 6 6 6-6" />
    </svg>
  );
}
