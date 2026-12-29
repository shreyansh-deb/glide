import { AppWindow, Crosshair, Lock, ShieldAlert } from "lucide-react";
import { G2Surface } from "../ui/G2Surface";
import { ZONE_LABELS, type GliderTelemetry, type RailTelemetry } from "../types";
import type { TelemetrySnapshot } from "../hooks/useTelemetry";

interface TelemetryRibbonProps {
  snapshot: TelemetrySnapshot;
  railTelemetry: RailTelemetry;
  gliderTelemetry: GliderTelemetry;
  masterEnabled: boolean;
  anchorEnabled: boolean;
  pausedReason: string | null;
}

/**
 * Slim top Live Telemetry Ribbon sitting above the Trackpad Canvas inside a
 * single 100% solid G2 pill. Every live readout uses tabular-nums to eliminate jitter.
 */
export function TelemetryRibbon({
  snapshot,
  railTelemetry,
  gliderTelemetry,
  masterEnabled,
  anchorEnabled,
  pausedReason,
}: TelemetryRibbonProps) {
  const { activeCount, palmCount, hz, primary } = snapshot;

  const isFrozen = railTelemetry.cursorFrozen || gliderTelemetry.cursorFrozen;
  const gliderActive = gliderTelemetry.phase === "Active";

  const statusTone = !masterEnabled || pausedReason
    ? "is-coral"
    : isFrozen || gliderActive
      ? gliderTelemetry.cancelHover
        ? "is-coral"
        : gliderActive
          ? "is-bronze"
          : "is-accent"
      : "is-ready";

  const statusLabel = !masterEnabled
    ? "Paused"
    : pausedReason
      ? pausedReason
      : gliderTelemetry.cancelHover
        ? "Cancel hover"
        : gliderActive
          ? gliderTelemetry.selectedAppName ?? "App glider"
          : isFrozen
            ? `${railTelemetry.rail ?? "Rail"} locked`
            : anchorEnabled
              ? "Anchor ready"
              : "Relative";

  return (
    <G2Surface radius={20} smoothing={0.6} className="telemetry-ribbon">
      <div className="ribbon-left">
        <div
          key={activeCount}
          className={`ribbon-count tabular ${activeCount > 0 ? "has-contacts badge-pop" : ""}`}
          aria-label={`Active contacts: ${activeCount}`}
        >
          {activeCount}
        </div>
        <div className="ribbon-metric">
          <span className="ribbon-key">Rate</span>
          <span className="ribbon-val tabular">{hz > 0.5 ? `${hz.toFixed(0)} Hz` : "0 Hz"}</span>
        </div>
        <span className="ribbon-sep" aria-hidden="true" />
        <div className="ribbon-metric ribbon-coord">
          <span className="ribbon-key">
            <Crosshair size={11} strokeWidth={2} aria-hidden="true" />
            XY
          </span>
          <span className="ribbon-val tabular">
            {primary ? `${primary.x_mm.toFixed(1)}, ${primary.y_mm.toFixed(1)} mm` : "— , — mm"}
          </span>
        </div>
        <span className="ribbon-sep" aria-hidden="true" />
        <div className="ribbon-zone-chip">
          {primary ? (
            <>
              {!primary.confidence && (
                <ShieldAlert size={12} strokeWidth={2.2} className="zone-warn-ico" aria-hidden="true" />
              )}
              <span>{ZONE_LABELS[primary.zone]}</span>
            </>
          ) : (
            <span>Idle</span>
          )}
        </div>
        {palmCount > 0 && (
          <span className="palm-chip tabular">{palmCount} palm</span>
        )}
      </div>

      <div className={`ribbon-status-pill ${statusTone}`} role="status" aria-live="polite">
        {isFrozen && !gliderActive && <Lock size={11} strokeWidth={2.2} aria-hidden="true" />}
        {gliderActive && <AppWindow size={11} strokeWidth={2.2} aria-hidden="true" />}
        <span className="tabular">{statusLabel}</span>
      </div>
    </G2Surface>
  );
}
