import { LocateFixed } from "lucide-react";
import { G2Surface } from "../ui/G2Surface";
import { OvershootToggle } from "../ui/OvershootToggle";
import type { AnchorConfig, AnchorMappingMode } from "../types";

interface AnchorCursorCardProps {
  anchorConfig: AnchorConfig;
  configError: string | null;
  onAnchorConfigChange: (next: AnchorConfig) => void;
}

const MAPPING_MODES: { id: AnchorMappingMode; label: string }[] = [
  { id: "ContinuousInset", label: "Continuous" },
  { id: "QuadrantSnap", label: "4 Corners" },
];

export function AnchorCursorCard({
  anchorConfig,
  configError,
  onAnchorConfigChange,
}: AnchorCursorCardProps) {
  const patch = (partial: Partial<AnchorConfig>) => {
    onAnchorConfigChange({ ...anchorConfig, ...partial });
  };

  const cooldownPct = ((anchorConfig.lift_cooldown_ms - 200) / (900 - 200)) * 100;
  const confirmPct = ((anchorConfig.confirm_delay_ms - 0) / 80) * 100;

  return (
    <G2Surface radius={22} smoothing={0.6} className="bento-card">
      <div className="card-header">
        <div className="card-title-row">
          <span className="icon-badge icon-primary">
            <LocateFixed size={15} strokeWidth={2} aria-hidden="true" />
          </span>
          <div>
            <h2 className="card-title">Anchor cursor</h2>
            <p className="card-subtitle">Teleport then glide relatively</p>
          </div>
        </div>
      </div>

      <OvershootToggle
        label="Anchor cursor"
        description="Jump to outer quadrant on fresh touchdown"
        checked={anchorConfig.enabled}
        onChange={(enabled) => patch({ enabled })}
      />

      <div className="mapping-row">
        <span className="mapping-label">Mapping mode</span>
        <div className="mapping-segment" role="group" aria-label="Anchor mapping mode">
          {MAPPING_MODES.map((m) => (
            <button
              key={m.id}
              type="button"
              className={`mapping-btn ${anchorConfig.mapping_mode === m.id ? "is-selected" : ""}`}
              aria-pressed={anchorConfig.mapping_mode === m.id}
              onClick={() => patch({ mapping_mode: m.id })}
            >
              {m.label}
            </button>
          ))}
        </div>
      </div>

      <div className="sliders-stack">
        <div className="slider-row">
          <div className="slider-label-line">
            <label htmlFor="anchor-cooldown-ms" className="slider-label">
              Lift cooldown
            </label>
            <span className="slider-value tabular">
              {anchorConfig.lift_cooldown_ms} ms
            </span>
          </div>
          <input
            id="anchor-cooldown-ms"
            type="range"
            min={200}
            max={900}
            step={10}
            value={anchorConfig.lift_cooldown_ms}
            style={{ ["--slider-pct" as string]: `${cooldownPct}%` }}
            onChange={(e) => patch({ lift_cooldown_ms: parseInt(e.target.value, 10) })}
            className="glide-slider"
          />
          <span className="slider-hint">Brief re-touches stay relative</span>
        </div>

        <div className="slider-row">
          <div className="slider-label-line">
            <label htmlFor="anchor-confirm-ms" className="slider-label">
              Confirm delay
            </label>
            <span className="slider-value tabular">
              {anchorConfig.confirm_delay_ms} ms
            </span>
          </div>
          <input
            id="anchor-confirm-ms"
            type="range"
            min={0}
            max={80}
            step={5}
            value={anchorConfig.confirm_delay_ms}
            style={{ ["--slider-pct" as string]: `${confirmPct}%` }}
            onChange={(e) => patch({ confirm_delay_ms: parseInt(e.target.value, 10) })}
            className="glide-slider"
          />
          <span className="slider-hint">Prevents 2-finger scroll misfires</span>
        </div>
      </div>

      {configError && (
        <p className="config-error" role="alert">
          {configError}
        </p>
      )}

      <div className="toggle-divider" />

      <div className="toggles-stack">
        <OvershootToggle
          label="Warp indicator"
          description="Show compact mini-zone HUD pill on warp"
          checked={anchorConfig.show_warp_indicator}
          onChange={(show_warp_indicator) => patch({ show_warp_indicator })}
        />
        <OvershootToggle
          label="Anchor haptic"
          description="Subtle Taptic tap when cursor warps"
          checked={anchorConfig.haptic_on_warp}
          onChange={(haptic_on_warp) => patch({ haptic_on_warp })}
        />
      </div>
    </G2Surface>
  );
}
