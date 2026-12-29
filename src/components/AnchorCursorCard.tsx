import { LocateFixed } from "lucide-react";
import { G2Surface } from "../ui/G2Surface";
import { IconHalo } from "../ui/IconHalo";
import { OvershootToggle } from "../ui/OvershootToggle";
import { SegmentedPill } from "../ui/SegmentedPill";
import { TactileSlider } from "../ui/TactileSlider";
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

  return (
    <G2Surface radius={24} smoothing={0.6} className="bento-card module-card">
      <div className="card-header">
        <div className="card-title-row">
          <IconHalo tone="accent" size={38}>
            <LocateFixed size={16} strokeWidth={2} aria-hidden="true" />
          </IconHalo>
          <div>
            <h2 className="card-title">Anchor cursor</h2>
            <p className="card-subtitle">Teleport then glide relatively</p>
          </div>
        </div>
        <OvershootToggle
          label=""
          checked={anchorConfig.enabled}
          onChange={(enabled) => patch({ enabled })}
        />
      </div>

      <div className="mapping-row">
        <span className="mapping-label">Mapping mode</span>
        <SegmentedPill
          options={MAPPING_MODES}
          value={anchorConfig.mapping_mode}
          onChange={(mapping_mode) => patch({ mapping_mode })}
          ariaLabel="Anchor mapping mode"
          size="sm"
          fullWidth
        />
      </div>

      <div className="sliders-stack">
        <TactileSlider
          label="Lift cooldown"
          value={anchorConfig.lift_cooldown_ms}
          min={200}
          max={900}
          step={10}
          tickCount={5}
          formatValue={(v) => `${Math.round(v)} ms`}
          hint="Brief re-touches stay relative"
          onChange={(lift_cooldown_ms) => patch({ lift_cooldown_ms })}
        />
        <TactileSlider
          label="Confirm delay"
          value={anchorConfig.confirm_delay_ms}
          min={0}
          max={80}
          step={5}
          tickCount={5}
          formatValue={(v) => `${Math.round(v)} ms`}
          hint="Prevents 2-finger scroll misfires"
          onChange={(confirm_delay_ms) => patch({ confirm_delay_ms })}
        />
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
