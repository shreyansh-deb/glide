import { useCallback, useEffect, useRef, useState } from "react";
import { tactileAudio } from "./audio/sfx";
import { AnchorCursorCard } from "./components/AnchorCursorCard";
import { AppGliderCard } from "./components/AppGliderCard";
import { AppGliderPill } from "./components/AppGliderPill";
import { EdgeRailsCard } from "./components/EdgeRailsCard";
import { HardwareInspector } from "./components/HardwareInspector";
import { HeaderBar } from "./components/HeaderBar";
import { HudPill } from "./components/HudPill";
import { PermissionBanner } from "./components/PermissionBanner";
import { SystemView } from "./components/SystemView";
import { TelemetryRibbon } from "./components/TelemetryRibbon";
import { TrackpadCanvas } from "./components/TrackpadCanvas";
import { ZoneControlsCard } from "./components/ZoneControlsCard";
import { useTelemetry } from "./hooks/useTelemetry";
import { SegmentedPill } from "./ui/SegmentedPill";
import { ToastStack, type ToastItem } from "./ui/ToastStack";
import type {
  AccentPaletteId,
  AppView,
  ResolvedThemeId,
  StudioModule,
  ThemeId,
} from "./types";

const MODULE_OPTIONS: { id: StudioModule; label: string }[] = [
  { id: "layout", label: "Layout" },
  { id: "rails", label: "Rails" },
  { id: "anchor", label: "Anchor" },
  { id: "glider", label: "Glider" },
];

const MODULE_ORDER: StudioModule[] = ["layout", "rails", "anchor", "glider"];

function getSystemIsDark(): boolean {
  if (typeof window === "undefined" || !window.matchMedia) return true;
  return window.matchMedia("(prefers-color-scheme: dark)").matches;
}

function getWindowRole(): "main" | "hud" | "glider" {
  if (typeof window === "undefined") return "main";
  const w = new URLSearchParams(window.location.search).get("window");
  if (w === "hud") return "hud";
  if (w === "glider") return "glider";
  return "main";
}

