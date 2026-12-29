import { useEffect, useRef, type PointerEvent as ReactPointerEvent } from "react";
import { G2Surface } from "../ui/G2Surface";
import { OvershootToggle } from "../ui/OvershootToggle";
import { buildG2SquirclePath } from "../ui/g2";
import { tactileAudio } from "../audio/sfx";
import type { TelemetryMutableState } from "../hooks/useTelemetry";
import type {
  AccentPaletteId,
  AnchorEventPayload,
  ResolvedThemeId,
  StudioModule,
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
  onShowZonesChange: (next: boolean) => void;
  showTrails: boolean;
  onShowTrailsChange: (next: boolean) => void;
  simulatorEnabled: boolean;
  onSimulatorEnabledChange: (next: boolean) => void;
  resolvedTheme: ResolvedThemeId;
  accentPalette: AccentPaletteId;
  activeModule: StudioModule;
  onSelectModule: (module: StudioModule) => void;
  widthMm: number;
  heightMm: number;
}

interface DynamicCanvasPalette {
  surfaceFill: string;
  bevelOuter: string;
  bevelInner: string;
  gridMajor: string;
  gridMinor: string;
  rulerTick: string;
  labelInk: string;
  labelSubtle: string;
  borderLine: string;
  accentHex: string;
  accentRgb: string;
  onAccentHex: string;
  coralHex: string;
  coralRgb: string;
  limeHex: string;
  chipFill: string;
  minimapBg: string;
  isLight: boolean;
}

function readCanvasPalette(el: HTMLElement, resolvedTheme: ResolvedThemeId): DynamicCanvasPalette {
  const cs = getComputedStyle(el);
  const v = (name: string, fb: string) => cs.getPropertyValue(name).trim() || fb;
  const isLight = resolvedTheme === "light";
  return {
    surfaceFill: v("--pad-surface", isLight ? "#FFFFFF" : "#101016"),
    bevelOuter: v("--pad-bevel-outer", isLight ? "rgba(24,26,69,0.08)" : "rgba(255,255,255,0.07)"),
    bevelInner: v("--pad-bevel-inner", isLight ? "rgba(24,26,69,0.03)" : "rgba(0,0,0,0.28)"),
    gridMajor: v("--pad-grid-major", isLight ? "rgba(24,26,69,0.085)" : "rgba(255,255,255,0.08)"),
    gridMinor: v("--pad-grid-minor", isLight ? "rgba(24,26,69,0.038)" : "rgba(255,255,255,0.03)"),
    rulerTick: v("--pad-ruler-tick", isLight ? "rgba(24,26,69,0.24)" : "rgba(255,255,255,0.22)"),
    labelInk: v("--ink", isLight ? "#181A45" : "#F4F5FC"),
    labelSubtle: v("--ink-muted", isLight ? "#6C7096" : "#8086A8"),
    borderLine: v("--rim-hairline", isLight ? "rgba(24,26,69,0.12)" : "rgba(255,255,255,0.10)"),
    accentHex: v("--primary", isLight ? "#4347C7" : "#B4B8FF"),
    accentRgb: v("--primary-rgb", isLight ? "67, 71, 199" : "180, 184, 255"),
    onAccentHex: v("--on-primary", isLight ? "#FFFFFF" : "#181A45"),
    coralHex: v("--semantic-coral", "#FF5C77"),
    coralRgb: v("--coral-rgb", "255, 92, 119"),
    limeHex: v("--semantic-lime", "#C6FF66"),
    chipFill: v("--bg-pill", isLight ? "#E4E4EE" : "#1E1E28"),
    minimapBg: v("--bg-card", isLight ? "#ECECF4" : "#16161F"),
    isLight,
  };
}

function zoneToModule(zone: ZoneId): StudioModule {
  if (zone === "LeftRail" || zone === "RightRail" || zone === "TopRail") return "rails";
  if (zone === "BottomGlider" || zone === "BottomSafe") return "glider";
  if (
    zone === "AnchorTopLeft" ||
    zone === "AnchorTopRight" ||
    zone === "AnchorBottomLeft" ||
    zone === "AnchorBottomRight"
  ) {
    return "anchor";
  }
  return "layout";
}

