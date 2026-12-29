import { CheckCircle2, ShieldAlert } from "lucide-react";
import { G2Surface } from "../ui/G2Surface";
import type { PermissionStatus } from "../types";

interface PermissionBannerProps {
  status: PermissionStatus;
  onRequestGrant: () => void;
}

/**
 * Clean 3-column Accessibility trust banner shown on macOS until permission is granted.
 */
export function PermissionBanner({ status, onRequestGrant }: PermissionBannerProps) {
  if (status.platform !== "macos") {
    return null;
  }

  if (status.accessibility_granted) {
    return null;
  }

  return (
    <G2Surface radius={18} smoothing={0.6} className="permission-banner">
      <div className="permission-icon" aria-hidden="true">
        {status.accessibility_granted ? (
          <CheckCircle2 size={18} strokeWidth={2.1} />
        ) : (
          <ShieldAlert size={18} strokeWidth={2.1} />
        )}
      </div>

      <div className="permission-copy">
        <span className="permission-title">Accessibility permission</span>
        <span className="permission-desc">
          Required to freeze the cursor while sliding edge rails and send media scrub steps
        </span>
      </div>

      <button
        type="button"
        className="permission-grant-btn"
        onClick={onRequestGrant}
      >
        Grant
      </button>
    </G2Surface>
  );
}
