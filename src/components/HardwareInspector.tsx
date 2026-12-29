import { Cpu } from "lucide-react";
import { Accordion } from "../ui/Accordion";
import { G2Surface } from "../ui/G2Surface";
import type { DeviceInfo } from "../types";

interface HardwareInspectorProps {
  deviceInfo: DeviceInfo;
}

export function HardwareInspector({ deviceInfo }: HardwareInspectorProps) {
  const dims = deviceInfo.dimensions_mm;

  return (
    <G2Surface radius={22} smoothing={0.6} className="bento-card inspector-card">
      <Accordion
        title="Hardware inspector"
        subtitle={deviceInfo.connected ? "Descriptor cached" : "Awaiting HID packet"}
        icon={<Cpu size={15} strokeWidth={2} aria-hidden="true" />}
      >
        <dl className="inspector-grid">
          <div className="inspector-row">
            <dt>Backend</dt>
            <dd>{deviceInfo.backend}</dd>
          </div>
          <div className="inspector-row">
            <dt>Dimensions</dt>
            <dd className="tabular">
              {dims.width_mm.toFixed(1)} × {dims.height_mm.toFixed(1)} mm{" "}
              <span className={`meta-chip ${dims.is_estimated ? "is-warn" : "is-good"}`}>
                {dims.is_estimated ? "Estimated" : "Physical HID"}
              </span>
            </dd>
          </div>
          <div className="inspector-row">
            <dt>Max contacts</dt>
            <dd className="tabular">
              {deviceInfo.max_contacts > 0 ? deviceInfo.max_contacts : "—"}
            </dd>
          </div>
          <div className="inspector-row inspector-path">
            <dt>Device path</dt>
            <dd title={deviceInfo.device_name}>{deviceInfo.device_name}</dd>
          </div>
          {deviceInfo.diagnostic_hint && (
            <div className="inspector-note">{deviceInfo.diagnostic_hint}</div>
          )}
        </dl>
      </Accordion>
    </G2Surface>
  );
}
