import { useEffect, useState } from "react";
import { tactileAudio } from "./audio/sfx";
import { AnchorCursorCard } from "./components/AnchorCursorCard";
import { AppGliderCard } from "./components/AppGliderCard";
import { AppGliderPill } from "./components/AppGliderPill";
import { EdgeRailsCard } from "./components/EdgeRailsCard";
import { HeaderBar } from "./components/HeaderBar";
import { HardwareInspector } from "./components/HardwareInspector";
import { HudPill } from "./components/HudPill";
import { PermissionBanner } from "./components/PermissionBanner";
import { TelemetryCard } from "./components/TelemetryCard";
import { TrackpadCanvas } from "./components/TrackpadCanvas";
import { ZoneControlsCard } from "./components/ZoneControlsCard";
import { useTelemetry } from "./hooks/useTelemetry";
import type { ResolvedThemeId, ThemeId } from "./types";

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
  const [systemDark, setSystemDark] = useState<boolean>(getSystemIsDark);
  const [showZones, setShowZones] = useState(true);
  const [showTrails, setShowTrails] = useState(true);

  const {
    deviceInfo,
    zoneConfig,
    railConfig,
    anchorConfig,
    gliderConfig,
    masterEnabled,
    railTelemetry,
    gliderTelemetry,
    runningAppCount,
    permissionStatus,
    hapticsEnabled,
    audioProfile,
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
    previewGlider,
    setMasterEnabled,
    setHapticsEnabled,
    setAudioProfile,
    requestAccessibilityPermission,
    syncThemeToHud,
  } = useTelemetry();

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
    root.style.colorScheme = isDark ? "dark" : "light";
    syncThemeToHud(theme);
  }, [resolvedTheme, isDark, theme, syncThemeToHud]);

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
        onThemeChange={setTheme}
      />

      <PermissionBanner
        status={permissionStatus}
        onRequestGrant={requestAccessibilityPermission}
      />

      <main className="studio-layout">
        <TrackpadCanvas
          telemetryRef={mutableRef}
          ingestFrame={ingestFrame}
          pushAnchorRipple={pushAnchorRipple}
          showZones={showZones}
          showTrails={showTrails}
          simulatorEnabled={simulatorEnabled}
          resolvedTheme={resolvedTheme}
          widthMm={deviceInfo.dimensions_mm.width_mm}
          heightMm={deviceInfo.dimensions_mm.height_mm}
        />

        <aside className="bento-column" aria-label="Telemetry and controls">
          <TelemetryCard
            snapshot={snapshot}
            railTelemetry={railTelemetry}
            gliderTelemetry={gliderTelemetry}
          />
          <AppGliderCard
            gliderConfig={gliderConfig}
            zoneConfig={zoneConfig}
            runningAppCount={runningAppCount}
            onGliderConfigChange={updateGliderConfig}
            onZoneConfigChange={updateZoneConfig}
            onPreviewGlider={previewGlider}
          />
          <AnchorCursorCard
            anchorConfig={anchorConfig}
            configError={anchorError}
            onAnchorConfigChange={updateAnchorConfig}
          />
          <EdgeRailsCard
            railConfig={railConfig}
            onRailConfigChange={updateRailConfig}
            hapticsEnabled={hapticsEnabled}
            onHapticsChange={setHapticsEnabled}
            audioProfile={audioProfile}
            onAudioProfileChange={setAudioProfile}
          />
          <ZoneControlsCard
            zoneConfig={zoneConfig}
            configError={configError}
            onZoneConfigChange={updateZoneConfig}
            showZones={showZones}
            onShowZonesChange={setShowZones}
            showTrails={showTrails}
            onShowTrailsChange={setShowTrails}
            simulatorEnabled={simulatorEnabled}
            onSimulatorEnabledChange={setSimulatorEnabled}
          />
          <HardwareInspector deviceInfo={deviceInfo} />
        </aside>
      </main>
    </div>
  );
}

export function App() {
  const role = getWindowRole();
  if (role === "hud") return <HudPill />;
  if (role === "glider") return <AppGliderPill />;
  return <MainApp />;
}
