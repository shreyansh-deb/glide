import { Activity, AppWindow, Crosshair, Hand, Lock, ShieldAlert } from "lucide-react";
import { G2Surface } from "../ui/G2Surface";
import { ZONE_LABELS, type GliderTelemetry, type RailTelemetry } from "../types";
import type { TelemetrySnapshot } from "../hooks/useTelemetry";

interface TelemetryCardProps {
  snapshot: TelemetrySnapshot;
  railTelemetry: RailTelemetry;
  gliderTelemetry: GliderTelemetry;
}

export function TelemetryCard({
  snapshot,
  railTelemetry,
  gliderTelemetry,
}: TelemetryCardProps) {
  const { activeCount, palmCount, hz, primary, scanTime } = snapshot;
  const gliderActive = gliderTelemetry.phase === "Active";
  const gliderArmed = gliderTelemetry.phase === "Armed";

  return (
    <G2Surface radius={22} smoothing={0.6} className="bento-card">
      <div className="card-header">
        <div className="card-title-row">
          <span className="icon-badge icon-primary">
            <Activity size={15} strokeWidth={2} aria-hidden="true" />
          </span>
          <div>
            <h2 className="card-title">Live telemetry</h2>
            <p className="card-subtitle">Real-time frame stream</p>
          </div>
        </div>

        {/* Diagonal Badge Pop triggered whenever contact count changes */}
        <div
          key={activeCount}
          className={`count-badge tabular ${activeCount > 0 ? "has-contacts badge-pop" : ""}`}
          aria-label={`Active contacts: ${activeCount}`}
        >
          {activeCount}
        </div>
      </div>

      {(gliderActive || gliderArmed) ? (
        <div
          className={`lock-status-banner ${gliderTelemetry.cancelHover ? "is-cancel" : "is-glider"}`}
          role="status"
        >
          <AppWindow size={13} strokeWidth={2.2} aria-hidden="true" />
          <span>
            {gliderTelemetry.cancelHover
              ? "Cancel hover · Release to dismiss"
              : gliderActive
                ? `App glider · ${gliderTelemetry.selectedAppName ?? "Selecting"}`
                : "Armed · App glider · Cursor frozen"}
          </span>
        </div>
      ) : railTelemetry.cursorFrozen ? (
        <div className="lock-status-banner" role="status">
          <Lock size={13} strokeWidth={2.2} aria-hidden="true" />
          <span>
            {railTelemetry.phase === "Active"
              ? `Locked · ${railTelemetry.rail ?? "Rail"} · Cursor frozen`
              : `Armed · ${railTelemetry.rail ?? "Rail"} · Cursor frozen`}
          </span>
        </div>
      ) : null}

      <div className="stat-grid">
        <div className="stat-tile">
          <span className="stat-label">Sample rate</span>
          <span className="stat-value tabular">
            {hz > 0.5 ? `${hz.toFixed(1)} Hz` : "0.0 Hz"}
          </span>
        </div>

        <div className="stat-tile">
          <span className="stat-label">Frame seq</span>
          <span className="stat-value tabular">
            {scanTime > 0 ? `${scanTime}` : "—"}
          </span>
        </div>

        <div className="stat-tile stat-wide">
          <span className="stat-label">
            <Crosshair size={12} strokeWidth={2} aria-hidden="true" />
            Primary finger
          </span>
          <span className="stat-value tabular">
            {primary
              ? `${primary.x_mm.toFixed(1)} mm, ${primary.y_mm.toFixed(1)} mm`
              : "No contact"}
          </span>
          <span className="stat-meta tabular">
            {primary
              ? `ID ${primary.id} · ${primary.width_mm > 0 ? `${primary.width_mm.toFixed(1)} × ${primary.height_mm.toFixed(1)} mm` : "size unreported"}`
              : "Touch deck to inspect coordinates"}
          </span>
        </div>

        <div className="stat-tile stat-wide">
          <span className="stat-label">
            {primary && !primary.confidence ? (
              <ShieldAlert size={12} strokeWidth={2} aria-hidden="true" />
            ) : (
              <Hand size={12} strokeWidth={2} aria-hidden="true" />
            )}
            Active zone
          </span>
          <div className="zone-readout-row">
            <span className="stat-value">
              {primary ? ZONE_LABELS[primary.zone] : "Idle"}
            </span>
            {palmCount > 0 && (
              <span className="palm-chip tabular">
                {palmCount} palm
              </span>
            )}
          </div>
        </div>
      </div>
    </G2Surface>
  );
}
