import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { FastForward, PauseCircle, PlayCircle, Rewind, Sun } from "lucide-react";
import { G2Surface } from "../ui/G2Surface";
import { MorphVolumeIcon } from "../ui/MorphIcons";
import {
  ANCHOR_SHORT_LABELS,
  type AccentPaletteId,
  type AnchorEventPayload,
  type HudState,
  type ResolvedThemeId,
  type ThemeId,
} from "../types";

const HUD_UPDATE_EVENT = "glide://hud-update";
const ANCHOR_EVENT = "glide://anchor-event";
const THEME_CHANGED_EVENT = "glide://theme-changed";
const PANIC_TOAST_EVENT = "glide://panic-toast";
const RAIL_HOLD_MS = 650;
const ANCHOR_HOLD_MS = 500;
const PANIC_HOLD_MS = 900;

interface AppearancePayload {
  theme: ThemeId;
  accentPalette?: AccentPaletteId;
}

interface PanicToastPayload {
  paused: boolean;
  shortcut: string;
}

const INITIAL_HUD: HudState = {
  visible: false,
  rail: "Volume",
  valueNorm: 0.5,
  label: "Volume",
  steps: 0,
  detentSeq: 0,
};

const DETENT_TICKS = [10, 20, 30, 40, 50, 60, 70, 80, 90];

function resolveTheme(theme: ThemeId): ResolvedThemeId {
  if (theme !== "system") return theme;
  if (typeof window !== "undefined" && window.matchMedia) {
    return window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
  }
  return "dark";
}