const FONT_FAMILY = '"Plus Jakarta Sans", system-ui, -apple-system, sans-serif';
const RIPPLE_DURATION_MS = 560;
const TRAIL_FADE_MS = 280;

export function TrackpadCanvas({
  telemetryRef,
  ingestFrame,
  pushAnchorRipple,
  showZones,
  onShowZonesChange,
  showTrails,
  onShowTrailsChange,
  simulatorEnabled,
  onSimulatorEnabledChange,
  resolvedTheme,
  accentPalette,
  activeModule,
  onSelectModule,
  widthMm,
  heightMm,
}: TrackpadCanvasProps) {
  const containerRef = useRef<HTMLDivElement>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const paletteRef = useRef<DynamicCanvasPalette | null>(null);
  const hoveredZoneRef = useRef<ZoneId | null>(null);
  const propsRef = useRef({
    showZones,
    showTrails,
    resolvedTheme,
    accentPalette,
    activeModule,
    simulatorEnabled,
  });
  propsRef.current = {
    showZones,
    showTrails,
    resolvedTheme,
    accentPalette,
    activeModule,
    simulatorEnabled,
  };

  // Smooth per-zone alpha lerp state (zero React re-renders per 125 Hz frame).
  const zoneAlphaRef = useRef<Record<string, number>>({
    left: 0,
    right: 0,
    top: 0,
    glider: 0,
    safeL: 0,
    safeR: 0,
    aTL: 0,
    aTR: 0,
    aBL: 0,
    aBR: 0,
    neutral: 0,
  });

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

  // Refresh computed CSS tokens whenever theme or accent palette changes.
  useEffect(() => {
    const el = canvasRef.current ?? document.documentElement;
    paletteRef.current = readCanvasPalette(el, resolvedTheme);
    // Double-read after CSS custom-property transition settles for exact theme contrast.
    const t = window.setTimeout(() => {
      if (canvasRef.current) {
        paletteRef.current = readCanvasPalette(canvasRef.current, resolvedTheme);
      }
    }, 40);
    return () => window.clearTimeout(t);
  }, [resolvedTheme, accentPalette]);

  const emitSimulatedFrame = () => {
    const state = telemetryRef.current;
    const now = performance.now();
    const dt = now - simLastTickRef.current;
    if (simLastTickRef.current > 0 && dt > 0.5 && dt < 250) {
      const instant = Math.min(240, 1000 / dt);
      simEmaHzRef.current =
        simEmaHzRef.current <= 0 ? instant : simEmaHzRef.current * 0.85 + instant * 0.15;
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

    for (const [id, entry] of simPinnedRef.current.entries()) pushEntry(id, entry);
    for (const [id, entry] of simActivePtr.current.entries()) pushEntry(id, entry);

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

  const zoneAtPos = (xNorm: number, yNorm: number): ZoneId => {
    const state = telemetryRef.current;
    return classifyMm(
      xNorm * state.dimensions.width_mm,
      yNorm * state.dimensions.height_mm,
      state.dimensions,
      state.zoneConfig
    );
  };

  const maybePreviewSimAnchor = (xNorm: number, yNorm: number, palm: boolean) => {
    if (palm) return;
    const state = telemetryRef.current;
    if (!state.masterEnabled || !state.anchorConfig.enabled) return;
    const now = performance.now();
    const liftedAt = state.lastAllLiftedMs;
    if (liftedAt !== null && now - liftedAt < state.anchorConfig.lift_cooldown_ms) return;
    const zone = zoneAtPos(xNorm, yNorm);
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
    const pos = toNormalized(e);

    // Click-to-Tune Spatial Flow when Virtual simulator is OFF.
    if (!simulatorEnabled) {
      const zone = zoneAtPos(pos.xNorm, pos.yNorm);
      const targetModule = zoneToModule(zone);
      tactileAudio.playDetentTick(targetModule === "rails" ? 0.62 : targetModule === "anchor" ? 0.5 : 0.42);
      pushAnchorRipple({
        zone,
        padXNorm: pos.xNorm,
        padYNorm: pos.yNorm,
        screenXNorm: pos.xNorm,
        screenYNorm: pos.yNorm,
        undone: false,
        timestampMs: Math.round(performance.now()),
        seq: simSeqRef.current++,
      });
      onSelectModule(targetModule);
      return;
    }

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
    if (wasEmpty) maybePreviewSimAnchor(pos.xNorm, pos.yNorm, e.shiftKey);
    emitSimulatedFrame();
  };

  const handlePointerMove = (e: ReactPointerEvent<HTMLCanvasElement>) => {
    const pos = toNormalized(e);
    if (!simulatorEnabled) {
      hoveredZoneRef.current = zoneAtPos(pos.xNorm, pos.yNorm);
      return;
    }
    const id = (e.pointerId % 9) + 1;
    if (!simActivePtr.current.has(id)) return;
    simActivePtr.current.set(id, { ...pos, palm: e.shiftKey });
    emitSimulatedFrame();
  };

  const handlePointerLeave = () => {
    hoveredZoneRef.current = null;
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

    paletteRef.current = readCanvasPalette(canvas, propsRef.current.resolvedTheme);

    let cssW = 0;
    let cssH = 0;
    let dpr = Math.max(1, window.devicePixelRatio || 1);

    const resize = () => {
      const rect = container.getBoundingClientRect();
      cssW = Math.max(1, Math.round(rect.width));
      cssH = Math.max(1, Math.round(rect.height));
      dpr = Math.max(1, window.devicePixelRatio || 1);
      canvas.width = Math.max(1, Math.round(cssW * dpr));
      canvas.height = Math.max(1, Math.round(cssH * dpr));
    };

    resize();
    const ro = new ResizeObserver(resize);
    ro.observe(container);

    const lerpKey = (key: string, target: number) => {
      const map = zoneAlphaRef.current;
      const cur = map[key] ?? 0;
      const next = cur + (target - cur) * 0.22;
      map[key] = Math.abs(next - target) < 0.002 ? target : next;
      return map[key];
    };

    let rafId = 0;
    const render = (now: number) => {
      const {
        showZones: drawZones,
        showTrails: drawTrails,
        activeModule: focusedMod,
        simulatorEnabled: isSim,
      } = propsRef.current;
      const pal = paletteRef.current ?? readCanvasPalette(canvas, propsRef.current.resolvedTheme);
      const state = telemetryRef.current;
      const dims = state.dimensions;
      const cfg = state.zoneConfig;
      const geom = computeZoneGeometry(dims, cfg);

      const scaleX = cssW / geom.widthMm;
      const scaleY = cssH / geom.heightMm;

      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);

      // Solid opaque canvas backing
      ctx.fillStyle = pal.surfaceFill;
      ctx.fillRect(0, 0, cssW, cssH);

      // Subtle millimeter grid (10 mm minor, 20 mm major)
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

      // Precision 10 mm inner ruler ticks along top and left edges
      ctx.strokeStyle = pal.rulerTick;
      ctx.lineWidth = 1;
      for (let x = 10; x < geom.widthMm; x += 5) {
        const px = Math.round(x * scaleX) + 0.5;
        const len = x % 20 === 0 ? 7 : x % 10 === 0 ? 5 : 3;
        ctx.beginPath();
        ctx.moveTo(px, 0);
        ctx.lineTo(px, len);
        ctx.stroke();
      }
      for (let y = 10; y < geom.heightMm; y += 5) {
        const py = Math.round(y * scaleY) + 0.5;
        const len = y % 20 === 0 ? 7 : y % 10 === 0 ? 5 : 3;
        ctx.beginPath();
        ctx.moveTo(0, py);
        ctx.lineTo(len, py);
        ctx.stroke();
      }

      const activeZones = new Set<ZoneId>();
      for (const c of state.frame.contacts) activeZones.add(c.zone);
      const hovered = !isSim ? hoveredZoneRef.current : null;
      const railTel = state.railTelemetry;
      const armedPulse = 0.6 + 0.4 * Math.sin(now * 0.012);

      const isRailLocked = (name: "Brightness" | "Volume" | "Timeline") =>
        railTel.rail === name && railTel.phase === "Active";
      const isRailArmed = (name: "Brightness" | "Volume" | "Timeline") =>
        railTel.rail === name && railTel.phase === "Armed";

      const cooldownMs = state.anchorConfig.lift_cooldown_ms;
      const elapsedSinceLift =
        state.lastAllLiftedMs === null ? cooldownMs + 1 : now - state.lastAllLiftedMs;
      const inCooldown =
        state.masterEnabled &&
        state.anchorConfig.enabled &&
        state.frame.contacts.length === 0 &&
        state.lastAllLiftedMs !== null &&
        elapsedSinceLift < cooldownMs;
      const cooldownRemaining = inCooldown ? Math.max(0, Math.ceil(cooldownMs - elapsedSinceLift)) : 0;

      if (drawZones) {
        const lPx = geom.innerLeftMm * scaleX;
        const rStartPx = geom.innerRightMm * scaleX;
        const rPx = cssW - rStartPx;
        const tPx = geom.innerTopMm * scaleY;
        const bStartPx = geom.innerBottomMm * scaleY;
        const bPx = cssH - bStartPx;
        const innerWPx = rStartPx - lPx;

        // Left Rail (Brightness — Deep Teal)
        if (cfg.left_rail_mm > 0) {
          const locked = isRailLocked("Brightness");
          const armed = isRailArmed("Brightness");
          const hit = activeZones.has("LeftRail") || hovered === "LeftRail" || locked || armed;
          const target = locked ? 0.42 : hit ? 0.28 : focusedMod === "rails" ? 0.20 : 0.12;
          const a = lerpKey("left", pal.isLight ? target * 0.85 : target);
          ctx.fillStyle = `rgba(32, 185, 174, ${a.toFixed(3)})`;
          ctx.fillRect(0, 0, lPx, cssH);
          ctx.strokeStyle = locked
            ? "rgba(45, 212, 191, 0.95)"
            : armed
              ? `rgba(45, 212, 191, ${armedPulse.toFixed(2)})`
              : `rgba(32, 185, 174, ${(hit ? 0.65 : 0.36).toFixed(2)})`;
          ctx.lineWidth = locked ? 2.4 : armed ? 1.9 : 1.1;
          ctx.beginPath();
          ctx.moveTo(lPx, 0);
          ctx.lineTo(lPx, cssH);
          ctx.stroke();
          drawVerticalLabel(ctx, "Brightness", lPx * 0.5, cssH * 0.5, pal.labelInk);
        }

        // Right Rail (Volume — Deep Royal Blue)
        if (cfg.right_rail_mm > 0) {
          const locked = isRailLocked("Volume");
          const armed = isRailArmed("Volume");
          const hit = activeZones.has("RightRail") || hovered === "RightRail" || locked || armed;
          const target = locked ? 0.42 : hit ? 0.28 : focusedMod === "rails" ? 0.20 : 0.12;
          const a = lerpKey("right", pal.isLight ? target * 0.85 : target);
          ctx.fillStyle = `rgba(74, 128, 255, ${a.toFixed(3)})`;
          ctx.fillRect(rStartPx, 0, rPx, cssH);
          ctx.strokeStyle = locked
            ? "rgba(96, 165, 250, 0.95)"
            : armed
              ? `rgba(96, 165, 250, ${armedPulse.toFixed(2)})`
              : `rgba(74, 128, 255, ${(hit ? 0.65 : 0.36).toFixed(2)})`;
          ctx.lineWidth = locked ? 2.4 : armed ? 1.9 : 1.1;
          ctx.beginPath();
          ctx.moveTo(rStartPx, 0);
          ctx.lineTo(rStartPx, cssH);
          ctx.stroke();
          drawVerticalLabel(ctx, "Volume", rStartPx + rPx * 0.5, cssH * 0.5, pal.labelInk);
        }

        // Top Rail (Timeline — Deep Plum)
        if (cfg.top_rail_mm > 0) {
          const locked = isRailLocked("Timeline");
          const armed = isRailArmed("Timeline");
          const hit = activeZones.has("TopRail") || hovered === "TopRail" || locked || armed;
          const target = locked ? 0.42 : hit ? 0.26 : focusedMod === "rails" ? 0.19 : 0.11;
          const a = lerpKey("top", pal.isLight ? target * 0.85 : target);
          ctx.fillStyle = `rgba(168, 85, 247, ${a.toFixed(3)})`;
          ctx.fillRect(lPx, 0, innerWPx, tPx);
          ctx.strokeStyle = locked
            ? "rgba(192, 132, 252, 0.95)"
            : armed
              ? `rgba(192, 132, 252, ${armedPulse.toFixed(2)})`
              : `rgba(168, 85, 247, ${(hit ? 0.62 : 0.34).toFixed(2)})`;
          ctx.lineWidth = locked ? 2.4 : armed ? 1.9 : 1.1;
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

        // Bottom Strip: Palm corner guards + Warm Bronze App Glider
        if (cfg.bottom_safe_mm > 0) {
          const glPx = geom.gliderLeftMm * scaleX;
          const grPx = geom.gliderRightMm * scaleX;
          const gwPx = Math.max(0, grPx - glPx);
          const gTel = state.gliderTelemetry;
          const gLocked = gTel.phase === "Active";
          const gArmed = gTel.phase === "Armed";
          const gCancel = gLocked && gTel.cancelHover;

          if (glPx > lPx) {
            const la = lerpKey("safeL", activeZones.has("BottomSafe") || hovered === "BottomSafe" ? 0.16 : 0.08);
            ctx.fillStyle = pal.isLight
              ? `rgba(71, 85, 105, ${la.toFixed(3)})`
              : `rgba(148, 163, 184, ${la.toFixed(3)})`;
            ctx.fillRect(lPx, bStartPx, glPx - lPx, bPx);
          }
          if (rStartPx > grPx) {
            const ra = lerpKey("safeR", activeZones.has("BottomSafe") || hovered === "BottomSafe" ? 0.16 : 0.08);
            ctx.fillStyle = pal.isLight
              ? `rgba(71, 85, 105, ${ra.toFixed(3)})`
              : `rgba(148, 163, 184, ${ra.toFixed(3)})`;
            ctx.fillRect(grPx, bStartPx, rStartPx - grPx, bPx);
          }

          if (gwPx > 2) {
            const gHit =
              activeZones.has("BottomGlider") || hovered === "BottomGlider" || gLocked || gArmed;
            const ga = lerpKey(
              "glider",
              gLocked ? 0.44 : gHit ? 0.30 : focusedMod === "glider" ? 0.25 : 0.16
            );
            ctx.fillStyle = gCancel
              ? `rgba(${pal.coralRgb}, 0.32)`
              : `rgba(212, 154, 58, ${(pal.isLight ? ga * 0.92 : ga).toFixed(3)})`;
            ctx.fillRect(glPx, bStartPx, gwPx, bPx);

            ctx.strokeStyle = gCancel
              ? pal.coralHex
              : gLocked
                ? "rgba(240, 185, 84, 0.95)"
                : gArmed
                  ? `rgba(240, 185, 84, ${armedPulse.toFixed(2)})`
                  : `rgba(212, 154, 58, ${(gHit ? 0.65 : 0.38).toFixed(2)})`;
            ctx.lineWidth = gLocked ? 2.4 : gArmed ? 1.9 : 1.1;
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
              ctx.fillStyle = gCancel ? pal.coralHex : pal.labelInk;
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
          key: string;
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
          { key: "aTL", zone: "AnchorTopLeft", x: lPx, y: tPx, w: cx - lPx, h: cy - tPx, bx: lPx + 12, by: tPx + 12, sx: 1, sy: 1 },
          { key: "aTR", zone: "AnchorTopRight", x: cx, y: tPx, w: rStartPx - cx, h: cy - tPx, bx: rStartPx - 12, by: tPx + 12, sx: -1, sy: 1 },
          { key: "aBL", zone: "AnchorBottomLeft", x: lPx, y: cy, w: cx - lPx, h: bStartPx - cy, bx: lPx + 12, by: bStartPx - 12, sx: 1, sy: -1 },
          { key: "aBR", zone: "AnchorBottomRight", x: cx, y: cy, w: rStartPx - cx, h: bStartPx - cy, bx: rStartPx - 12, by: bStartPx - 12, sx: -1, sy: -1 },
        ];

        for (const a of anchors) {
          const hit = activeZones.has(a.zone) || hovered === a.zone;
          const target = hit ? 0.19 : focusedMod === "anchor" ? 0.11 : 0.055;
          const alpha = lerpKey(a.key, target);
          ctx.fillStyle = `rgba(${pal.accentRgb}, ${alpha.toFixed(3)})`;
          ctx.fillRect(a.x, a.y, a.w, a.h);

          ctx.strokeStyle = `rgba(${pal.accentRgb}, ${(hit ? 0.85 : focusedMod === "anchor" ? 0.56 : 0.34).toFixed(2)})`;
          ctx.lineWidth = hit ? 2.2 : 1.5;
          ctx.lineCap = "round";
          ctx.beginPath();
          ctx.moveTo(a.bx + a.sx * 16, a.by);
          ctx.lineTo(a.bx, a.by);
          ctx.lineTo(a.bx, a.by + a.sy * 16);
          ctx.stroke();
        }

        // Neutral Center Safe Box (G2 squircle)
        const nx = geom.neutralLeftMm * scaleX;
        const ny = geom.neutralTopMm * scaleY;
        const nw = (geom.neutralRightMm - geom.neutralLeftMm) * scaleX;
        const nh = (geom.neutralBottomMm - geom.neutralTopMm) * scaleY;
        const neutralHit = activeZones.has("NeutralCenter") || hovered === "NeutralCenter";
        const na = lerpKey("neutral", neutralHit ? 0.14 : focusedMod === "layout" ? 0.08 : 0.035);

        ctx.save();
        ctx.translate(nx, ny);
        const neutralPath = new Path2D(
          buildG2SquirclePath(nw, nh, Math.min(20, nw * 0.16, nh * 0.2), 0.6, 0)
        );
        ctx.fillStyle = `rgba(${pal.accentRgb}, ${na.toFixed(3)})`;
        ctx.fill(neutralPath);
        ctx.setLineDash([5, 5]);
        if (inCooldown) {
          const pulse = 0.45 + 0.45 * Math.sin(now * 0.015);
          ctx.strokeStyle = `rgba(${pal.accentRgb}, ${pulse.toFixed(2)})`;
          ctx.lineWidth = 1.9;
        } else {
          ctx.strokeStyle = `rgba(${pal.accentRgb}, ${(neutralHit ? 0.65 : 0.32).toFixed(2)})`;
          ctx.lineWidth = neutralHit ? 1.5 : 1;
        }
        ctx.stroke(neutralPath);
        ctx.restore();

        ctx.font = `500 11px ${FONT_FAMILY}`;
        ctx.fillStyle = neutralHit ? pal.labelInk : pal.labelSubtle;
        ctx.textAlign = "center";
        ctx.textBaseline = "middle";
        ctx.fillText(`Neutral center · ${Math.round(cfg.neutral_center_ratio * 100)}%`, cx, cy - 12);

        const stateLabel =
          !state.masterEnabled || !state.anchorConfig.enabled
            ? "Anchor paused"
            : inCooldown
              ? `Relative window · ${cooldownRemaining} ms`
              : "Anchor ready";
        ctx.font = `600 10.5px ${FONT_FAMILY}`;
        const pillW = ctx.measureText(stateLabel).width + 18;
        const pillX = cx - pillW * 0.5;
        const pillY = cy + 4;
        ctx.save();
        ctx.translate(pillX, pillY);
        const pillPath = new Path2D(buildG2SquirclePath(pillW, 21, 10.5, 0.6, 0));
        ctx.fillStyle = pal.chipFill;
        ctx.fill(pillPath);
        ctx.strokeStyle = inCooldown ? pal.accentHex : pal.borderLine;
        ctx.lineWidth = 1;
        ctx.stroke(pillPath);
        ctx.restore();
        ctx.fillStyle = inCooldown ? pal.accentHex : pal.labelInk;
        ctx.fillText(stateLabel, cx, pillY + 11);
      }

      // Recessed inner bevel frame around the trackpad surface
      ctx.save();
      const outerBevel = new Path2D(buildG2SquirclePath(cssW, cssH, 27.5, 0.6, 0.5));
      ctx.strokeStyle = pal.bevelOuter;
      ctx.lineWidth = 1;
      ctx.stroke(outerBevel);
      const innerBevel = new Path2D(buildG2SquirclePath(cssW, cssH, 26, 0.6, 2));
      ctx.strokeStyle = pal.bevelInner;
      ctx.lineWidth = 1.5;
      ctx.stroke(innerBevel);
      ctx.restore();

      // Expanding click/anchor ripples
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
        const radius = 8 + easeOut * 44;
        const alpha = (1 - t) * 0.85;
        ctx.strokeStyle = rip.event.undone
          ? `rgba(${pal.coralRgb}, ${alpha.toFixed(3)})`
          : `rgba(${pal.accentRgb}, ${alpha.toFixed(3)})`;
        ctx.lineWidth = 2.4 * (1 - t * 0.5);
        ctx.beginPath();
        ctx.arc(rx, ry, radius, 0, Math.PI * 2);
        ctx.stroke();
      }

      // Silky quadratic-interpolated tapered motion trails fading over 280 ms
      if (drawTrails) {
        for (const [id, trail] of state.trails.entries()) {
          if (trail.length < 2) continue;
          const last = trail[trail.length - 1];
          if (now - last.ageMs > TRAIL_FADE_MS) {
            if (!state.frame.contacts.some((c) => c.id === id)) {
              state.trails.delete(id);
            }
            continue;
          }

          for (let i = 1; i < trail.length; i++) {
            const p0 = trail[i - 1];
            const p1 = trail[i];
            const p2 = trail[Math.min(i + 1, trail.length - 1)];
            const life = 1 - Math.min(1, (now - p1.ageMs) / TRAIL_FADE_MS);
            const prog = i / trail.length;
            const segAlpha = prog * life * 0.68;
            if (segAlpha <= 0.015) continue;

            const mx0 = ((p0.xNorm + p1.xNorm) * 0.5) * cssW;
            const my0 = ((p0.yNorm + p1.yNorm) * 0.5) * cssH;
            const cx1 = p1.xNorm * cssW;
            const cy1 = p1.yNorm * cssH;
            const mx1 = ((p1.xNorm + p2.xNorm) * 0.5) * cssW;
            const my1 = ((p1.yNorm + p2.yNorm) * 0.5) * cssH;

            ctx.strokeStyle = p1.confidence
              ? `rgba(${pal.accentRgb}, ${segAlpha.toFixed(3)})`
              : `rgba(${pal.coralRgb}, ${segAlpha.toFixed(3)})`;
            ctx.lineWidth = 1.6 + prog * 5.2;
            ctx.lineCap = "round";
            ctx.beginPath();
            ctx.moveTo(mx0, my0);
            ctx.quadraticCurveTo(cx1, cy1, mx1, my1);
            ctx.stroke();
          }
        }
      }

      // Active contacts with concentric ellipse rings
      for (const contact of state.frame.contacts) {
        const px = contact.x_norm * cssW;
        const py = contact.y_norm * cssH;
        const rx = Math.max(11, (contact.width_mm > 0 ? contact.width_mm : 12) * 0.5 * scaleX);
        const ry = Math.max(11, (contact.height_mm > 0 ? contact.height_mm : 12) * 0.5 * scaleY);
        const glowR = Math.max(rx, ry) * 2.1;
        const isPalm = !contact.confidence;

        const grad = ctx.createRadialGradient(px, py, Math.min(rx, ry) * 0.25, px, py, glowR);
        grad.addColorStop(
          0,
          isPalm ? `rgba(${pal.coralRgb}, 0.34)` : `rgba(${pal.accentRgb}, 0.32)`
        );
        grad.addColorStop(1, "rgba(0,0,0,0)");
        ctx.fillStyle = grad;
        ctx.beginPath();
        ctx.arc(px, py, glowR, 0, Math.PI * 2);
        ctx.fill();

        // Outer concentric ring
        ctx.save();
        ctx.beginPath();
        if (Math.abs(rx - ry) < 1.5) ctx.arc(px, py, (rx + ry) * 0.5 + 5, 0, Math.PI * 2);
        else ctx.ellipse(px, py, rx + 5.5, ry + 5.5, 0, 0, Math.PI * 2);
        if (isPalm) {
          ctx.setLineDash([5, 4]);
          ctx.lineWidth = 2;
          ctx.strokeStyle = pal.coralHex;
        } else {
          ctx.lineWidth = 1.3;
          ctx.strokeStyle = `rgba(${pal.accentRgb}, 0.45)`;
        }
        ctx.stroke();
        ctx.restore();

        // Core contact ellipse
        ctx.beginPath();
        if (Math.abs(rx - ry) < 1.5) ctx.arc(px, py, (rx + ry) * 0.5, 0, Math.PI * 2);
        else ctx.ellipse(px, py, rx, ry, 0, 0, Math.PI * 2);
        ctx.fillStyle = isPalm ? `rgba(${pal.coralRgb}, 0.26)` : pal.accentHex;
        ctx.fill();
        if (isPalm) {
          ctx.strokeStyle = pal.coralHex;
          ctx.lineWidth = 2;
          ctx.stroke();
        }

        ctx.font = `700 12px ${FONT_FAMILY}`;
        ctx.fillStyle = isPalm ? pal.coralHex : pal.onAccentHex;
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
        ctx.fillStyle = isPalm ? pal.coralHex : pal.labelInk;
        ctx.textAlign = "left";
        ctx.textBaseline = "middle";
        ctx.fillText(coordLabel, bx + 6, by + 10.5);
      }

      // Corner mini screen diagram showing last real anchor warp landing point
      const lastEv = state.lastAnchorEvent;
      if (isSim && lastEv && now - lastEv.receivedAtMs < 2400) {
        const mw = 64;
        const mh = 40;
        const mx = cssW - mw - 14 - cfg.right_rail_mm * scaleX;
        const my = cssH - mh - 12 - cfg.bottom_safe_mm * scaleY;
        const fade = now - lastEv.receivedAtMs > 1900 ? (2400 - (now - lastEv.receivedAtMs)) / 500 : 1;

        ctx.save();
        ctx.globalAlpha = Math.max(0, Math.min(1, fade));
        ctx.translate(mx, my);
        const box = new Path2D(buildG2SquirclePath(mw, mh, 8, 0.6, 0));
        ctx.fillStyle = pal.minimapBg;
        ctx.fill(box);
        ctx.strokeStyle = lastEv.event.undone ? pal.coralHex : pal.borderLine;
        ctx.lineWidth = 1.2;
        ctx.stroke(box);

        const dx = 6 + lastEv.event.screenXNorm * (mw - 12);
        const dy = 6 + lastEv.event.screenYNorm * (mh - 12);
        ctx.fillStyle = lastEv.event.undone ? pal.coralHex : pal.accentHex;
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

      // Quiet canvas hint when idle
      if (state.frame.contacts.length === 0) {
        ctx.font = `500 11.5px ${FONT_FAMILY}`;
        ctx.fillStyle = pal.labelSubtle;
        ctx.textAlign = "center";
        ctx.textBaseline = "middle";
        ctx.fillText(
          isSim
            ? "Drag to simulate · Shift+drag for palm · Alt+click to pin"
            : "Touch hardware live or click any zone to tune it",
          cssW * 0.5,
          cssH * 0.5 + (drawZones ? 46 : 0)
        );
      }

      rafId = window.requestAnimationFrame(render);
    };

    rafId = window.requestAnimationFrame(render);
    return () => {
      window.cancelAnimationFrame(rafId);
      ro.disconnect();
    };
  }, [telemetryRef]);

  const aspectRatio = `${Math.max(1, widthMm)} / ${Math.max(1, heightMm)}`;

  return (
    <div className="pad-column-body">
      <div className="pad-frame-outer">
        <div
          ref={containerRef}
          className="pad-aspect-box"
          style={{ aspectRatio }}
        >
          <G2Surface radius={28} smoothing={0.6} className="pad-glass-surface">
            <canvas
              ref={canvasRef}
              className={`trackpad-canvas ${simulatorEnabled ? "is-sim" : "is-inspect"}`}
              onPointerDown={handlePointerDown}
              onPointerMove={handlePointerMove}
              onPointerUp={handlePointerUp}
              onPointerCancel={handlePointerUp}
              onPointerLeave={handlePointerLeave}
              onDoubleClick={handleDoubleClick}
            />
          </G2Surface>
        </div>
      </div>

      {/* Bottom slim Canvas Utility Strip */}
      <G2Surface radius={18} smoothing={0.6} className="canvas-utility-strip">
        <div className="utility-toggles">
          <OvershootToggle label="Zones" checked={showZones} onChange={onShowZonesChange} />
          <OvershootToggle label="Trails" checked={showTrails} onChange={onShowTrailsChange} />
          <OvershootToggle
            label="Simulator"
            checked={simulatorEnabled}
            onChange={onSimulatorEnabledChange}
          />
        </div>
        <span className="utility-hint">
          {simulatorEnabled ? "Pointer simulation active" : "Click any zone on the pad to tune it"}
        </span>
      </G2Surface>
    </div>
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
