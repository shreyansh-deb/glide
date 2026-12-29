import { AppWindow, Eye } from "lucide-react";
import { G2Surface } from "../ui/G2Surface";
import { IconHalo } from "../ui/IconHalo";
import { OvershootToggle } from "../ui/OvershootToggle";
import { TactileSlider } from "../ui/TactileSlider";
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
  return (
    <G2Surface radius={24} smoothing={0.6} className="bento-card module-card">
      <div className="card-header">
        <div className="card-title-row">
          <IconHalo tone="bronze" size={38}>
            <AppWindow size={16} strokeWidth={2} aria-hidden="true" />
          </IconHalo>
          <div>
            <h2 className="card-title">App glider</h2>
            <p className="card-subtitle">
              Bottom taskbar switcher ·{" "}
              <span className="tabular">
                {runningAppCount} {runningAppCount === 1 ? "app" : "apps"}
              </span>
            </p>
          </div>
        </div>
        <OvershootToggle
          label=""
          checked={gliderConfig.enabled}
          onChange={(enabled) => onGliderConfigChange({ ...gliderConfig, enabled })}
        />
      </div>

      <div className="sliders-stack">
        <TactileSlider
          label="Glider height"
          value={Math.min(Math.max(zoneConfig.bottom_safe_mm, 8), 20)}
          min={8}
          max={20}
          step={0.5}
          tickCount={5}
          formatValue={(v) => `${v.toFixed(1)} mm`}
          hint="Bottom strip thickness"
          onChange={(bottom_safe_mm) => onZoneConfigChange({ ...zoneConfig, bottom_safe_mm })}
        />
        <TactileSlider
          label="Corner guard"
          value={Math.min(Math.max(zoneConfig.bottom_corner_guard_mm, 10), 28)}
          min={10}
          max={28}
          step={0.5}
          tickCount={5}
          formatValue={(v) => `${v.toFixed(1)} mm`}
          hint="Outer bottom palm-safe margin"
          onChange={(bottom_corner_guard_mm) =>
            onZoneConfigChange({ ...zoneConfig, bottom_corner_guard_mm })
          }
        />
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
          <span>Preview switcher</span>
        </button>
      </div>
    </G2Surface>
  );
}
