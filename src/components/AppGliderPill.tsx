import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { G2Surface } from "../ui/G2Surface";
import type { GliderUpdatePayload, ResolvedThemeId, ThemeId } from "../types";

const GLIDER_UPDATE_EVENT = "glide://glider-update";
const THEME_CHANGED_EVENT = "glide://theme-changed";

interface ThemePayload {
  theme: ThemeId;
}

const EMPTY_PAYLOAD: GliderUpdatePayload = {
  visible: false,
  apps: [],
  selectedIndex: 0,
  pointerNorm: 0.5,
  cancelHover: false,
  committedAppName: null,
  tickSeq: 0,
};

function resolveTheme(theme: ThemeId): ResolvedThemeId {
  if (theme !== "system") return theme;
  if (typeof window !== "undefined" && window.matchMedia) {
    return window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
  }
  return "dark";
}

function monogramFor(name: string): string {
  const clean = name.trim();
  if (!clean) return "A";
  const parts = clean.split(/\s+/);
  if (parts.length >= 2) {
    return (parts[0][0] + parts[1][0]).toUpperCase();
  }
  return clean.slice(0, 2).toUpperCase();
}

export function AppGliderPill() {
  const [state, setState] = useState<GliderUpdatePayload>(EMPTY_PAYLOAD);

  useEffect(() => {
    const root = document.documentElement;
    root.dataset.window = "glider";
    if (!root.dataset.theme) root.dataset.theme = "oled";

    const unlisteners: Array<() => void> = [];
    let cancelled = false;

    void listen<ThemePayload>(THEME_CHANGED_EVENT, (event) => {
      const resolved = resolveTheme(event.payload.theme);
      root.dataset.theme = resolved;
      root.style.colorScheme = resolved === "light" ? "light" : "dark";
    }).then((fn) => {
      if (cancelled) fn();
      else unlisteners.push(fn);
    });

    void listen<GliderUpdatePayload>(GLIDER_UPDATE_EVENT, (event) => {
      const next = event.payload;
      setState((prev) => ({
        ...next,
        apps: next.apps.length > 0 ? next.apps : prev.apps,
      }));
    }).then((fn) => {
      if (cancelled) fn();
      else unlisteners.push(fn);
    });

    return () => {
      cancelled = true;
      for (const fn of unlisteners) fn();
    };
  }, []);

  const apps = state.apps;
  const count = apps.length;
  const compact = count > 10;
  const selectedApp = count > 0 ? apps[Math.min(state.selectedIndex, count - 1)] : null;
  const labelText = state.cancelHover
    ? "Release to cancel"
    : selectedApp
      ? selectedApp.name
      : "No running apps";

  return (
    <div className="glider-root">
      <div className={`glider-motion-wrap ${state.visible ? "is-shown" : ""}`}>
        <div
          className={`glider-label-badge ${state.cancelHover ? "is-cancel" : ""}`}
        >
          {labelText}
        </div>

        <G2Surface
          radius={26}
          smoothing={0.6}
          className={`glider-dock-pill ${compact ? "is-compact" : ""} ${state.cancelHover ? "is-cancel" : ""}`}
        >
          {count === 0 ? (
            <span className="glider-empty-copy">No GUI apps detected</span>
          ) : (
            apps.map((app, index) => {
              const isSelected = !state.cancelHover && index === state.selectedIndex;
              return (
                <div
                  key={app.id}
                  className={`glider-item ${isSelected ? "is-selected" : ""} ${state.cancelHover ? "is-dimmed" : ""}`}
                >
                  <div className="glider-tile">
                    {app.iconPngBase64 ? (
                      <img
                        src={`data:image/png;base64,${app.iconPngBase64}`}
                        alt={app.name}
                        className="glider-icon-img"
                        draggable={false}
                      />
                    ) : (
                      <span className="glider-monogram">{monogramFor(app.name)}</span>
                    )}
                  </div>
                  <span
                    className={`glider-active-dot ${app.isActive ? "is-visible" : ""}`}
                    aria-hidden="true"
                  />
                </div>
              );
            })
          )}
        </G2Surface>
      </div>
    </div>
  );
}
