import { RotateCcw, SlidersHorizontal } from "lucide-react";
import { G2Surface } from "../ui/G2Surface";
import { OvershootToggle } from "../ui/OvershootToggle";
import { DEFAULT_ZONE_CONFIG, type ZoneConfig } from "../types";

interface ZoneControlsCardProps {
  zoneConfig: ZoneConfig;
  configError: string | null;
  onZoneConfigChange: (next: ZoneConfig) => void;
  showZones: boolean;
  onShowZonesChange: (next: boolean) => void;
  showTrails: boolean;
  onShowTrailsChange: (next: boolean) => void;
  simulatorEnabled: boolean;
  onSimulatorEnabledChange: (next: boolean) => void;
}

export function ZoneControlsCard({
  zoneConfig,
  configError,
  onZoneConfigChange,
  showZones,
  onShowZonesChange,
  showTrails,
  onShowTrailsChange,
  simulatorEnabled,
  onSimulatorEnabledChange,
}: ZoneControlsCardProps) {
  const patch = (partial: Partial<ZoneConfig>) => {
    onZoneConfigChange({ ...zoneConfig, ...partial });
  };

  const reset = () => {
    onZoneConfigChange({ ...DEFAULT_ZONE_CONFIG });
  };

  return (
    <G2Surface radius={22} smoothing={0.6} className="bento-card">
      <div className="card-header">
        <div className="card-title-row">
          <span className="icon-badge icon-lime">
            <SlidersHorizontal size={15} strokeWidth={2} aria-hidden="true" />
          </span>
          <div>
            <h2 className="card-title">Zone geometry</h2>
            <p className="card-subtitle">Millimeter boundaries</p>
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
        <SliderRow
          id="left-rail-mm"
          label="Left rail"
          value={zoneConfig.left_rail_mm}
          min={0}
          max={28}
          step={0.5}
          unit="mm"
          onChange={(v) => patch({ left_rail_mm: v })}
        />
        <SliderRow
          id="right-rail-mm"
          label="Right rail"
          value={zoneConfig.right_rail_mm}
          min={0}
          max={28}
          step={0.5}
          unit="mm"
          onChange={(v) => patch({ right_rail_mm: v })}
        />
        <SliderRow
          id="top-rail-mm"
          label="Top rail"
          value={zoneConfig.top_rail_mm}
          min={0}
          max={24}
          step={0.5}
          unit="mm"
          onChange={(v) => patch({ top_rail_mm: v })}
        />
        <SliderRow
          id="neutral-center-pct"
          label="Neutral center"
          value={Math.round(zoneConfig.neutral_center_ratio * 100)}
          min={20}
          max={85}
          step={1}
          unit="%"
          onChange={(v) => patch({ neutral_center_ratio: v / 100 })}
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
          label="Zone overlays"
          description="Show rails, anchors, and neutral safe box"
          checked={showZones}
          onChange={onShowZonesChange}
        />
        <OvershootToggle
          label="Motion trails"
          description="Render fading 320 ms stroke history"
          checked={showTrails}
          onChange={onShowTrailsChange}
        />
        <OvershootToggle
          label="Virtual simulator"
          description="Drag on canvas to test touches with a pointer"
          checked={simulatorEnabled}
          onChange={onSimulatorEnabledChange}
        />
      </div>
    </G2Surface>
  );
}

interface SliderRowProps {
  id: string;
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  unit: string;
  onChange: (value: number) => void;
}

function SliderRow({
  id,
  label,
  value,
  min,
  max,
  step,
  unit,
  onChange,
}: SliderRowProps) {
  const pct = ((value - min) / Math.max(max - min, 0.001)) * 100;
  return (
    <div className="slider-row">
      <div className="slider-label-line">
        <label htmlFor={id} className="slider-label">
          {label}
        </label>
        <span className="slider-value tabular">
          {unit === "%" ? `${value}%` : `${value.toFixed(1)} ${unit}`}
        </span>
      </div>
      <input
        id={id}
        type="range"
        min={min}
        max={max}
        step={step}
        value={value}
        style={{ ["--slider-pct" as string]: `${pct}%` }}
        onChange={(e) => onChange(parseFloat(e.target.value))}
        className="glide-slider"
      />
    </div>
  );
}