function MainApp() {
  const [theme, setTheme] = useState<ThemeId>("oled");
  const [accentPalette, setAccentPalette] = useState<AccentPaletteId>("orion");
  const [activeView, setActiveView] = useState<AppView>("studio");
  const [viewDir, setViewDir] = useState<1 | -1>(1);
  const [activeModule, setActiveModule] = useState<StudioModule>("layout");
  const [moduleDir, setModuleDir] = useState<1 | -1>(1);
  const [systemDark, setSystemDark] = useState<boolean>(getSystemIsDark);
  const [showZones, setShowZones] = useState(true);
  const [showTrails, setShowTrails] = useState(true);
  const [toasts, setToasts] = useState<ToastItem[]>([]);
  const toastSeqRef = useRef(1);

  const pushToast = useCallback((message: string, tone: "ok" | "info" | "warn" = "info") => {
    const id = toastSeqRef.current++;
    setToasts((prev) => [...prev.slice(-4), { id, message, tone }]);
    window.setTimeout(() => {
      setToasts((prev) => prev.filter((t) => t.id !== id));
    }, 3200);
  }, []);

  const dismissToast = useCallback((id: number) => {
    setToasts((prev) => prev.filter((t) => t.id !== id));
  }, []);

  const handleHydrateTheme = useCallback((next: ThemeId) => {
    setTheme(next);
  }, []);

  const handleHydrateAccent = useCallback((next: AccentPaletteId) => {
    setAccentPalette(next);
  }, []);

  const {
    deviceInfo,
    zoneConfig,
    railConfig,
    anchorConfig,
    gliderConfig,
    exclusionConfig,
    runtimeStatus,
    runningApps,
    runningAppCount,
    masterEnabled,
    railTelemetry,
    gliderTelemetry,
    permissionStatus,
    hapticsEnabled,
    audioProfile,
    launchAtLogin,
    minimizeToTray,
    panicShortcut,
    settingsHydrated,
    configError,
    anchorError,
    snapshot,
    simulatorEnabled,
    setSimulatorEnabled,
    mutableRef,
    ingestFrame,
    pushAnchorRipple,
    updateZoneConfig,
    updateRailConfig,
    updateAnchorConfig,
    updateGliderConfig,
    updateExclusionConfig,
    previewGlider,
    setMasterEnabled,
    setHapticsEnabled,
    setAudioProfile,
    setMinimizeToTray,
    setLaunchAtLogin,
    requestAccessibilityPermission,
    syncThemeToHud,
    exportSettingsJson,
    importSettingsJson,
    resetAllSettings,
  } = useTelemetry(handleHydrateTheme, handleHydrateAccent, theme, accentPalette);

  useEffect(() => {
    const unlock = () => tactileAudio.unlock();
    window.addEventListener("pointerdown", unlock, { passive: true, once: true });
    return () => window.removeEventListener("pointerdown", unlock);
  }, []);

  useEffect(() => {
    if (typeof window === "undefined" || !window.matchMedia) return;
    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    const onChange = (e: MediaQueryListEvent) => setSystemDark(e.matches);
    mq.addEventListener("change", onChange);
    return () => mq.removeEventListener("change", onChange);
  }, []);

  const resolvedTheme: ResolvedThemeId =
    theme === "system" ? (systemDark ? "dark" : "light") : theme;
  const isDark = resolvedTheme !== "light";

  useEffect(() => {
    const root = document.documentElement;
    root.dataset.theme = resolvedTheme;
    root.dataset.accent = accentPalette;
    root.style.colorScheme = isDark ? "dark" : "light";
    syncThemeToHud(theme, accentPalette, false);
  }, [resolvedTheme, accentPalette, isDark, theme, syncThemeToHud]);

  const handleUserThemeChange = useCallback(
    (next: ThemeId) => {
      setTheme(next);
      if (settingsHydrated) {
        syncThemeToHud(next, accentPalette, true);
      }
    },
    [settingsHydrated, accentPalette, syncThemeToHud]
  );

  const handleAccentChange = useCallback(
    (next: AccentPaletteId) => {
      setAccentPalette(next);
      tactileAudio.playDetentTick(0.66);
      if (settingsHydrated) {
        syncThemeToHud(theme, next, true);
      }
      pushToast(`Accent set to ${next[0].toUpperCase() + next.slice(1)}`, "info");
    },
    [settingsHydrated, theme, syncThemeToHud, pushToast]
  );

  const handleViewChange = useCallback(
    (next: AppView) => {
      if (next === activeView) return;
      setViewDir(next === "system" ? 1 : -1);
      setActiveView(next);
    },
    [activeView]
  );

  const handleModuleChange = useCallback(
    (next: StudioModule) => {
      if (next === activeModule) return;
      const prevIdx = MODULE_ORDER.indexOf(activeModule);
      const nextIdx = MODULE_ORDER.indexOf(next);
      setModuleDir(nextIdx >= prevIdx ? 1 : -1);
      setActiveModule(next);
    },
    [activeModule]
  );

  return (
    <div className="app-shell">
      <HeaderBar
        deviceInfo={deviceInfo}
        hz={snapshot.hz}
        activeCount={snapshot.activeCount}
        simulatorEnabled={simulatorEnabled}
        masterEnabled={masterEnabled}
        onMasterEnabledChange={setMasterEnabled}
        theme={theme}
        onThemeChange={handleUserThemeChange}
        activeView={activeView}
        onViewChange={handleViewChange}
        runtimeStatus={runtimeStatus}
      />

      <PermissionBanner
        status={permissionStatus}
        onRequestGrant={requestAccessibilityPermission}
      />

      <div
        key={activeView}
        className={`view-transition ${viewDir > 0 ? "dir-fwd" : "dir-back"}`}
      >
        {activeView === "system" ? (
          <SystemView
            exclusionConfig={exclusionConfig}
            runtimeStatus={runtimeStatus}
            runningApps={runningApps}
            permissionStatus={permissionStatus}
            minimizeToTray={minimizeToTray}
            launchAtLogin={launchAtLogin}
            panicShortcut={panicShortcut}
            accentPalette={accentPalette}
            isLightTheme={!isDark}
            onAccentPaletteChange={handleAccentChange}
            onExclusionConfigChange={updateExclusionConfig}
            onMinimizeToTrayChange={setMinimizeToTray}
            onLaunchAtLoginChange={setLaunchAtLogin}
            onRequestAccessibility={requestAccessibilityPermission}
            onExportJson={exportSettingsJson}
            onImportJson={importSettingsJson}
            onResetDefaults={resetAllSettings}
            onToast={pushToast}
          />
        ) : (
          <main className="studio-layout-v2" aria-label="Trackpad Studio workspace">
            {/* Left Stage (~62% width): Telemetry Ribbon + Retina Canvas + Utility Strip */}
            <section className="studio-left-stage" aria-label="Live trackpad visualizer">
              <TelemetryRibbon
                snapshot={snapshot}
                railTelemetry={railTelemetry}
                gliderTelemetry={gliderTelemetry}
                masterEnabled={masterEnabled}
                anchorEnabled={anchorConfig.enabled}
                pausedReason={runtimeStatus.pause_state.matched_reason}
              />

              <TrackpadCanvas
                telemetryRef={mutableRef}
                ingestFrame={ingestFrame}
                pushAnchorRipple={pushAnchorRipple}
                showZones={showZones}
                onShowZonesChange={setShowZones}
                showTrails={showTrails}
                onShowTrailsChange={setShowTrails}
                simulatorEnabled={simulatorEnabled}
                onSimulatorEnabledChange={setSimulatorEnabled}
                resolvedTheme={resolvedTheme}
                accentPalette={accentPalette}
                activeModule={activeModule}
                onSelectModule={handleModuleChange}
                widthMm={deviceInfo.dimensions_mm.width_mm}
                heightMm={deviceInfo.dimensions_mm.height_mm}
              />
            </section>

            {/* Right Control Deck (~38% width, fixed-height module deck) */}
            <aside className="studio-right-deck" aria-label="Module controls">
              <div className="deck-tabs-wrap">
                <SegmentedPill
                  options={MODULE_OPTIONS}
                  value={activeModule}
                  onChange={handleModuleChange}
                  ariaLabel="Control module"
                  role="tablist"
                  size="md"
                  fullWidth
                />
              </div>

              <div className="deck-module-stage">
                <div
                  key={activeModule}
                  className={`module-transition ${moduleDir > 0 ? "dir-fwd" : "dir-back"}`}
                >
                  {activeModule === "layout" && (
                    <ZoneControlsCard
                      zoneConfig={zoneConfig}
                      configError={configError}
                      onZoneConfigChange={updateZoneConfig}
                    />
                  )}
                  {activeModule === "rails" && (
                    <EdgeRailsCard
                      railConfig={railConfig}
                      onRailConfigChange={updateRailConfig}
                      hapticsEnabled={hapticsEnabled}
                      onHapticsChange={setHapticsEnabled}
                      audioProfile={audioProfile}
                      onAudioProfileChange={setAudioProfile}
                    />
                  )}
                  {activeModule === "anchor" && (
                    <AnchorCursorCard
                      anchorConfig={anchorConfig}
                      configError={anchorError}
                      onAnchorConfigChange={updateAnchorConfig}
                    />
                  )}
                  {activeModule === "glider" && (
                    <AppGliderCard
                      gliderConfig={gliderConfig}
                      zoneConfig={zoneConfig}
                      runningAppCount={runningAppCount}
                      onGliderConfigChange={updateGliderConfig}
                      onZoneConfigChange={updateZoneConfig}
                      onPreviewGlider={previewGlider}
                    />
                  )}
                </div>
              </div>

              <div className="deck-bottom-inspector">
                <HardwareInspector deviceInfo={deviceInfo} />
              </div>
            </aside>
          </main>
        )}
      </div>

      <ToastStack toasts={toasts} onDismiss={dismissToast} />
    </div>
  );
}

export function App() {
  const role = getWindowRole();
  if (role === "hud") return <HudPill />;
  if (role === "glider") return <AppGliderPill />;
  return <MainApp />;
}
