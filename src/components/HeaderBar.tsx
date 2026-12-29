import { Monitor, Moon, Power, Sparkles, Sun, Sunset } from "lucide-react";
import { BrandMark } from "../ui/BrandMark";
import { G2Surface } from "../ui/G2Surface";
import type { ActiveRuntimeStatus, AppView, DeviceInfo, ThemeId } from "../types";

interface HeaderBarProps {
  deviceInfo: DeviceInfo;
  hz: number;
  activeCount: number;
  simulatorEnabled: boolean;
  masterEnabled: boolean;
  onMasterEnabledChange: (next: boolean) => void;
  theme: ThemeId;
  onThemeChange: (next: ThemeId) => void;
  activeView: AppView;
  onViewChange: (view: AppView) => void;
  runtimeStatus: ActiveRuntimeStatus;
}

const THEME_ORDER: { id: ThemeId; label: string }[] = [
  { id: "oled", label: "OLED" },
  { id: "dark", label: "Dark" },
  { id: "dusk", label: "Dusk" },
  { id: "light", label: "Light" },
  { id: "system", label: "System" },
];

function hardwareLabel(deviceInfo: DeviceInfo): string {
  const b = deviceInfo.backend.toLowerCase();
  const n = deviceInfo.device_name.toLowerCase();
  if (b.includes("macos") || b.includes("multitouch") || n.includes("apple")) {
    return "Apple Force Touch";
  }
  if (b.includes("platform-win") || n.includes("precision")) {
    return "Precision Touchpad";
  }
  return "Trackpad";
}

function ThemeIcon({ theme }: { theme: ThemeId }) {
  switch (theme) {
    case "oled":
      return <Sparkles size={14} strokeWidth={2} aria-hidden="true" />;
    case "dark":
      return <Moon size={14} strokeWidth={2} aria-hidden="true" />;
    case "dusk":
      return <Sunset size={14} strokeWidth={2} aria-hidden="true" />;
    case "light":
      return <Sun size={14} strokeWidth={2} aria-hidden="true" />;
    case "system":
      return <Monitor size={14} strokeWidth={2} aria-hidden="true" />;
  }
}

export function HeaderBar({
  deviceInfo,
  hz,
  activeCount,
  simulatorEnabled,
  masterEnabled,
  onMasterEnabledChange,
  theme,
  onThemeChange,
  activeView,
  onViewChange,
  runtimeStatus,
}: HeaderBarProps) {
  const dims = deviceInfo.dimensions_mm;
  const currentIdx = THEME_ORDER.findIndex((t) => t.id === theme);
  const currentTheme = THEME_ORDER[currentIdx] ?? THEME_ORDER[0];
  const cycleTheme = () => {
    const next = THEME_ORDER[(currentIdx + 1) % THEME_ORDER.length];
    onThemeChange(next.id);
  };

  const statusLive = deviceInfo.connected || simulatorEnabled;
  const statusText = simulatorEnabled
    ? `Simulator · ${dims.width_mm.toFixed(0)} × ${dims.height_mm.toFixed(0)} mm`
    : deviceInfo.connected
      ? `${hardwareLabel(deviceInfo)} · ${dims.width_mm.toFixed(1)} × ${dims.height_mm.toFixed(1)} mm${hz > 1 ? ` · ${Math.round(hz)} Hz` : ""}`
      : "Waiting for touch input";

  const pausedLabel = !masterEnabled
    ? "Paused"
    : runtimeStatus.pause_state.matched_reason
      ? runtimeStatus.pause_state.matched_reason.replace(/^Paused for /, "Paused · ")
      : null;

  return (
    <header className="header-wrap">
      <G2Surface radius={22} smoothing={0.6} className="header-pill">
        <div className="header-brand">
          <BrandMark size={34} />
          <div className="header-title-stack">
            <h1 className="header-title">Glide</h1>
            <span className="header-subtitle">Spatial trackpad surface</span>
          </div>
        </div>

        <div className="header-center-group">
          <div className="view-switcher" role="tablist" aria-label="Workspace view">
            <button
              type="button"
              role="tab"
              aria-selected={activeView === "studio"}
              className={`view-tab-btn ${activeView === "studio" ? "is-active" : ""}`}
              onClick={() => onViewChange("studio")}
            >
              Studio
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={activeView === "system"}
              className={`view-tab-btn ${activeView === "system" ? "is-active" : ""}`}
              onClick={() => onViewChange("system")}
            >
              System
            </button>
          </div>

          {pausedLabel ? (
            <div className="header-pause-pill" role="status" aria-live="polite">
              <span className="pause-dot" aria-hidden="true" />
              <span>{pausedLabel}</span>
            </div>
          ) : (
            <div
              className={`status-pill ${statusLive ? "is-live" : ""} ${activeCount > 0 ? "is-active" : ""}`}
              role="status"
              aria-live="polite"
            >
              <span className="status-dot" aria-hidden="true" />
              <span className="status-label tabular">{statusText}</span>
            </div>
          )}
        </div>

        <div className="header-controls">
          <button
            type="button"
            className={`master-pill-btn ${masterEnabled ? "is-on" : "is-paused"}`}
            aria-pressed={masterEnabled}
            onClick={() => onMasterEnabledChange(!masterEnabled)}
            title={masterEnabled ? "Pause Glide controls" : "Resume Glide controls"}
          >
            <Power size={13} strokeWidth={2.2} aria-hidden="true" />
            <span>{masterEnabled ? "Active" : "Paused"}</span>
          </button>

          <button
            type="button"
            className="theme-cycle-btn"
            onClick={cycleTheme}
            aria-label={`Theme: ${currentTheme.label}. Click to cycle theme.`}
            title={`Theme: ${currentTheme.label} (click to cycle)`}
          >
            <ThemeIcon theme={theme} />
            <span>{currentTheme.label}</span>
          </button>
        </div>
      </G2Surface>
    </header>
  );
}