export function HudPill() {
  const [hud, setHud] = useState<HudState>(INITIAL_HUD);
  const [anchorEv, setAnchorEv] = useState<AnchorEventPayload | null>(null);
  const [panicToast, setPanicToast] = useState<PanicToastPayload | null>(null);
  const [mode, setMode] = useState<"rail" | "anchor" | "panic">("rail");
  const [shown, setShown] = useState(false);
  const hideTimerRef = useRef<number | null>(null);
  const railVisibleRef = useRef(false);

  useEffect(() => {
    const root = document.documentElement;
    root.dataset.window = "hud";
    if (!root.dataset.theme) root.dataset.theme = "oled";
    if (!root.dataset.accent) root.dataset.accent = "orion";

    const clearTimer = () => {
      if (hideTimerRef.current !== null) {
        window.clearTimeout(hideTimerRef.current);
        hideTimerRef.current = null;
      }
    };

    const unlisteners: Array<() => void> = [];
    let cancelled = false;

    void listen<AppearancePayload>(THEME_CHANGED_EVENT, (event) => {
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

    void listen<HudState>(HUD_UPDATE_EVENT, (event) => {
      const next = event.payload;
      clearTimer();

      if (next.visible) {
        railVisibleRef.current = true;
        setMode("rail");
        setHud(next);
        setShown(true);
      } else {
        railVisibleRef.current = false;
        setHud((prev) => ({ ...prev, ...next, visible: false }));
        hideTimerRef.current = window.setTimeout(() => {
          setShown(false);
          hideTimerRef.current = null;
        }, RAIL_HOLD_MS);
      }
    }).then((fn) => {
      if (cancelled) fn();
      else unlisteners.push(fn);
    });

    void listen<AnchorEventPayload>(ANCHOR_EVENT, (event) => {
      if (railVisibleRef.current) return;
      clearTimer();
      setAnchorEv(event.payload);
      setMode("anchor");
      setShown(true);
      hideTimerRef.current = window.setTimeout(() => {
        setShown(false);
        hideTimerRef.current = null;
      }, ANCHOR_HOLD_MS);
    }).then((fn) => {
      if (cancelled) fn();
      else unlisteners.push(fn);
    });

    void listen<PanicToastPayload>(PANIC_TOAST_EVENT, (event) => {
      railVisibleRef.current = false;
      clearTimer();
      setPanicToast(event.payload);
      setMode("panic");
      setShown(true);
      hideTimerRef.current = window.setTimeout(() => {
        setShown(false);
        hideTimerRef.current = null;
      }, PANIC_HOLD_MS);
    }).then((fn) => {
      if (cancelled) fn();
      else unlisteners.push(fn);
    });

    return () => {
      cancelled = true;
      clearTimer();
      for (const fn of unlisteners) fn();
    };
  }, []);

  if (mode === "panic" && panicToast) {
    return (
      <div className="hud-root">
        <div className={`hud-motion-wrap hud-anchor-size ${shown ? "is-shown" : ""}`}>
          <G2Surface radius={30} smoothing={0.6} className="hud-pill-surface hud-panic-surface">
            <span
              className={`hud-panic-badge ${panicToast.paused ? "is-paused" : "is-active"}`}
              aria-hidden="true"
            >
              {panicToast.paused ? (
                <PauseCircle size={18} strokeWidth={2.2} />
              ) : (
                <PlayCircle size={18} strokeWidth={2.2} />
              )}
            </span>
            <span className={`hud-label ${panicToast.paused ? "is-undone" : ""}`}>
              {panicToast.paused ? "Glide paused" : "Glide active"}
            </span>
            <span className={`hud-glide-chip ${panicToast.paused ? "is-undone" : ""}`}>
              {panicToast.paused ? "Lock off" : "Live"}
            </span>
          </G2Surface>
        </div>
      </div>
    );
  }

  if (mode === "anchor" && anchorEv) {
    const dotX = 4 + Math.min(Math.max(anchorEv.screenXNorm, 0), 1) * 24;
    const dotY = 4 + Math.min(Math.max(anchorEv.screenYNorm, 0), 1) * 12;
    const label = anchorEv.undone
      ? "Warp undone"
      : (ANCHOR_SHORT_LABELS[anchorEv.zone] ?? "Anchor");

    return (
      <div className="hud-root">
        <div className={`hud-motion-wrap hud-anchor-size ${shown ? "is-shown" : ""}`}>
          <G2Surface radius={30} smoothing={0.6} className="hud-pill-surface hud-anchor-surface">
            <svg
              width="32"
              height="20"
              viewBox="0 0 32 20"
              className="hud-minimap"
              aria-hidden="true"
            >
              <rect
                x="1"
                y="1"
                width="30"
                height="18"
                rx="4"
                fill="var(--bg-pill)"
                stroke="var(--rim-hairline)"
                strokeWidth="1.2"
              />
              <circle
                cx={dotX}
                cy={dotY}
                r="3.2"
                fill={anchorEv.undone ? "var(--semantic-coral)" : "var(--primary)"}
              />
            </svg>

            <span className={`hud-label ${anchorEv.undone ? "is-undone" : ""}`}>{label}</span>

            <span className={`hud-glide-chip ${anchorEv.undone ? "is-undone" : ""}`}>
              {anchorEv.undone ? "Undo" : "Glide"}
            </span>
          </G2Surface>
        </div>
      </div>
    );
  }

  const clampedNorm = Math.min(Math.max(hud.valueNorm, 0), 1);
  const pct = Math.round(clampedNorm * 100);
  const isMuted = hud.rail === "Volume" && pct === 0;
  const scrubSeconds = hud.steps * 5;

  const readout =
    hud.rail === "Timeline"
      ? scrubSeconds > 0
        ? `+${scrubSeconds}s`
        : `${scrubSeconds}s`
      : isMuted
        ? "Muted"
        : `${pct}%`;

  const badgeClass =
    hud.rail === "Brightness"
      ? "hud-badge-teal"
      : hud.rail === "Volume"
        ? "hud-badge-blue"
        : "hud-badge-plum";

  const fillClass =
    hud.rail === "Brightness"
      ? "hud-fill-teal"
      : hud.rail === "Volume"
        ? "hud-fill-blue"
        : "hud-fill-plum";

  const scrubNorm = Math.min(Math.abs(hud.steps) / 8, 1);
  const scrubDir = hud.steps >= 0 ? 1 : -1;

  return (
    <div className="hud-root">
      <div className={`hud-motion-wrap ${shown ? "is-shown" : ""}`}>
        <G2Surface radius={36} smoothing={0.6} className="hud-pill-surface">
          <div className={`hud-icon-badge ${badgeClass}`}>
            {hud.rail === "Brightness" && <Sun size={18} strokeWidth={2.2} aria-hidden="true" />}
            {hud.rail === "Volume" && <MorphVolumeIcon level={clampedNorm} size={18} />}
            {hud.rail === "Timeline" &&
              (hud.steps < 0 ? (
                <Rewind size={18} strokeWidth={2.2} aria-hidden="true" />
              ) : (
                <FastForward size={18} strokeWidth={2.2} aria-hidden="true" />
              ))}
          </div>

          <div className="hud-middle">
            <span className="hud-label">{hud.label}</span>
            <div className="hud-track hud-track-sculpted" aria-hidden="true">
              {hud.rail === "Timeline" ? (
                <>
                  <span className="hud-track-center-tick" />
                  <span
                    className={`hud-track-scrub ${fillClass}`}
                    style={{
                      transformOrigin: scrubDir > 0 ? "left center" : "right center",
                      left: scrubDir > 0 ? "50%" : undefined,
                      right: scrubDir < 0 ? "50%" : undefined,
                      width: "50%",
                      transform: `scaleX(${Math.max(0.06, scrubNorm)})`,
                    }}
                  />
                </>
              ) : (
                <>
                  {DETENT_TICKS.map((t) => (
                    <span
                      key={t}
                      className="hud-detent-tick"
                      style={{ left: `${t}%` }}
                    />
                  ))}
                  <span
                    className={`hud-track-fill ${fillClass}`}
                    style={{ transform: `scaleX(${clampedNorm})` }}
                  />
                  {clampedNorm > 0.04 && (
                    <span
                      className="hud-track-tip"
                      style={{ left: `${clampedNorm * 100}%` }}
                    />
                  )}
                </>
              )}
            </div>
          </div>

          <div className="hud-readout tabular">{readout}</div>
        </G2Surface>
      </div>
    </div>
  );
}
