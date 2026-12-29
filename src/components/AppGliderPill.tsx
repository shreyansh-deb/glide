import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { G2Surface } from "../ui/G2Surface";
import type {
  AccentPaletteId,
  GliderUpdatePayload,
  ResolvedThemeId,
  ThemeId,
} from "../types";

const GLIDER_UPDATE_EVENT = "glide://glider-update";
const THEME_CHANGED_EVENT = "glide://theme-changed";

interface ThemePayload {
  theme: ThemeId;
  accentPalette?: AccentPaletteId;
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
  const clean = name.replace(/^\u200e/, "").trim();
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
    if (!root.dataset.accent) root.dataset.accent = "orion";

    const unlisteners: Array<() => void> = [];
    let cancelled = false;

    void listen<ThemePayload>(THEME_CHANGED_EVENT, (event) => {
      const resolved = resolveTheme(event.payload.theme);
      root.dataset.theme = resolved;
      root.style.colorScheme = resolved === "light" ? "light" : "dark";
      if (event.payload.accentPalette) {
        root.dataset.accent = event.payload.accentPalette;
      }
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
  const slotSize = compact ? 36 : 44;
  const gapPx = compact ? 5 : 8;
  const stepPx = slotSize + gapPx;

  const selectedIdx = count > 0 ? Math.min(Math.max(state.selectedIndex, 0), count - 1) : 0;
  const selectedApp = count > 0 ? apps[selectedIdx] : null;
  const labelText = state.cancelHover
    ? "Release to cancel"
    : selectedApp
      ? selectedApp.name.replace(/^\u200e/, "")
      : "No running apps";

  return (
    <div className="glider-root">
      <div className={`glider-motion-wrap ${state.visible ? "is-shown" : ""}`}>
        <div className={`glider-label-badge ${state.cancelHover ? "is-cancel" : ""}`}>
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
            <div className="glider-track" style={{ gap: `${gapPx}px` }}>
              {/* Smooth sliding solid tonal pill behind selected icon */}
              {!state.cancelHover && (
                <span
                  className="glider-selection-pill"
                  aria-hidden="true"
                  style={{
                    width: `${slotSize + 6}px`,
                    height: `${slotSize + 6}px`,
                    transform: `translate3d(${selectedIdx * stepPx - 3}px, -3px, 0)`,
                  }}
                />
              )}

              {apps.map((app, index) => {
                const dist = Math.abs(index - selectedIdx);
                const waveClass = state.cancelHover
                  ? "is-dimmed"
                  : dist === 0
                    ? "is-selected"
                    : dist === 1
                      ? "is-neighbor"
                      : "";

                return (
                  <div
                    key={app.id}
                    className={`glider-item ${waveClass}`}
                    style={{ width: `${slotSize}px` }}
                  >
                    <div
                      className="glider-tile"
                      style={{ width: `${slotSize}px`, height: `${slotSize}px` }}
                    >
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
              })}
            </div>
          )}
        </G2Surface>
      </div>
    </div>
  );
}
