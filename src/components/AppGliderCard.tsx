import { AppWindow, Eye } from "lucide-react";
import { G2Surface } from "../ui/G2Surface";
import { OvershootToggle } from "../ui/OvershootToggle";
import type { GliderConfig, ZoneConfig } from "../types";

interface AppGliderCardProps {
  gliderConfig: GliderConfig;
  zoneConfig: ZoneConfig;
  runningAppCount: number;
  onGliderConfigChange: (next: GliderConfig) => void;
  onZoneConfigChange: (next: ZoneConfig) => void;
  onPreviewGlider: () => void;
}

export function AppGliderCard({
  gliderConfig,
  zoneConfig,
  runningAppCount,
  onGliderConfigChange,
  onZoneConfigChange,
  onPreviewGlider,
}: AppGliderCardProps) {
  const heightPct = ((zoneConfig.bottom_safe_mm - 8) / (20 - 8)) * 100;
  const guardPct = ((zoneConfig.bottom_corner_guard_mm - 10) / (28 - 10)) * 100;

  return (
    <G2Surface radius={22} smoothing={0.6} className="bento-card">
      <div className="card-header">
        <div className="card-title-row">
          <span className="icon-badge icon-bronze">
            <AppWindow size={15} strokeWidth={2} aria-hidden="true" />
          </span>
          <div>
            <h2 className="card-title">App glider</h2>
            <p className="card-subtitle">Bottom taskbar switcher</p>
          </div>
        </div>

        <span className="app-count-pill tabular">
          {runningAppCount} {runningAppCount === 1 ? "app" : "apps"}
        </span>
      </div>

      <OvershootToggle
        label="App glider"
        description="Slide horizontally along bottom center strip"
        checked={gliderConfig.enabled}
        onChange={(enabled) => onGliderConfigChange({ ...gliderConfig, enabled })}
      />

      <div className="sliders-stack glider-sliders">
        <div className="slider-row">
          <div className="slider-label-line">
            <label htmlFor="glider-height-mm" className="slider-label">
              Glider height
            </label>
            <span className="slider-value tabular">
              {zoneConfig.bottom_safe_mm.toFixed(1)} mm
            </span>
          </div>
          <input
            id="glider-height-mm"
            type="range"
            min={8}
            max={20}
            step={0.5}
            value={Math.min(Math.max(zoneConfig.bottom_safe_mm, 8), 20)}
            style={{ ["--slider-pct" as string]: `${Math.min(Math.max(heightPct, 0), 100)}%` }}
            onChange={(e) =>
              onZoneConfigChange({
                ...zoneConfig,
                bottom_safe_mm: parseFloat(e.target.value),
              })
            }
            className="glide-slider"
          />
        </div>

        <div className="slider-row">
          <div className="slider-label-line">
            <label htmlFor="glider-corner-guard-mm" className="slider-label">
              Corner guard
            </label>
            <span className="slider-value tabular">
              {zoneConfig.bottom_corner_guard_mm.toFixed(1)} mm
            </span>
          </div>
          <input
            id="glider-corner-guard-mm"
            type="range"
            min={10}
            max={28}
            step={0.5}
            value={Math.min(Math.max(zoneConfig.bottom_corner_guard_mm, 10), 28)}
            style={{ ["--slider-pct" as string]: `${Math.min(Math.max(guardPct, 0), 100)}%` }}
            onChange={(e) =>
              onZoneConfigChange({
                ...zoneConfig,
                bottom_corner_guard_mm: parseFloat(e.target.value),
              })
            }
            className="glide-slider"
          />
        </div>
      </div>

      <div className="toggle-divider" />

      <div className="glider-footer-row">
        <OvershootToggle
          label="Item haptics"
          description="Tick on each app icon boundary"
          checked={gliderConfig.haptic_on_item_change}
          onChange={(haptic_on_item_change) =>
            onGliderConfigChange({ ...gliderConfig, haptic_on_item_change })
          }
        />

        <button
          type="button"
          className="preview-glider-btn"
          onClick={onPreviewGlider}
        >
          <Eye size={13} strokeWidth={2.2} aria-hidden="true" />
          <span>Preview</span>
        </button>
      </div>
    </G2Surface>
  );
}
