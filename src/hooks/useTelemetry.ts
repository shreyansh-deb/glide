import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { tactileAudio } from "../audio/sfx";
import {
  DEFAULT_ANCHOR_CONFIG,
  DEFAULT_DIMENSIONS_MM,
  DEFAULT_EXCLUSION_CONFIG,
  DEFAULT_GLIDER_CONFIG,
  DEFAULT_RAIL_CONFIG,
  DEFAULT_ZONE_CONFIG,
  type AccentPaletteId,
  type ActiveRuntimeStatus,
  type AnchorConfig,
  type AnchorEventPayload,
  type AppEntry,
  type AudioProfile,
  type DeviceInfo,
  type ExclusionConfig,
  type GlideSettings,
  type GliderConfig,
  type GliderTelemetry,
  type PadDimensionsMm,
  type PermissionStatus,
  type RailConfig,
  type RailKind,
  type RailTelemetry,
  type ThemeId,
  type TouchContact,
  type TouchFrame,
  type ZoneConfig,
} from "../types";
import { classifyMm } from "../zones";

const TOUCH_FRAME_EVENT = "glide://touch-frame";
const RAIL_TELEMETRY_EVENT = "glide://rail-telemetry";
const GLIDER_TELEMETRY_EVENT = "glide://glider-telemetry";
const DETENT_TICK_EVENT = "glide://detent-tick";
const ANCHOR_EVENT = "glide://anchor-event";
const RUNTIME_STATUS_EVENT = "glide://runtime-status";
const MAX_TRAIL_POINTS = 28;
const UI_SNAPSHOT_MIN_MS = 55;

export interface TrailPoint {
  xNorm: number;
  yNorm: number;
  ageMs: number;
  confidence: boolean;
}

export interface AnchorRipple {
  event: AnchorEventPayload;
  receivedAtMs: number;
}

export interface TelemetryMutableState {
  frame: TouchFrame;
  lastUpdateMs: number;
  lastAllLiftedMs: number | null;
  hadContacts: boolean;
  trails: Map<number, TrailPoint[]>;
  dimensions: PadDimensionsMm;
  zoneConfig: ZoneConfig;
  anchorConfig: AnchorConfig;
  masterEnabled: boolean;
  railTelemetry: RailTelemetry;
  gliderTelemetry: GliderTelemetry;
  anchorRipples: AnchorRipple[];
  lastAnchorEvent: AnchorRipple | null;
  simulatorActive: boolean;
}

export interface TelemetrySnapshot {
  activeCount: number;
  palmCount: number;
  hz: number;
  scanTime: number;
  primary: TouchContact | null;
}

interface DetentTickPayload {
  rail: RailKind;
  valueNorm: number;
}

function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

function parseAudioProfile(raw: string): AudioProfile {
  const lower = raw.trim().toLowerCase();
  if (lower === "off") return "OFF";
  if (lower === "wood") return "WOOD";
  if (lower === "glass") return "GLASS";
  return "DROPLET";
}

function parseThemeId(raw: string): ThemeId {
  const lower = raw.trim().toLowerCase();
  if (lower === "dark" || lower === "dusk" || lower === "light" || lower === "system") {
    return lower;
  }
  return "oled";
}

function parseAccentPalette(raw: string): AccentPaletteId {
  const lower = raw.trim().toLowerCase();
  if (lower === "ocean" || lower === "forest" || lower === "sunset" || lower === "rose") {
    return lower;
  }
  return "orion";
}

const EMPTY_FRAME: TouchFrame = {
  timestamp_ms: 0,
  scan_time: 0,
  contacts: [],
  hz: 0,
};

const IDLE_RAIL_TELEMETRY: RailTelemetry = {
  phase: "Idle",
  rail: null,
  cursorFrozen: false,
};

const IDLE_GLIDER_TELEMETRY: GliderTelemetry = {
  phase: "Idle",
  cursorFrozen: false,
  cancelHover: false,
  selectedIndex: 0,
  selectedAppName: null,
};

const DEFAULT_RUNTIME_STATUS: ActiveRuntimeStatus = {
  foreground_app: null,
  pause_state: {
    rails_paused: false,
    anchor_paused: false,
    glider_paused: false,
    matched_reason: null,
  },
  master_enabled: true,
  panic_shortcut_error: null,
};

