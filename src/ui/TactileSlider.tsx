import { useId, useRef, useState, type KeyboardEvent, type PointerEvent } from "react";
import { tactileAudio } from "../audio/sfx";

interface TactileSliderProps {
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  formatValue: (value: number) => string;
  hint?: string;
  tickCount?: number;
  onChange: (value: number) => void;
}

function clampAndStep(raw: number, min: number, max: number, step: number): number {
  const clamped = Math.min(Math.max(raw, min), max);
  const snapped = min + Math.round((clamped - min) / step) * step;
  const decimals = (step.toString().split(".")[1] ?? "").length;
  return parseFloat(Math.min(Math.max(snapped, min), max).toFixed(decimals));
}

/**
 * Custom physical-feeling tactile pill slider replacing native `<input type="range">`.
 * Features a 10px solid track, subtle detent tick marks, elevated scaling thumb,
 * tabular-nums value badge, full pointer-capture drag, keyboard accessibility,
 * and procedural audio ticks when crossing discrete steps.
 */
export function TactileSlider({
  label,
  value,
  min,
  max,
  step,
  formatValue,
  hint,
  tickCount = 5,
  onChange,
}: TactileSliderProps) {
  const id = useId();
  const trackRef = useRef<HTMLDivElement>(null);
  const [dragging, setDragging] = useState(false);
  const lastStepRef = useRef<number>(Math.round((value - min) / step));

  const span = Math.max(max - min, 0.0001);
  const norm = Math.min(Math.max((value - min) / span, 0), 1);

  const commitFromClientX = (clientX: number, emitAudio: boolean) => {
    const track = trackRef.current;
    if (!track) return;
    const rect = track.getBoundingClientRect();
    const ratio = Math.min(Math.max((clientX - rect.left) / Math.max(rect.width, 1), 0), 1);
    const next = clampAndStep(min + ratio * span, min, max, step);
    const nextStep = Math.round((next - min) / step);
    if (next !== value) {
      if (emitAudio && nextStep !== lastStepRef.current) {
        lastStepRef.current = nextStep;
        tactileAudio.playDetentTick(ratio);
      }
      onChange(next);
    }
  };

  const handlePointerDown = (e: PointerEvent<HTMLDivElement>) => {
    e.preventDefault();
    e.currentTarget.setPointerCapture(e.pointerId);
    e.currentTarget.focus();
    setDragging(true);
    lastStepRef.current = Math.round((value - min) / step);
    commitFromClientX(e.clientX, true);
  };

  const handlePointerMove = (e: PointerEvent<HTMLDivElement>) => {
    if (!dragging) return;
    commitFromClientX(e.clientX, true);
  };

  const handlePointerUp = (e: PointerEvent<HTMLDivElement>) => {
    if (!dragging) return;
    if (e.currentTarget.hasPointerCapture(e.pointerId)) {
      e.currentTarget.releasePointerCapture(e.pointerId);
    }
    setDragging(false);
  };

  const handleKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    let delta = 0;
    if (e.key === "ArrowRight" || e.key === "ArrowUp") delta = step;
    else if (e.key === "ArrowLeft" || e.key === "ArrowDown") delta = -step;
    else if (e.key === "PageUp") delta = step * 5;
    else if (e.key === "PageDown") delta = -step * 5;
    else if (e.key === "Home") {
      e.preventDefault();
      if (value !== min) {
        tactileAudio.playDetentTick(0);
        onChange(min);
      }
      return;
    } else if (e.key === "End") {
      e.preventDefault();
      if (value !== max) {
        tactileAudio.playDetentTick(1);
        onChange(max);
      }
      return;
    }
    if (delta !== 0) {
      e.preventDefault();
      const next = clampAndStep(value + delta, min, max, step);
      if (next !== value) {
        tactileAudio.playDetentTick((next - min) / span);
        onChange(next);
      }
    }
  };

  const ticks = Array.from({ length: Math.max(2, tickCount) }, (_, i) =>
    (i / (Math.max(2, tickCount) - 1)) * 100
  );

  return (
    <div className={`tactile-slider-row ${dragging ? "is-dragging" : ""}`}>
      <div className="slider-label-line">
        <span id={id} className="slider-label">
          {label}
        </span>
        <span className="slider-value-badge tabular">{formatValue(value)}</span>
      </div>

      <div
        ref={trackRef}
        role="slider"
        tabIndex={0}
        aria-labelledby={id}
        aria-valuemin={min}
        aria-valuemax={max}
        aria-valuenow={value}
        aria-valuetext={formatValue(value)}
        className="tactile-slider-hitbox"
        onPointerDown={handlePointerDown}
        onPointerMove={handlePointerMove}
        onPointerUp={handlePointerUp}
        onPointerCancel={handlePointerUp}
        onKeyDown={handleKeyDown}
      >
        <div className="tactile-slider-track">
          <div className="tactile-slider-ticks" aria-hidden="true">
            {ticks.map((pct, i) => (
              <span key={i} className="tactile-slider-tick" style={{ left: `${pct}%` }} />
            ))}
          </div>
          <div
            className="tactile-slider-fill"
            style={{ transform: `scaleX(${norm})` }}
            aria-hidden="true"
          />
        </div>

        <div
          className="tactile-slider-thumb-anchor"
          style={{ left: `${norm * 100}%` }}
          aria-hidden="true"
        >
          <span className="tactile-slider-thumb" />
        </div>
      </div>

      {hint && <span className="slider-hint">{hint}</span>}
    </div>
  );
}
