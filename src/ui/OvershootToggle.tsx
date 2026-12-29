import { useId } from "react";

interface OvershootToggleProps {
  checked: boolean;
  onChange: (next: boolean) => void;
  label: string;
  description?: string;
}

/**
 * Accessible toggle switch animated with an exact underdamped spring curve
 * (`stiffness: 500, damping: 24, mass: 0.9`) on GPU-composited `transform`.
 */
export function OvershootToggle({
  checked,
  onChange,
  label,
  description,
}: OvershootToggleProps) {
  const id = useId();
  return (
    <label htmlFor={id} className="toggle-row">
      <span className="toggle-copy">
        <span className="toggle-label">{label}</span>
        {description && <span className="toggle-desc">{description}</span>}
      </span>
      <span className="overshoot-switch">
        <input
          id={id}
          type="checkbox"
          role="switch"
          checked={checked}
          onChange={(e) => onChange(e.target.checked)}
          className="overshoot-switch-input"
        />
        <span className="overshoot-switch-track" aria-hidden="true">
          <span className="overshoot-switch-thumb" />
        </span>
      </span>
    </label>
  );
}