const BROWSER_FALLBACK_DEVICE: DeviceInfo = {
  connected: false,
  device_name: "Browser Preview (No Native Backend)",
  dimensions_mm: DEFAULT_DIMENSIONS_MM,
  max_contacts: 0,
  backend: "web-preview",
  diagnostic_hint:
    "Running outside Tauri shell. Enable Virtual Pad Simulator to test zones and 120fps rendering.",
};

const DEFAULT_PERMISSION: PermissionStatus = {
  accessibility_granted: true,
  platform: "web-preview",
};

export function useTelemetry(
  onHydrateTheme: (theme: ThemeId) => void,
  onHydrateAccent: (accent: AccentPaletteId) => void,
  currentTheme: ThemeId,
  currentAccent: AccentPaletteId
) {
  const [deviceInfo, setDeviceInfo] = useState<DeviceInfo>(BROWSER_FALLBACK_DEVICE);
  const [zoneConfig, setZoneConfig] = useState<ZoneConfig>(DEFAULT_ZONE_CONFIG);
  const [railConfig, setRailConfig] = useState<RailConfig>(DEFAULT_RAIL_CONFIG);
  const [anchorConfig, setAnchorConfig] = useState<AnchorConfig>(DEFAULT_ANCHOR_CONFIG);
  const [gliderConfig, setGliderConfig] = useState<GliderConfig>(DEFAULT_GLIDER_CONFIG);
  const [exclusionConfig, setExclusionConfig] = useState<ExclusionConfig>(
    DEFAULT_EXCLUSION_CONFIG
  );
  const [runtimeStatus, setRuntimeStatus] = useState<ActiveRuntimeStatus>(
    DEFAULT_RUNTIME_STATUS
  );
  const [runningApps, setRunningApps] = useState<AppEntry[]>([]);
  const [gliderTelemetry, setGliderTelemetry] =
    useState<GliderTelemetry>(IDLE_GLIDER_TELEMETRY);
  const [masterEnabled, setMasterEnabledState] = useState(true);
  const [railTelemetry, setRailTelemetry] = useState<RailTelemetry>(IDLE_RAIL_TELEMETRY);
  const [permissionStatus, setPermissionStatus] =
    useState<PermissionStatus>(DEFAULT_PERMISSION);
  const [hapticsEnabled, setHapticsEnabledState] = useState(true);
  const [audioProfile, setAudioProfileState] = useState<AudioProfile>("DROPLET");
  const [launchAtLogin, setLaunchAtLoginState] = useState(false);
  const [minimizeToTray, setMinimizeToTrayState] = useState(true);
  const [panicShortcut, setPanicShortcut] = useState("CommandOrControl+Shift+Alt+G");
  const [settingsHydrated, setSettingsHydrated] = useState(false);
  const [snapshot, setSnapshot] = useState<TelemetrySnapshot>({
    activeCount: 0,
    palmCount: 0,
    hz: 0,
    scanTime: 0,
    primary: null,
  });
  const [simulatorEnabled, setSimulatorEnabled] = useState(false);

  const mutableRef = useRef<TelemetryMutableState>({
    frame: EMPTY_FRAME,
    lastUpdateMs: 0,
    lastAllLiftedMs: null,
    hadContacts: false,
    trails: new Map(),
    dimensions: DEFAULT_DIMENSIONS_MM,
    zoneConfig: DEFAULT_ZONE_CONFIG,
    anchorConfig: DEFAULT_ANCHOR_CONFIG,
    masterEnabled: true,
    railTelemetry: IDLE_RAIL_TELEMETRY,
    gliderTelemetry: IDLE_GLIDER_TELEMETRY,
    anchorRipples: [],
    lastAnchorEvent: null,
    simulatorActive: false,
  });

  const lastSnapshotMsRef = useRef(0);
  const lastCountRef = useRef(0);
  const [configError, setConfigError] = useState<string | null>(null);
  const [anchorError, setAnchorError] = useState<string | null>(null);

  const prefsRef = useRef({
    theme: currentTheme,
    accentPalette: currentAccent,
    audioProfile: "DROPLET" as AudioProfile,
    hapticsEnabled: true,
    minimizeToTray: true,
    launchAtLogin: false,
  });

  useEffect(() => {
    prefsRef.current.theme = currentTheme;
  }, [currentTheme]);

  useEffect(() => {
    prefsRef.current.accentPalette = currentAccent;
  }, [currentAccent]);

  const applyHydratedSettings = useCallback(
    (s: GlideSettings) => {
      setZoneConfig(s.zone_config);
      setRailConfig(s.rail_config);
      setAnchorConfig(s.anchor_config);
      setGliderConfig(s.glider_config);
      setExclusionConfig(s.exclusion_config);
      setMasterEnabledState(s.master_enabled);
      setHapticsEnabledState(s.haptics_enabled);
      setLaunchAtLoginState(s.launch_at_login);
      setMinimizeToTrayState(s.minimize_to_tray_on_close);
      setPanicShortcut(s.panic_shortcut);

      const audio = parseAudioProfile(s.audio_profile);
      setAudioProfileState(audio);
      tactileAudio.setProfile(audio);

      const theme = parseThemeId(s.theme);
      onHydrateTheme(theme);

      const accent = parseAccentPalette(s.accent_palette || "orion");
      onHydrateAccent(accent);

      mutableRef.current.zoneConfig = s.zone_config;
      mutableRef.current.anchorConfig = s.anchor_config;
      mutableRef.current.masterEnabled = s.master_enabled;

      prefsRef.current = {
        theme,
        accentPalette: accent,
        audioProfile: audio,
        hapticsEnabled: s.haptics_enabled,
        minimizeToTray: s.minimize_to_tray_on_close,
        launchAtLogin: s.launch_at_login,
      };
    },
    [onHydrateTheme, onHydrateAccent]
  );

  const pushAnchorRipple = useCallback((ev: AnchorEventPayload) => {
    const state = mutableRef.current;
    const ripple: AnchorRipple = { event: ev, receivedAtMs: performance.now() };
    state.lastAnchorEvent = ripple;
    state.anchorRipples.push(ripple);
    if (state.anchorRipples.length > 8) {
      state.anchorRipples.splice(0, state.anchorRipples.length - 8);
    }
  }, []);

  const ingestFrame = useCallback((frame: TouchFrame) => {
    const state = mutableRef.current;
    const now = performance.now();
    state.frame = frame;
    state.lastUpdateMs = now;

    if (frame.contacts.length === 0) {
      if (state.hadContacts) {
        state.lastAllLiftedMs = now;
        state.hadContacts = false;
      }
    } else {
      state.hadContacts = true;
    }

    const seenIds = new Set<number>();
    for (const c of frame.contacts) {
      seenIds.add(c.id);
      c.zone = classifyMm(c.x_mm, c.y_mm, state.dimensions, state.zoneConfig);

      let trail = state.trails.get(c.id);
      if (!trail) {
        trail = [];
        state.trails.set(c.id, trail);
      }
      trail.push({
        xNorm: c.x_norm,
        yNorm: c.y_norm,
        ageMs: now,
        confidence: c.confidence,
      });
      if (trail.length > MAX_TRAIL_POINTS) {
        trail.splice(0, trail.length - MAX_TRAIL_POINTS);
      }
    }

    for (const [id, trail] of state.trails.entries()) {
      if (!seenIds.has(id)) {
        const last = trail[trail.length - 1];
        if (!last || now - last.ageMs > 320) {
          state.trails.delete(id);
        }
      }
    }

    const activeCount = frame.contacts.length;
    const countChanged = activeCount !== lastCountRef.current;
    const liftedToZero = activeCount === 0 && lastCountRef.current > 0;

    if (
      countChanged ||
      liftedToZero ||
      now - lastSnapshotMsRef.current >= UI_SNAPSHOT_MIN_MS
    ) {
      lastCountRef.current = activeCount;
      lastSnapshotMsRef.current = now;
      const palmCount = frame.contacts.filter((c) => !c.confidence).length;
      setSnapshot({
        activeCount,
        palmCount,
        hz: frame.hz,
        scanTime: frame.scan_time,
        primary: frame.contacts[0] ?? null,
      });
    }
  }, []);

  useEffect(() => {
    if (!isTauriRuntime()) {
      setSettingsHydrated(true);
      return;
    }

    let cancelled = false;
    const refreshPermission = async () => {
      try {
        const perm = await invoke<PermissionStatus>("get_permission_status");
        if (!cancelled) {
          setPermissionStatus((prev) =>
            prev.accessibility_granted === perm.accessibility_granted &&
            prev.platform === perm.platform
              ? prev
              : perm
          );
        }
      } catch {
        // Ignore transient poll errors.
      }
    };

    const loadInitial = async () => {
      try {
        const [info, allSettings, apps, perm, status] = await Promise.all([
          invoke<DeviceInfo>("get_device_info"),
          invoke<GlideSettings>("get_all_settings"),
          invoke<AppEntry[]>("get_running_apps"),
          invoke<PermissionStatus>("get_permission_status"),
          invoke<ActiveRuntimeStatus>("get_active_pause_state"),
        ]);
        if (cancelled) return;
        setDeviceInfo(info);
        mutableRef.current.dimensions = info.dimensions_mm;
        setRunningApps(apps);
        setPermissionStatus(perm);
        setRuntimeStatus(status);
        applyHydratedSettings(allSettings);
        setSettingsHydrated(true);
      } catch {
        setSettingsHydrated(true);
      }
    };

    void loadInitial();

    const onWindowFocus = () => {
      void refreshPermission();
    };
    window.addEventListener("focus", onWindowFocus);

    const interval = window.setInterval(async () => {
      try {
        const [info, perm, apps] = await Promise.all([
          invoke<DeviceInfo>("get_device_info"),
          invoke<PermissionStatus>("get_permission_status"),
          invoke<AppEntry[]>("get_running_apps"),
        ]);
        if (cancelled) return;
        setRunningApps(apps);
        setPermissionStatus((prev) =>
          prev.accessibility_granted === perm.accessibility_granted &&
          prev.platform === perm.platform
            ? prev
            : perm
        );
        setDeviceInfo((prev) => {
          if (
            prev.connected === info.connected &&
            prev.device_name === info.device_name &&
            prev.max_contacts === info.max_contacts &&
            prev.dimensions_mm.width_mm === info.dimensions_mm.width_mm &&
            prev.dimensions_mm.height_mm === info.dimensions_mm.height_mm &&
            prev.dimensions_mm.is_estimated === info.dimensions_mm.is_estimated &&
            prev.diagnostic_hint === info.diagnostic_hint &&
            prev.backend === info.backend
          ) {
            return prev;
          }
          mutableRef.current.dimensions = info.dimensions_mm;
          return info;
        });
      } catch {
        // Ignore transient poll errors.
      }
    }, 1800);

    const unlisteners: Array<() => void> = [];
    void listen<TouchFrame>(TOUCH_FRAME_EVENT, (event) => {
      if (!mutableRef.current.simulatorActive) {
        ingestFrame(event.payload);
      }
    }).then((fn) => {
      if (cancelled) fn();
      else unlisteners.push(fn);
    });

    void listen<RailTelemetry>(RAIL_TELEMETRY_EVENT, (event) => {
      mutableRef.current.railTelemetry = event.payload;
      setRailTelemetry(event.payload);
    }).then((fn) => {
      if (cancelled) fn();
      else unlisteners.push(fn);
    });

    void listen<GliderTelemetry>(GLIDER_TELEMETRY_EVENT, (event) => {
      mutableRef.current.gliderTelemetry = event.payload;
      setGliderTelemetry(event.payload);
    }).then((fn) => {
      if (cancelled) fn();
      else unlisteners.push(fn);
    });

    void listen<DetentTickPayload>(DETENT_TICK_EVENT, (event) => {
      tactileAudio.playDetentTick(event.payload.valueNorm);
    }).then((fn) => {
      if (cancelled) fn();
      else unlisteners.push(fn);
    });

    void listen<AnchorEventPayload>(ANCHOR_EVENT, (event) => {
      pushAnchorRipple(event.payload);
    }).then((fn) => {
      if (cancelled) fn();
      else unlisteners.push(fn);
    });

    void listen<ActiveRuntimeStatus>(RUNTIME_STATUS_EVENT, (event) => {
      setRuntimeStatus(event.payload);
      setMasterEnabledState(event.payload.master_enabled);
      mutableRef.current.masterEnabled = event.payload.master_enabled;
    }).then((fn) => {
      if (cancelled) fn();
      else unlisteners.push(fn);
    });

    return () => {
      cancelled = true;
      window.removeEventListener("focus", onWindowFocus);
      window.clearInterval(interval);
      for (const fn of unlisteners) fn();
    };
  }, [ingestFrame, pushAnchorRipple, applyHydratedSettings]);

  useEffect(() => {
    mutableRef.current.simulatorActive = simulatorEnabled;
    if (!simulatorEnabled) {
      ingestFrame({
        timestamp_ms: Math.round(performance.now()),
        scan_time: mutableRef.current.frame.scan_time,
        contacts: [],
        hz: 0,
      });
    }
  }, [simulatorEnabled, ingestFrame]);

  const persistSystemPrefs = useCallback(
    (overrides?: Partial<typeof prefsRef.current>) => {
      const merged = { ...prefsRef.current, ...overrides };
      prefsRef.current = merged;
      if (!isTauriRuntime() || !settingsHydrated) return;
      void invoke("update_system_prefs", {
        theme: merged.theme,
        accentPalette: merged.accentPalette,
        audioProfile: merged.audioProfile.toLowerCase(),
        hapticsEnabled: merged.hapticsEnabled,
        minimizeToTrayOnClose: merged.minimizeToTray,
        launchAtLogin: merged.launchAtLogin,
      }).catch(() => {});
    },
    [settingsHydrated]
  );

  const updateZoneConfig = useCallback((next: ZoneConfig) => {
    setZoneConfig(next);
    mutableRef.current.zoneConfig = next;

    const state = mutableRef.current;
    if (state.frame.contacts.length > 0) {
      for (const c of state.frame.contacts) {
        c.zone = classifyMm(c.x_mm, c.y_mm, state.dimensions, next);
      }
      setSnapshot((prev) => ({
        ...prev,
        primary: state.frame.contacts[0] ? { ...state.frame.contacts[0] } : null,
      }));
    }

    if (!isTauriRuntime()) return;
    void invoke("update_zone_config", { config: next })
      .then(() => setConfigError(null))
      .catch((err: unknown) => {
        setConfigError(typeof err === "string" ? err : "Invalid zone geometry");
      });
  }, []);

  const updateRailConfig = useCallback((next: RailConfig) => {
    setRailConfig((prev) => {
      if (prev.enabled !== next.enabled) {
        tactileAudio.playToggle(next.enabled);
      }
      return next;
    });
    if (!isTauriRuntime()) return;
    void invoke("update_rail_config", { config: next }).catch(() => {});
  }, []);

  const updateAnchorConfig = useCallback((next: AnchorConfig) => {
    setAnchorConfig((prev) => {
      if (prev.enabled !== next.enabled) {
        tactileAudio.playToggle(next.enabled);
      }
      return next;
    });
    mutableRef.current.anchorConfig = next;
    if (!isTauriRuntime()) return;
    void invoke("update_anchor_config", { config: next })
      .then(() => setAnchorError(null))
      .catch((err: unknown) => {
        setAnchorError(typeof err === "string" ? err : "Invalid anchor settings");
      });
  }, []);

  const updateGliderConfig = useCallback((next: GliderConfig) => {
    setGliderConfig((prev) => {
      if (prev.enabled !== next.enabled) {
        tactileAudio.playToggle(next.enabled);
      }
      return next;
    });
    if (!isTauriRuntime()) return;
    void invoke("update_glider_config", { config: next }).catch(() => {});
  }, []);

  const updateExclusionConfig = useCallback((next: ExclusionConfig) => {
    setExclusionConfig(next);
    if (!isTauriRuntime()) return;
    void invoke("update_exclusion_config", { config: next }).catch(() => {});
  }, []);

  const previewGlider = useCallback(() => {
    if (!isTauriRuntime()) return;
    void invoke("preview_glider_window", { visible: true }).catch(() => {});
  }, []);

  const setMasterEnabled = useCallback((enabled: boolean) => {
    tactileAudio.playToggle(enabled);
    setMasterEnabledState(enabled);
    mutableRef.current.masterEnabled = enabled;
    if (!isTauriRuntime()) return;
    void invoke("set_master_enabled", { enabled }).catch(() => {});
  }, []);

  const setHapticsEnabled = useCallback(
    (enabled: boolean) => {
      tactileAudio.playToggle(enabled);
      setHapticsEnabledState(enabled);
      persistSystemPrefs({ hapticsEnabled: enabled });
    },
    [persistSystemPrefs]
  );

  const setAudioProfile = useCallback(
    (profile: AudioProfile) => {
      setAudioProfileState(profile);
      tactileAudio.playProfilePreview(profile);
      persistSystemPrefs({ audioProfile: profile });
    },
    [persistSystemPrefs]
  );

  const setMinimizeToTray = useCallback(
    (enabled: boolean) => {
      tactileAudio.playToggle(enabled);
      setMinimizeToTrayState(enabled);
      persistSystemPrefs({ minimizeToTray: enabled });
    },
    [persistSystemPrefs]
  );

  const setLaunchAtLogin = useCallback(
    (enabled: boolean) => {
      tactileAudio.playToggle(enabled);
      setLaunchAtLoginState(enabled);
      persistSystemPrefs({ launchAtLogin: enabled });
    },
    [persistSystemPrefs]
  );

  const requestAccessibilityPermission = useCallback(() => {
    if (!isTauriRuntime()) return;
    void invoke<PermissionStatus>("request_accessibility_permission")
      .then((perm) => setPermissionStatus(perm))
      .catch(() => {});
  }, []);

  const syncThemeToHud = useCallback(
    (theme: ThemeId, accentPalette: AccentPaletteId, shouldPersist = false) => {
      if (!isTauriRuntime()) return;
      void invoke("sync_hud_appearance", { theme, accentPalette }).catch(() => {});
      if (shouldPersist) {
        persistSystemPrefs({ theme, accentPalette });
      }
    },
    [persistSystemPrefs]
  );

  const exportSettingsJson = useCallback(async (): Promise<string> => {
    if (!isTauriRuntime()) {
      return JSON.stringify(
        {
          schema_version: 1,
          master_enabled: masterEnabled,
          zone_config: zoneConfig,
          rail_config: railConfig,
          anchor_config: anchorConfig,
          glider_config: gliderConfig,
          exclusion_config: exclusionConfig,
          audio_profile: audioProfile.toLowerCase(),
          haptics_enabled: hapticsEnabled,
          theme: currentTheme,
          accent_palette: currentAccent,
          launch_at_login: launchAtLogin,
          minimize_to_tray_on_close: minimizeToTray,
          panic_shortcut: panicShortcut,
        },
        null,
        2
      );
    }
    return invoke<string>("export_settings_json");
  }, [
    masterEnabled,
    zoneConfig,
    railConfig,
    anchorConfig,
    gliderConfig,
    exclusionConfig,
    audioProfile,
    hapticsEnabled,
    currentTheme,
    currentAccent,
    launchAtLogin,
    minimizeToTray,
    panicShortcut,
  ]);

  const importSettingsJson = useCallback(
    async (json: string) => {
      if (!isTauriRuntime()) {
        const parsed = JSON.parse(json) as GlideSettings;
        applyHydratedSettings(parsed);
        return;
      }
      const next = await invoke<GlideSettings>("import_settings_json", { json });
      applyHydratedSettings(next);
    },
    [applyHydratedSettings]
  );

  const resetAllSettings = useCallback(async () => {
    if (!isTauriRuntime()) {
      setZoneConfig(DEFAULT_ZONE_CONFIG);
      setRailConfig(DEFAULT_RAIL_CONFIG);
      setAnchorConfig(DEFAULT_ANCHOR_CONFIG);
      setGliderConfig(DEFAULT_GLIDER_CONFIG);
      setExclusionConfig(DEFAULT_EXCLUSION_CONFIG);
      setMasterEnabledState(true);
      setHapticsEnabledState(true);
      setAudioProfileState("DROPLET");
      setLaunchAtLoginState(false);
      setMinimizeToTrayState(true);
      onHydrateTheme("oled");
      onHydrateAccent("orion");
      return;
    }
    const defaults = await invoke<GlideSettings>("reset_all_settings");
    applyHydratedSettings(defaults);
  }, [applyHydratedSettings, onHydrateTheme, onHydrateAccent]);

  return {
    deviceInfo,
    zoneConfig,
    railConfig,
    anchorConfig,
    gliderConfig,
    exclusionConfig,
    runtimeStatus,
    runningApps,
    runningAppCount: runningApps.length,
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
  };
}
