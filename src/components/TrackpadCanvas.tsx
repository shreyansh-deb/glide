import { useEffect, useRef, type PointerEvent as ReactPointerEvent } from "react";
import { G2Surface } from "../ui/G2Surface";
import { buildG2SquirclePath } from "../ui/g2";
import type { TelemetryMutableState } from "../hooks/useTelemetry";
import type {
  AnchorEventPayload,
  ResolvedThemeId,
  TouchContact,
  TouchFrame,
  ZoneId,
} from "../types";
import { classifyMm, computeZoneGeometry } from "../zones";

interface TrackpadCanvasProps {
  telemetryRef: React.MutableRefObject<TelemetryMutableState>;
  ingestFrame: (frame: TouchFrame) => void;
  pushAnchorRipple: (event: AnchorEventPayload) => void;
  showZones: boolean;
  showTrails: boolean;
  simulatorEnabled: boolean;
  resolvedTheme: ResolvedThemeId;
  widthMm: number;
  heightMm: number;
}

interface CanvasPalette {
  surfaceFill: string;
  gridMajor: string;
  gridMinor: string;
  labelInk: string;
  labelSubtle: string;
  borderLine: string;
  neutralStroke: string;
  neutralFill: string;
  leftRailFill: string;
  leftRailActive: string;
  leftRailStroke: string;
  rightRailFill: string;
  rightRailActive: string;
  rightRailStroke: string;
  topRailFill: string;
  topRailActive: string;
  topRailStroke: string;
  bottomSafeFill: string;
  bottomSafeActive: string;
  bottomSafeStroke: string;
  anchorFill: string;
  anchorActive: string;
  anchorStroke: string;
  contactPrimary: string;
  contactInk: string;
  contactGlow: string;
  palmColor: string;
  palmGlow: string;
  chipFill: string;
  minimapBg: string;
}

function getCanvasPalette(theme: ResolvedThemeId): CanvasPalette {
  if (theme === "light") {
    return {
      surfaceFill: "#FFFFFF",
      gridMajor: "rgba(24, 26, 69, 0.08)",
      gridMinor: "rgba(24, 26, 69, 0.035)",
      labelInk: "rgba(24, 26, 69, 0.82)",
      labelSubtle: "rgba(24, 26, 69, 0.48)",
      borderLine: "rgba(24, 26, 69, 0.12)",
      neutralStroke: "rgba(67, 71, 199, 0.30)",
      neutralFill: "rgba(67, 71, 199, 0.04)",
      leftRailFill: "rgba(15, 118, 110, 0.10)",
      leftRailActive: "rgba(15, 118, 110, 0.24)",
      leftRailStroke: "rgba(15, 118, 110, 0.42)",
      rightRailFill: "rgba(37, 99, 235, 0.10)",
      rightRailActive: "rgba(37, 99, 235, 0.24)",
      rightRailStroke: "rgba(37, 99, 235, 0.42)",
      topRailFill: "rgba(126, 34, 206, 0.09)",
      topRailActive: "rgba(126, 34, 206, 0.22)",
      topRailStroke: "rgba(126, 34, 206, 0.40)",
      bottomSafeFill: "rgba(100, 116, 139, 0.08)",
      bottomSafeActive: "rgba(100, 116, 139, 0.18)",
      bottomSafeStroke: "rgba(100, 116, 139, 0.28)",
      anchorFill: "rgba(94, 27, 117, 0.05)",
      anchorActive: "rgba(94, 27, 117, 0.18)",
      anchorStroke: "rgba(67, 71, 199, 0.36)",
      contactPrimary: "#4347C7",
      contactInk: "#FFFFFF",
      contactGlow: "rgba(67, 71, 199, 0.28)",
      palmColor: "#E11D48",
      palmGlow: "rgba(225, 29, 72, 0.26)",
      chipFill: "#ECECF4",
      minimapBg: "#ECECF4",
    };
  }

  return {
    surfaceFill:
      theme === "oled" ? "#101016" : theme === "dusk" ? "#212132" : "#181820",
    gridMajor: "rgba(180, 184, 255, 0.08)",
    gridMinor: "rgba(255, 255, 255, 0.03)",
    labelInk: "rgba(240, 241, 255, 0.82)",
    labelSubtle: "rgba(202, 206, 238, 0.48)",
    borderLine: "rgba(255, 255, 255, 0.10)",
    neutralStroke: "rgba(180, 184, 255, 0.24)",
    neutralFill: "rgba(180, 184, 255, 0.035)",
    leftRailFill: "rgba(16, 128, 120, 0.16)",
    leftRailActive: "rgba(32, 185, 174, 0.34)",
    leftRailStroke: "rgba(64, 214, 200, 0.42)",
    rightRailFill: "rgba(38, 86, 210, 0.16)",
    rightRailActive: "rgba(74, 128, 255, 0.34)",
    rightRailStroke: "rgba(116, 162, 255, 0.44)",
    topRailFill: "rgba(94, 27, 117, 0.20)",
    topRailActive: "rgba(154, 62, 188, 0.38)",
    topRailStroke: "rgba(196, 132, 232, 0.42)",
    bottomSafeFill: "rgba(120, 124, 152, 0.10)",
    bottomSafeActive: "rgba(148, 154, 188, 0.22)",
    bottomSafeStroke: "rgba(180, 184, 212, 0.22)",
    anchorFill: "rgba(116, 90, 224, 0.06)",
    anchorActive: "rgba(180, 184, 255, 0.22)",
    anchorStroke: "rgba(180, 184, 255, 0.34)",
    contactPrimary: "#B4B8FF",
    contactInk: "#181A45",
    contactGlow: "rgba(180, 184, 255, 0.36)",
    palmColor: "#FF5C77",
    palmGlow: "rgba(255, 92, 119, 0.36)",
    chipFill: theme === "oled" ? "#1E1E28" : theme === "dusk" ? "#2E2E44" : "#282834",
    minimapBg: theme === "oled" ? "#16161F" : theme === "dusk" ? "#28283C" : "#22222C",
  };
}

