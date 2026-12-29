import { RotateCcw, SlidersHorizontal } from "lucide-react";
import { G2Surface } from "../ui/G2Surface";
import { IconHalo } from "../ui/IconHalo";
import { TactileSlider } from "../ui/TactileSlider";
import { DEFAULT_ZONE_CONFIG, type ZoneConfig } from "../types";

interface ZoneControlsCardProps {
  zoneConfig: ZoneConfig;
  configError: string | null;
  onZoneConfigChange: (next: ZoneConfig) => void;
}

export function ZoneControlsCard({
  zoneConfig,
  configError,
  onZoneConfigChange,
}: ZoneControlsCardProps) {
  const patch = (partial: Partial<ZoneConfig>) => {
    onZoneConfigChange({ ...zoneConfig, ...partial });
  };

  const reset = () => {
    onZoneConfigChange({ ...DEFAULT_ZONE_CONFIG });
  };

  return (
    <G2Surface radius={24} smoothing={0.6} className="bento-card module-card">
      <div className="card-header">
        <div className="card-title-row">
          <IconHalo tone="lime" size={38}>
            <SlidersHorizontal size={16} strokeWidth={2} aria-hidden="true" />
          </IconHalo>
          <div>
            <h2 className="card-title">Layout geometry</h2>
            <p className="card-subtitle">Millimeter perimeter &amp; neutral box</p>
          </div>
        </div>

        <button
          type="button"
          className="icon-action-btn"
          onClick={reset}
          title="Reset default zone geometry"
          aria-label="Reset default zone geometry"
        >
          <RotateCcw size={14} strokeWidth={2} aria-hidden="true" />
        </button>
      </div>

      <div className="sliders-stack">
        <TactileSlider
          label="Left rail"
          value={zoneConfig.left_rail_mm}
          min={0}
          max={28}
          step={0.5}
          tickCount={5}
          formatValue={(v) => `${v.toFixed(1)} mm`}
          hint="Brightness strip width"
          onChange={(v) => patch({ left_rail_mm: v })}
        />
        <TactileSlider
          label="Right rail"
          value={zoneConfig.right_rail_mm}
          min={0}
          max={28}
          step={0.5}
          tickCount={5}
          formatValue={(v) => `${v.toFixed(1)} mm`}
          hint="Volume strip width"
          onChange={(v) => patch({ right_rail_mm: v })}
        />
        <TactileSlider
          label="Top rail"
          value={zoneConfig.top_rail_mm}
          min={0}
          max={24}
          step={0.5}
          tickCount={5}
          formatValue={(v) => `${v.toFixed(1)} mm`}
          hint="Media timeline scrubber height"
          onChange={(v) => patch({ top_rail_mm: v })}
        />
        <TactileSlider
          label="Neutral center"
          value={Math.round(zoneConfig.neutral_center_ratio * 100)}
          min={20}
          max={85}
          step={1}
          tickCount={6}
          formatValue={(v) => `${Math.round(v)}%`}
          hint="Pure relative pointing safe box"
          onChange={(v) => patch({ neutral_center_ratio: v / 100 })}
        />
      </div>

      {configError && (
        <p className="config-error" role="alert">
          {configError}
        </p>
      )}
    </G2Surface>
  );
}
