import { Check, Info, ShieldAlert, X } from "lucide-react";
import { G2Surface } from "./G2Surface";
import { IconHalo } from "./IconHalo";

export interface ToastItem {
  id: number;
  message: string;
  tone: "ok" | "info" | "warn";
}

interface ToastStackProps {
  toasts: ToastItem[];
  onDismiss: (id: number) => void;
}

/**
 * Depth-compressed stacking solid G2 toast banners anchored bottom-right.
 * Caps visible stack at 3; older banners recede with GPU `transform` & `opacity`.
 */
export function ToastStack({ toasts, onDismiss }: ToastStackProps) {
  const visible = toasts.slice(-3).reverse(); // index 0 = newest on top
  if (visible.length === 0) return null;

  return (
    <div className="toast-stack" role="status" aria-live="polite" aria-label="Notifications">
      {visible.map((toast, depth) => {
        const scale = depth === 0 ? 1 : depth === 1 ? 0.94 : 0.88;
        const translateY = depth * -10;
        const opacity = depth === 0 ? 1 : depth === 1 ? 0.86 : 0.68;
        const haloTone = toast.tone === "ok" ? "lime" : toast.tone === "warn" ? "coral" : "accent";

        return (
          <div
            key={toast.id}
            className="toast-slot"
            style={{
              zIndex: 30 - depth,
              opacity,
              transform: `translate3d(0, ${translateY}px, 0) scale(${scale})`,
            }}
          >
            <G2Surface radius={18} smoothing={0.6} className="toast-pill">
              <IconHalo tone={haloTone} size={30}>
                {toast.tone === "ok" ? (
                  <Check size={14} strokeWidth={2.4} aria-hidden="true" />
                ) : toast.tone === "warn" ? (
                  <ShieldAlert size={14} strokeWidth={2.2} aria-hidden="true" />
                ) : (
                  <Info size={14} strokeWidth={2.2} aria-hidden="true" />
                )}
              </IconHalo>
              <span className="toast-msg">{toast.message}</span>
              <button
                type="button"
                className="toast-close"
                aria-label="Dismiss notification"
                onClick={() => onDismiss(toast.id)}
              >
                <X size={13} strokeWidth={2.2} aria-hidden="true" />
              </button>
            </G2Surface>
          </div>
        );
      })}
    </div>
  );
}