const FONT_FAMILY = '"Plus Jakarta Sans", system-ui, -apple-system, sans-serif';
const RIPPLE_DURATION_MS = 560;

export function TrackpadCanvas({
  telemetryRef,
  ingestFrame,
  pushAnchorRipple,
  showZones,
  showTrails,
  simulatorEnabled,
  resolvedTheme,
  widthMm,
  heightMm,
}: TrackpadCanvasProps) {
  const containerRef = useRef<HTMLDivElement>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const propsRef = useRef({ showZones, showTrails, resolvedTheme });
  propsRef.current = { showZones, showTrails, resolvedTheme };

  const simActivePtr = useRef<Map<number, { xNorm: number; yNorm: number; palm: boolean }>>(
    new Map()
  );
  const simPinnedRef = useRef<Map<number, { xNorm: number; yNorm: number; palm: boolean }>>(
    new Map()
  );
  const simNextIdRef = useRef(10);
  const simLastTickRef = useRef(0);
  const simEmaHzRef = useRef(0);
  const simSeqRef = useRef(1);

  const emitSimulatedFrame = () => {
    const state = telemetryRef.current;
    const now = performance.now();
    const dt = now - simLastTickRef.current;
    if (simLastTickRef.current > 0 && dt > 0.5 && dt < 250) {
      const instant = Math.min(240, 1000 / dt);
      simEmaHzRef.current =
        simEmaHzRef.current <= 0
          ? instant
          : simEmaHzRef.current * 0.85 + instant * 0.15;
    }
    simLastTickRef.current = now;

    const contacts: TouchContact[] = [];
    const pushEntry = (
      id: number,
      entry: { xNorm: number; yNorm: number; palm: boolean }
    ) => {
      const xNorm = Math.min(Math.max(entry.xNorm, 0), 1);
      const yNorm = Math.min(Math.max(entry.yNorm, 0), 1);
      const xMm = xNorm * state.dimensions.width_mm;
      const yMm = yNorm * state.dimensions.height_mm;
      contacts.push({
        id,
        x_norm: xNorm,
        y_norm: yNorm,
        x_mm: xMm,
        y_mm: yMm,
        width_mm: entry.palm ? 26 : 11.5,
        height_mm: entry.palm ? 19 : 11.5,
        confidence: !entry.palm,
        tip_down: true,
        zone: classifyMm(xMm, yMm, state.dimensions, state.zoneConfig),
      });
    };

    for (const [id, entry] of simPinnedRef.current.entries()) {
      pushEntry(id, entry);
    }
    for (const [id, entry] of simActivePtr.current.entries()) {
      pushEntry(id, entry);
    }

    ingestFrame({
      timestamp_ms: Math.round(now),
      scan_time: Math.round(now * 10),
      contacts,
      hz: contacts.length > 0 ? simEmaHzRef.current || 120 : 0,
    });
  };

  useEffect(() => {
    if (!simulatorEnabled) {
      simActivePtr.current.clear();
      simPinnedRef.current.clear();
    }
  }, [simulatorEnabled]);

  const toNormalized = (e: ReactPointerEvent<HTMLCanvasElement>) => {
    const rect = e.currentTarget.getBoundingClientRect();
    return {
      xNorm: Math.min(Math.max((e.clientX - rect.left) / Math.max(rect.width, 1), 0), 1),
      yNorm: Math.min(Math.max((e.clientY - rect.top) / Math.max(rect.height, 1), 0), 1),
    };
  };

  const maybePreviewSimAnchor = (xNorm: number, yNorm: number, palm: boolean) => {
    if (palm) return;
    const state = telemetryRef.current;
    if (!state.masterEnabled || !state.anchorConfig.enabled) return;
    const now = performance.now();
    const liftedAt = state.lastAllLiftedMs;
    if (liftedAt !== null && now - liftedAt < state.anchorConfig.lift_cooldown_ms) {
      return;
    }
    const zone = classifyMm(
      xNorm * state.dimensions.width_mm,
      yNorm * state.dimensions.height_mm,
      state.dimensions,
      state.zoneConfig
    );
    if (
      zone !== "AnchorTopLeft" &&
      zone !== "AnchorTopRight" &&
      zone !== "AnchorBottomLeft" &&
      zone !== "AnchorBottomRight"
    ) {
      return;
    }
    const sx =
      state.anchorConfig.mapping_mode === "QuadrantSnap"
        ? zone === "AnchorTopLeft" || zone === "AnchorBottomLeft"
          ? 0.12
          : 0.88
        : xNorm;
    const sy =
      state.anchorConfig.mapping_mode === "QuadrantSnap"
        ? zone === "AnchorTopLeft" || zone === "AnchorTopRight"
          ? 0.12
          : 0.88
        : yNorm;
    pushAnchorRipple({
      zone,
      padXNorm: xNorm,
      padYNorm: yNorm,
      screenXNorm: sx,
      screenYNorm: sy,
      undone: false,
      timestampMs: Math.round(now),
      seq: simSeqRef.current++,
    });
  };

  const handlePointerDown = (e: ReactPointerEvent<HTMLCanvasElement>) => {
    if (!simulatorEnabled) return;
    const pos = toNormalized(e);
    const wasEmpty = simActivePtr.current.size === 0 && simPinnedRef.current.size === 0;
    if (e.altKey) {
      const id = simNextIdRef.current++;
      if (simPinnedRef.current.size >= 5) {
        const firstKey = simPinnedRef.current.keys().next().value;
        if (firstKey !== undefined) simPinnedRef.current.delete(firstKey);
      }
      simPinnedRef.current.set(id, { ...pos, palm: e.shiftKey });
      emitSimulatedFrame();
      return;
    }

    e.currentTarget.setPointerCapture(e.pointerId);
    const id = (e.pointerId % 9) + 1;
    simActivePtr.current.set(id, { ...pos, palm: e.shiftKey });
    if (wasEmpty) {
      maybePreviewSimAnchor(pos.xNorm, pos.yNorm, e.shiftKey);
    }
    emitSimulatedFrame();
  };

  const handlePointerMove = (e: ReactPointerEvent<HTMLCanvasElement>) => {
    if (!simulatorEnabled) return;
    const id = (e.pointerId % 9) + 1;
    if (!simActivePtr.current.has(id)) return;
    const pos = toNormalized(e);
    simActivePtr.current.set(id, { ...pos, palm: e.shiftKey });
    emitSimulatedFrame();
  };

  const handlePointerUp = (e: ReactPointerEvent<HTMLCanvasElement>) => {
    if (!simulatorEnabled) return;
    const id = (e.pointerId % 9) + 1;
    if (simActivePtr.current.delete(id)) {
      emitSimulatedFrame();
    }
  };

  const handleDoubleClick = () => {
    if (!simulatorEnabled) return;
    if (simPinnedRef.current.size > 0) {
      simPinnedRef.current.clear();
      emitSimulatedFrame();
    }
  };

  useEffect(() => {
    const canvas = canvasRef.current;
    const container = containerRef.current;
    if (!canvas || !container) return;

    const ctx = canvas.getContext("2d", { alpha: false });
    if (!ctx) return;

    let cssW = 0;
    let cssH = 0;
    let dpr = Math.min(window.devicePixelRatio || 1, 2);

    const resize = () => {
      const rect = container.getBoundingClientRect();
      cssW = Math.max(1, Math.floor(rect.width));
      cssH = Math.max(1, Math.floor(rect.height));
      dpr = Math.min(window.devicePixelRatio || 1, 2);
      canvas.width = Math.max(1, Math.floor(cssW * dpr));
      canvas.height = Math.max(1, Math.floor(cssH * dpr));
    };

    resize();
    const ro = new ResizeObserver(resize);
    ro.observe(container);

    let rafId = 0;
    const render = (now: number) => {
      const { showZones: drawZones, showTrails: drawTrails, resolvedTheme: theme } =
        propsRef.current;
      const pal = getCanvasPalette(theme);
      const state = telemetryRef.current;
      const dims = state.dimensions;
      const cfg = state.zoneConfig;
      const geom = computeZoneGeometry(dims, cfg);

      const scaleX = cssW / geom.widthMm;
      const scaleY = cssH / geom.heightMm;

      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);

      // Solid opaque surface fill
      ctx.fillStyle = pal.surfaceFill;
      ctx.fillRect(0, 0, cssW, cssH);

      // Subtle millimeter grid (10mm minor, 20mm major)
      ctx.lineWidth = 1;
      for (let x = 10; x < geom.widthMm; x += 10) {
        const px = Math.round(x * scaleX) + 0.5;
        ctx.strokeStyle = x % 20 === 0 ? pal.gridMajor : pal.gridMinor;
        ctx.beginPath();
        ctx.moveTo(px, 0);
        ctx.lineTo(px, cssH);
        ctx.stroke();
      }
      for (let y = 10; y < geom.heightMm; y += 10) {
        const py = Math.round(y * scaleY) + 0.5;
        ctx.strokeStyle = y % 20 === 0 ? pal.gridMajor : pal.gridMinor;
        ctx.beginPath();
        ctx.moveTo(0, py);
        ctx.lineTo(cssW, py);
        ctx.stroke();
      }

      const activeZones = new Set<ZoneId>();
      for (const c of state.frame.contacts) {
        activeZones.add(c.zone);
      }
      const railTel = state.railTelemetry;
      const armedPulse = 0.6 + 0.4 * Math.sin(now * 0.012);
      const isRailLocked = (name: "Brightness" | "Volume" | "Timeline") =>
        railTel.rail === name && railTel.phase === "Active";
      const isRailArmed = (name: "Brightness" | "Volume" | "Timeline") =>
        railTel.rail === name && railTel.phase === "Armed";

      // Lift cooldown status for Anchor Cursor
      const cooldownMs = state.anchorConfig.lift_cooldown_ms;
      const elapsedSinceLift =
        state.lastAllLiftedMs === null ? cooldownMs + 1 : now - state.lastAllLiftedMs;
      const inCooldown =
        state.masterEnabled &&
        state.anchorConfig.enabled &&
        state.frame.contacts.length === 0 &&
        state.lastAllLiftedMs !== null &&
        elapsedSinceLift < cooldownMs;
      const cooldownRemaining = inCooldown
        ? Math.max(0, Math.ceil(cooldownMs - elapsedSinceLift))
        : 0;

      if (drawZones) {
        const lPx = geom.innerLeftMm * scaleX;
        const rStartPx = geom.innerRightMm * scaleX;
        const rPx = cssW - rStartPx;
        const tPx = geom.innerTopMm * scaleY;
        const bStartPx = geom.innerBottomMm * scaleY;
        const bPx = cssH - bStartPx;
        const innerWPx = rStartPx - lPx;

        // Left Rail (Brightness)
        if (cfg.left_rail_mm > 0) {
          const locked = isRailLocked("Brightness");
          const armed = isRailArmed("Brightness");
          const hit = activeZones.has("LeftRail") || locked || armed;
          ctx.fillStyle = locked
            ? "rgba(32, 185, 174, 0.44)"
            : hit
              ? pal.leftRailActive
              : pal.leftRailFill;
          ctx.fillRect(0, 0, lPx, cssH);
          ctx.strokeStyle = locked
            ? "#5eead4"
            : armed
              ? `rgba(94, 234, 212, ${armedPulse.toFixed(2)})`
              : pal.leftRailStroke;
          ctx.lineWidth = locked ? 2.6 : armed ? 2.0 : hit ? 1.5 : 1;
          ctx.beginPath();
          ctx.moveTo(lPx, 0);
          ctx.lineTo(lPx, cssH);
          ctx.stroke();
          drawVerticalLabel(ctx, "Brightness", lPx * 0.5, cssH * 0.5, pal.labelInk);
        }

        // Right Rail (Volume)
        if (cfg.right_rail_mm > 0) {
          const locked = isRailLocked("Volume");
          const armed = isRailArmed("Volume");
          const hit = activeZones.has("RightRail") || locked || armed;
          ctx.fillStyle = locked
            ? "rgba(74, 128, 255, 0.44)"
            : hit
              ? pal.rightRailActive
              : pal.rightRailFill;
          ctx.fillRect(rStartPx, 0, rPx, cssH);
          ctx.strokeStyle = locked
            ? "#93c5fd"
            : armed
              ? `rgba(147, 197, 253, ${armedPulse.toFixed(2)})`
              : pal.rightRailStroke;
          ctx.lineWidth = locked ? 2.6 : armed ? 2.0 : hit ? 1.5 : 1;
          ctx.beginPath();
          ctx.moveTo(rStartPx, 0);
          ctx.lineTo(rStartPx, cssH);
          ctx.stroke();
          drawVerticalLabel(ctx, "Volume", rStartPx + rPx * 0.5, cssH * 0.5, pal.labelInk);
        }

        // Top Rail (Timeline)
        if (cfg.top_rail_mm > 0) {
          const locked = isRailLocked("Timeline");
          const armed = isRailArmed("Timeline");
          const hit = activeZones.has("TopRail") || locked || armed;
          ctx.fillStyle = locked
            ? "rgba(168, 85, 247, 0.44)"
            : hit
              ? pal.topRailActive
              : pal.topRailFill;
          ctx.fillRect(lPx, 0, innerWPx, tPx);
          ctx.strokeStyle = locked
            ? "#d8b4fe"
            : armed
              ? `rgba(216, 180, 254, ${armedPulse.toFixed(2)})`
              : pal.topRailStroke;
          ctx.lineWidth = locked ? 2.6 : armed ? 2.0 : hit ? 1.5 : 1;
          ctx.beginPath();
          ctx.moveTo(lPx, tPx);
          ctx.lineTo(rStartPx, tPx);
          ctx.stroke();
          if (tPx > 18) {
            ctx.font = `600 11px ${FONT_FAMILY}`;
            ctx.fillStyle = pal.labelInk;
            ctx.textAlign = "center";
            ctx.textBaseline = "middle";
            ctx.fillText("Timeline", lPx + innerWPx * 0.5, tPx * 0.5);
          }
        }

        // Bottom Strip: centered Warm Bronze App Glider flanked by Palm safe corner guards
        if (cfg.bottom_safe_mm > 0) {
          const glPx = geom.gliderLeftMm * scaleX;
          const grPx = geom.gliderRightMm * scaleX;
          const gwPx = Math.max(0, grPx - glPx);
          const gTel = state.gliderTelemetry;
          const gLocked = gTel.phase === "Active";
          const gArmed = gTel.phase === "Armed";
          const gCancel = gLocked && gTel.cancelHover;

          // Left corner guard (BottomSafe)
          if (glPx > lPx) {
            const lHit = activeZones.has("BottomSafe");
            ctx.fillStyle = lHit ? pal.bottomSafeActive : pal.bottomSafeFill;
            ctx.fillRect(lPx, bStartPx, glPx - lPx, bPx);
          }

          // Right corner guard (BottomSafe)
          if (rStartPx > grPx) {
            const rHit = activeZones.has("BottomSafe");
            ctx.fillStyle = rHit ? pal.bottomSafeActive : pal.bottomSafeFill;
            ctx.fillRect(grPx, bStartPx, rStartPx - grPx, bPx);
          }

          // Centered Warm Bronze App Glider zone
          if (gwPx > 2) {
            const gHit = activeZones.has("BottomGlider") || gLocked || gArmed;
            ctx.fillStyle = gCancel
              ? "rgba(255, 92, 119, 0.34)"
              : gLocked
                ? theme === "light"
                  ? "rgba(180, 118, 28, 0.36)"
                  : "rgba(180, 128, 42, 0.44)"
                : gHit
                  ? theme === "light"
                    ? "rgba(180, 126, 48, 0.24)"
                    : "rgba(138, 96, 30, 0.42)"
                  : theme === "light"
                    ? "rgba(196, 152, 82, 0.16)"
                    : "rgba(92, 67, 23, 0.56)";
            ctx.fillRect(glPx, bStartPx, gwPx, bPx);

            // Side divider ticks separating corner guards from App Glider
            ctx.strokeStyle = gCancel
              ? "#FF5C77"
              : gLocked
                ? theme === "light"
                  ? "#B4761C"
                  : "#F0B954"
                : gArmed
                  ? theme === "light"
                    ? `rgba(180, 118, 28, ${armedPulse.toFixed(2)})`
                    : `rgba(240, 185, 84, ${armedPulse.toFixed(2)})`
                  : theme === "light"
                    ? "rgba(146, 98, 28, 0.38)"
                    : "rgba(220, 168, 76, 0.38)";
            ctx.lineWidth = gLocked ? 2.6 : gArmed ? 2.0 : 1.1;
            ctx.beginPath();
            ctx.moveTo(lPx, bStartPx);
            ctx.lineTo(rStartPx, bStartPx);
            ctx.moveTo(glPx, bStartPx);
            ctx.lineTo(glPx, cssH);
            ctx.moveTo(grPx, bStartPx);
            ctx.lineTo(grPx, cssH);
            ctx.stroke();

            if (bPx > 18) {
              ctx.font = `600 11px ${FONT_FAMILY}`;
              ctx.fillStyle = gCancel
                ? "#FF5C77"
                : theme === "light"
                  ? "rgba(92, 62, 14, 0.88)"
                  : "rgba(248, 220, 166, 0.90)";
              ctx.textAlign = "center";
              ctx.textBaseline = "middle";
              ctx.fillText(
                gCancel ? "Release to cancel" : "App glider",
                glPx + gwPx * 0.5,
                bStartPx + bPx * 0.5
              );
            }
          }
        }

        // 4 Outer Corner Anchor Quadrants
        const cx = geom.innerCenterXMm * scaleX;
        const cy = geom.innerCenterYMm * scaleY;
        const anchors: Array<{
          zone: ZoneId;
          x: number;
          y: number;
          w: number;
          h: number;
          bx: number;
          by: number;
          sx: number;
          sy: number;
        }> = [
          { zone: "AnchorTopLeft", x: lPx, y: tPx, w: cx - lPx, h: cy - tPx, bx: lPx + 10, by: tPx + 10, sx: 1, sy: 1 },
          { zone: "AnchorTopRight", x: cx, y: tPx, w: rStartPx - cx, h: cy - tPx, bx: rStartPx - 10, by: tPx + 10, sx: -1, sy: 1 },
          { zone: "AnchorBottomLeft", x: lPx, y: cy, w: cx - lPx, h: bStartPx - cy, bx: lPx + 10, by: bStartPx - 10, sx: 1, sy: -1 },
          { zone: "AnchorBottomRight", x: cx, y: cy, w: rStartPx - cx, h: bStartPx - cy, bx: rStartPx - 10, by: bStartPx - 10, sx: -1, sy: -1 },
        ];

        for (const a of anchors) {
          const hit = activeZones.has(a.zone);
          ctx.fillStyle = hit ? pal.anchorActive : pal.anchorFill;
          ctx.fillRect(a.x, a.y, a.w, a.h);

          ctx.strokeStyle = pal.anchorStroke;
          ctx.lineWidth = hit ? 2.2 : 1.5;
          ctx.lineCap = "round";
          ctx.beginPath();
          ctx.moveTo(a.bx + a.sx * 16, a.by);
          ctx.lineTo(a.bx, a.by);
          ctx.lineTo(a.bx, a.by + a.sy * 16);
          ctx.stroke();
        }

        // Neutral Center Safe Box (pulses gently while Relative Window cooldown is active)
        const nx = geom.neutralLeftMm * scaleX;
        const ny = geom.neutralTopMm * scaleY;
        const nw = (geom.neutralRightMm - geom.neutralLeftMm) * scaleX;
        const nh = (geom.neutralBottomMm - geom.neutralTopMm) * scaleY;
        const neutralHit = activeZones.has("NeutralCenter");

        ctx.save();
        ctx.translate(nx, ny);
        const neutralPath = new Path2D(
          buildG2SquirclePath(nw, nh, Math.min(18, nw * 0.16, nh * 0.2), 0.6, 0)
        );
        ctx.fillStyle = neutralHit ? pal.anchorActive : pal.neutralFill;
        ctx.fill(neutralPath);
        ctx.setLineDash([5, 5]);
        if (inCooldown) {
          const pulse = 0.45 + 0.45 * Math.sin(now * 0.015);
          ctx.strokeStyle =
            theme === "light"
              ? `rgba(67, 71, 199, ${pulse.toFixed(2)})`
              : `rgba(198, 255, 102, ${pulse.toFixed(2)})`;
          ctx.lineWidth = 1.8;
        } else {
          ctx.strokeStyle = neutralHit ? pal.contactPrimary : pal.neutralStroke;
          ctx.lineWidth = neutralHit ? 1.5 : 1;
        }
        ctx.stroke(neutralPath);
        ctx.restore();

        ctx.font = `500 11px ${FONT_FAMILY}`;
        ctx.fillStyle = neutralHit ? pal.labelInk : pal.labelSubtle;
        ctx.textAlign = "center";
        ctx.textBaseline = "middle";
        ctx.fillText(
          `Neutral center · ${Math.round(cfg.neutral_center_ratio * 100)}%`,
          cx,
          cy - 10
        );

        // Live Anchor ready / Relative window pill centered inside neutral box
        const stateLabel =
          !state.masterEnabled || !state.anchorConfig.enabled
            ? "Anchor paused"
            : inCooldown
              ? `Relative window · ${cooldownRemaining} ms`
              : "Anchor ready";
        ctx.font = `600 10.5px ${FONT_FAMILY}`;
        const pillW = ctx.measureText(stateLabel).width + 18;
        const pillX = cx - pillW * 0.5;
        const pillY = cy + 6;
        ctx.save();
        ctx.translate(pillX, pillY);
        const pillPath = new Path2D(buildG2SquirclePath(pillW, 20, 10, 0.6, 0));
        ctx.fillStyle = pal.chipFill;
        ctx.fill(pillPath);
        ctx.strokeStyle = inCooldown
          ? theme === "light"
            ? "rgba(67, 71, 199, 0.38)"
            : "rgba(198, 255, 102, 0.40)"
          : pal.borderLine;
        ctx.lineWidth = 1;
        ctx.stroke(pillPath);
        ctx.restore();
        ctx.fillStyle = inCooldown
          ? theme === "light"
            ? "#4347C7"
            : "#C6FF66"
          : pal.labelInk;
        ctx.fillText(stateLabel, cx, pillY + 10.5);
      }

      // Expanding Anchor Warp Ripples on touchdown coordinate
      for (let i = state.anchorRipples.length - 1; i >= 0; i--) {
        const rip = state.anchorRipples[i];
        const age = now - rip.receivedAtMs;
        if (age > RIPPLE_DURATION_MS) {
          state.anchorRipples.splice(i, 1);
          continue;
        }
        const t = Math.min(1, age / RIPPLE_DURATION_MS);
        const easeOut = 1 - Math.pow(1 - t, 3);
        const rx = rip.event.padXNorm * cssW;
        const ry = rip.event.padYNorm * cssH;
        const radius = 10 + easeOut * 44;
        const alpha = (1 - t) * 0.85;
        const color = rip.event.undone
          ? `rgba(255, 92, 119, ${alpha.toFixed(3)})`
          : theme === "light"
            ? `rgba(67, 71, 199, ${alpha.toFixed(3)})`
            : `rgba(180, 184, 255, ${alpha.toFixed(3)})`;
        ctx.strokeStyle = color;
        ctx.lineWidth = 2.4 * (1 - t * 0.5);
        ctx.beginPath();
        ctx.arc(rx, ry, radius, 0, Math.PI * 2);
        ctx.stroke();
      }

      // Fading motion trails
      if (drawTrails) {
        for (const [id, trail] of state.trails.entries()) {
          if (trail.length < 2) continue;
          const last = trail[trail.length - 1];
          const oldestFade = 1 - Math.min(1, (now - last.ageMs) / 320);
          if (oldestFade <= 0.02) continue;

          for (let i = 1; i < trail.length; i++) {
            const p0 = trail[i - 1];
            const p1 = trail[i];
            const life = 1 - Math.min(1, (now - p1.ageMs) / 320);
            const segAlpha = (i / trail.length) * life * 0.65;
            if (segAlpha <= 0.01) continue;
            ctx.strokeStyle = p1.confidence
              ? theme === "light"
                ? `rgba(67, 71, 199, ${segAlpha.toFixed(3)})`
                : `rgba(180, 184, 255, ${segAlpha.toFixed(3)})`
              : `rgba(255, 92, 119, ${segAlpha.toFixed(3)})`;
            ctx.lineWidth = 2 + (i / trail.length) * 4.5;
            ctx.lineCap = "round";
            ctx.beginPath();
            ctx.moveTo(p0.xNorm * cssW, p0.yNorm * cssH);
            ctx.lineTo(p1.xNorm * cssW, p1.yNorm * cssH);
            ctx.stroke();
          }

          if (!state.frame.contacts.some((c) => c.id === id) && now - last.ageMs > 320) {
            state.trails.delete(id);
          }
        }
      }

      // Active contacts
      for (const contact of state.frame.contacts) {
        const px = contact.x_norm * cssW;
        const py = contact.y_norm * cssH;
        const rx = Math.max(12, ((contact.width_mm > 0 ? contact.width_mm : 12) * 0.5) * scaleX);
        const ry = Math.max(12, ((contact.height_mm > 0 ? contact.height_mm : 12) * 0.5) * scaleY);
        const glowR = Math.max(rx, ry) * 2.0;

        const isPalm = !contact.confidence;
        const fillCol = isPalm ? pal.palmColor : pal.contactPrimary;
        const glowCol = isPalm ? pal.palmGlow : pal.contactGlow;

        const grad = ctx.createRadialGradient(px, py, Math.min(rx, ry) * 0.25, px, py, glowR);
        grad.addColorStop(0, glowCol);
        grad.addColorStop(1, "rgba(0,0,0,0)");
        ctx.fillStyle = grad;
        ctx.beginPath();
        ctx.arc(px, py, glowR, 0, Math.PI * 2);
        ctx.fill();

        ctx.save();
        ctx.beginPath();
        if (Math.abs(rx - ry) < 1.5) {
          ctx.arc(px, py, (rx + ry) * 0.5 + 4, 0, Math.PI * 2);
        } else {
          ctx.ellipse(px, py, rx + 5, ry + 5, 0, 0, Math.PI * 2);
        }
        if (isPalm) {
          ctx.setLineDash([5, 4]);
          ctx.lineWidth = 2;
          ctx.strokeStyle = fillCol;
        } else {
          ctx.lineWidth = 1.25;
          ctx.strokeStyle = theme === "light" ? "rgba(67, 71, 199, 0.42)" : "rgba(255, 255, 255, 0.34)";
        }
        ctx.stroke();
        ctx.restore();

        ctx.beginPath();
        if (Math.abs(rx - ry) < 1.5) {
          ctx.arc(px, py, (rx + ry) * 0.5, 0, Math.PI * 2);
        } else {
          ctx.ellipse(px, py, rx, ry, 0, 0, Math.PI * 2);
        }
        ctx.fillStyle = isPalm ? "rgba(255, 92, 119, 0.26)" : fillCol;
        ctx.fill();
        if (isPalm) {
          ctx.strokeStyle = fillCol;
          ctx.lineWidth = 2;
          ctx.stroke();
        }

        ctx.font = `700 12px ${FONT_FAMILY}`;
        ctx.fillStyle = isPalm ? (theme === "light" ? "#881337" : "#FFE4E9") : pal.contactInk;
        ctx.textAlign = "center";
        ctx.textBaseline = "middle";
        ctx.fillText(String(contact.id), px, py + 0.5);

        const coordLabel = isPalm
          ? `Palm · ${contact.x_mm.toFixed(1)}, ${contact.y_mm.toFixed(1)}`
          : `${contact.x_mm.toFixed(1)}, ${contact.y_mm.toFixed(1)} mm`;
        ctx.font = `600 11px ${FONT_FAMILY}`;
        const tw = ctx.measureText(coordLabel).width;
        const bx = Math.min(Math.max(px + rx + 10, 8), cssW - tw - 18);
        const by = Math.min(Math.max(py - 11, 8), cssH - 28);
        ctx.fillStyle = pal.chipFill;
        const tagPath = new Path2D(buildG2SquirclePath(tw + 12, 20, 7, 0.6, 0));
        ctx.save();
        ctx.translate(bx, by);
        ctx.fill(tagPath);
        ctx.strokeStyle = pal.borderLine;
        ctx.lineWidth = 1;
        ctx.stroke(tagPath);
        ctx.restore();
        ctx.fillStyle = isPalm ? fillCol : pal.labelInk;
        ctx.textAlign = "left";
        ctx.textBaseline = "middle";
        ctx.fillText(coordLabel, bx + 6, by + 10.5);
      }

      // Corner mini screen diagram showing last warp landing point (solid opaque widget)
      const lastEv = state.lastAnchorEvent;
      if (lastEv && now - lastEv.receivedAtMs < 2400) {
        const mw = 64;
        const mh = 40;
        const mx = cssW - mw - 14 - (cfg.right_rail_mm * scaleX);
        const my = cssH - mh - 12 - (cfg.bottom_safe_mm * scaleY);
        const fade = now - lastEv.receivedAtMs > 1900 ? (2400 - (now - lastEv.receivedAtMs)) / 500 : 1;

        ctx.save();
        ctx.globalAlpha = Math.max(0, Math.min(1, fade));
        ctx.translate(mx, my);
        const box = new Path2D(buildG2SquirclePath(mw, mh, 8, 0.6, 0));
        ctx.fillStyle = pal.minimapBg;
        ctx.fill(box);
        ctx.strokeStyle = lastEv.event.undone ? pal.palmColor : pal.borderLine;
        ctx.lineWidth = 1.2;
        ctx.stroke(box);

        // Landing dot
        const dx = 6 + lastEv.event.screenXNorm * (mw - 12);
        const dy = 6 + lastEv.event.screenYNorm * (mh - 12);
        ctx.fillStyle = lastEv.event.undone ? pal.palmColor : pal.contactPrimary;
        ctx.beginPath();
        ctx.arc(dx, dy, 4, 0, Math.PI * 2);
        ctx.fill();

        ctx.font = `600 9px ${FONT_FAMILY}`;
        ctx.fillStyle = pal.labelSubtle;
        ctx.textAlign = "left";
        ctx.textBaseline = "bottom";
        ctx.fillText(lastEv.event.undone ? "Undo" : "Screen", 6, mh - 4);
        ctx.restore();
      }

      // Quiet empty hint
      if (state.frame.contacts.length === 0) {
        ctx.font = `500 12px ${FONT_FAMILY}`;
        ctx.fillStyle = pal.labelSubtle;
        ctx.textAlign = "center";
        ctx.textBaseline = "middle";
        ctx.fillText(
          simulatorEnabled
            ? "Drag to simulate · Shift+drag for palm · Alt+click to pin"
            : "Touch an outer corner to anchor & glide, or slide an edge rail",
          cssW * 0.5,
          cssH * 0.5 + (drawZones ? 44 : 0)
        );
      }

      rafId = window.requestAnimationFrame(render);
    };

    rafId = window.requestAnimationFrame(render);
    return () => {
      window.cancelAnimationFrame(rafId);
      ro.disconnect();
    };
  }, [telemetryRef, simulatorEnabled]);

  const aspectRatio = `${Math.max(1, widthMm)} / ${Math.max(1, heightMm)}`;

  return (
    <section className="visualizer-stage" aria-label="Trackpad surface visualizer">
      <div className="visualizer-meta-row">
        <span className="visualizer-caption">Trackpad surface</span>
        <span className="visualizer-dims tabular">
          {widthMm.toFixed(1)} × {heightMm.toFixed(1)} mm
        </span>
      </div>

      <div className="pad-frame-outer">
        <div
          ref={containerRef}
          className="pad-aspect-box"
          style={{ aspectRatio }}
        >
          <G2Surface radius={28} smoothing={0.6} className="pad-glass-surface">
            <canvas
              ref={canvasRef}
              className={`trackpad-canvas ${simulatorEnabled ? "is-sim" : ""}`}
              onPointerDown={handlePointerDown}
              onPointerMove={handlePointerMove}
              onPointerUp={handlePointerUp}
              onPointerCancel={handlePointerUp}
              onDoubleClick={handleDoubleClick}
            />
          </G2Surface>
        </div>
      </div>

      <div className="zone-legend" aria-label="Zone color legend">
        <span className="legend-item">
          <span className="legend-dot dot-teal" aria-hidden="true" />
          Brightness
        </span>
        <span className="legend-item">
          <span className="legend-dot dot-blue" aria-hidden="true" />
          Volume
        </span>
        <span className="legend-item">
          <span className="legend-dot dot-plum" aria-hidden="true" />
          Timeline
        </span>
        <span className="legend-item">
          <span className="legend-dot dot-bronze" aria-hidden="true" />
          App glider
        </span>
        <span className="legend-item">
          <span className="legend-dot dot-primary" aria-hidden="true" />
          Contact
        </span>
        <span className="legend-item">
          <span className="legend-dot dot-coral" aria-hidden="true" />
          Palm / undo
        </span>
      </div>
    </section>
  );
}

function drawVerticalLabel(
  ctx: CanvasRenderingContext2D,
  text: string,
  x: number,
  y: number,
  color: string
) {
  ctx.save();
  ctx.translate(x, y);
  ctx.rotate(-Math.PI / 2);
  ctx.font = `600 11px ${FONT_FAMILY}`;
  ctx.fillStyle = color;
  ctx.textAlign = "center";
  ctx.textBaseline = "middle";
  ctx.fillText(text, 0, 0);
  ctx.restore();
}
