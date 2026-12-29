export type ZoneId =
  | "LeftRail"
  | "RightRail"
  | "TopRail"
  | "BottomSafe"
  | "BottomGlider"
  | "AnchorTopLeft"
  | "AnchorTopRight"
  | "AnchorBottomLeft"
  | "AnchorBottomRight"
  | "NeutralCenter";

export type RailKind = "Brightness" | "Volume" | "Timeline";
export type RailPhase = "Idle" | "Armed" | "Active" | "Disarmed";
export type GliderPhase = "Idle" | "Armed" | "Active" | "Disarmed";
export type AudioProfile = "OFF" | "DROPLET" | "WOOD" | "GLASS";
export type AnchorMappingMode = "ContinuousInset" | "QuadrantSnap";

export interface PadDimensionsMm {
  width_mm: number;
  height_mm: number;
  is_estimated: boolean;
}

export interface ZoneConfig {
  left_rail_mm: number;
  right_rail_mm: number;
  top_rail_mm: number;
  bottom_safe_mm: number;
  bottom_corner_guard_mm: number;
  neutral_center_ratio: number;
  lift_cooldown_ms: number;
}

export interface RailConfig {
  enabled: boolean;
  brightness_enabled: boolean;
  volume_enabled: boolean;
  timeline_enabled: boolean;
  decision_distance_mm: number;
  direction_ratio: number;
  sweep_mm_full_range: number;
  detent_step_percent: number;
  timeline_step_mm: number;
}

export interface AnchorConfig {
  enabled: boolean;
  mapping_mode: AnchorMappingMode;
  lift_cooldown_ms: number;
  confirm_delay_ms: number;
  two_finger_undo_window_ms: number;
  edge_inset_px: number;
  haptic_on_warp: boolean;
  show_warp_indicator: boolean;
}

export interface GliderConfig {
  enabled: boolean;
  decision_distance_mm: number;
  direction_ratio: number;
  cancel_upward_mm: number;
  haptic_on_item_change: boolean;
}

export interface AppEntry {
  id: string;
  name: string;
  pid: number;
  isActive: boolean;
  iconPngBase64: string | null;
}

export interface GliderUpdatePayload {
  visible: boolean;
  apps: AppEntry[];
  selectedIndex: number;
  pointerNorm: number;
  cancelHover: boolean;
  committedAppName: string | null;
  tickSeq: number;
}

export interface GliderTelemetry {
  phase: GliderPhase;
  cursorFrozen: boolean;
  cancelHover: boolean;
  selectedIndex: number;
  selectedAppName: string | null;
}

export interface AnchorEventPayload {
  zone: ZoneId;
  padXNorm: number;
  padYNorm: number;
  screenXNorm: number;
  screenYNorm: number;
  undone: boolean;
  timestampMs: number;
  seq: number;
}

export interface HudState {
  visible: boolean;
  rail: RailKind;
  valueNorm: number;
  label: string;
  steps: number;
  detentSeq: number;
}

export interface RailTelemetry {
  phase: RailPhase;
  rail: RailKind | null;
  cursorFrozen: boolean;
}

export interface PermissionStatus {
  accessibility_granted: boolean;
  platform: string;
}

export interface TouchContact {
  id: number;
  x_norm: number;
  y_norm: number;
  x_mm: number;
  y_mm: number;
  width_mm: number;
  height_mm: number;
  confidence: boolean;
  tip_down: boolean;
  zone: ZoneId;
}

export interface TouchFrame {
  timestamp_ms: number;
  scan_time: number;
  contacts: TouchContact[];
  hz: number;
}

export interface DeviceInfo {
  connected: boolean;
  device_name: string;
  dimensions_mm: PadDimensionsMm;
  max_contacts: number;
  backend: string;
  diagnostic_hint: string | null;
}

export type ThemeId = "oled" | "dark" | "dusk" | "light" | "system";
export type ResolvedThemeId = "oled" | "dark" | "dusk" | "light";
export type AccentPaletteId = "orion" | "ocean" | "forest" | "sunset" | "rose";
export type AppView = "studio" | "system";
export type StudioModule = "layout" | "rails" | "anchor" | "glider";

export interface AccentPaletteMeta {
  id: AccentPaletteId;
  label: string;
  darkSwatch: string;
  lightSwatch: string;
}

export const ACCENT_PALETTES: AccentPaletteMeta[] = [
  { id: "orion", label: "Orion", darkSwatch: "#B4B8FF", lightSwatch: "#4347C7" },
  { id: "ocean", label: "Ocean", darkSwatch: "#7CC6FE", lightSwatch: "#1D63B8" },
  { id: "forest", label: "Forest", darkSwatch: "#78D696", lightSwatch: "#1B7A4B" },
  { id: "sunset", label: "Sunset", darkSwatch: "#F4A582", lightSwatch: "#C4532A" },
  { id: "rose", label: "Rose", darkSwatch: "#F7B8CC", lightSwatch: "#B53564" },
];

export interface ForegroundAppInfo {
  name: string;
  identifier: string;
  pid: number;
  is_fullscreen: boolean;
}

export interface AppExclusionRule {
  id: string;
  app_name: string;
  identifier: string;
  pause_rails: boolean;
  pause_anchor: boolean;
  pause_glider: boolean;
}

export interface ExclusionConfig {
  enabled: boolean;
  pause_all_in_fullscreen: boolean;
  rules: AppExclusionRule[];
}

export interface EffectivePauseState {
  rails_paused: boolean;
  anchor_paused: boolean;
  glider_paused: boolean;
  matched_reason: string | null;
}

export interface ActiveRuntimeStatus {
  foreground_app: ForegroundAppInfo | null;
  pause_state: EffectivePauseState;
  master_enabled: boolean;
  panic_shortcut_error: string | null;
}

export interface GlideSettings {
  schema_version: number;
  master_enabled: boolean;
  zone_config: ZoneConfig;
  rail_config: RailConfig;
  anchor_config: AnchorConfig;
  glider_config: GliderConfig;
  exclusion_config: ExclusionConfig;
  audio_profile: string;
  haptics_enabled: boolean;
  theme: string;
  accent_palette: string;
  launch_at_login: boolean;
  minimize_to_tray_on_close: boolean;
  panic_shortcut: string;
}

export const DEFAULT_EXCLUSION_CONFIG: ExclusionConfig = {
  enabled: true,
  pause_all_in_fullscreen: false,
  rules: [],
};

export const PRESET_GAMING_RULES: AppExclusionRule[] = [
  {
    id: "com.mojang.minecraft",
    app_name: "Minecraft",
    identifier: "com.mojang.minecraft",
    pause_rails: true,
    pause_anchor: true,
    pause_glider: true,
  },
  {
    id: "valorant.exe",
    app_name: "Valorant",
    identifier: "valorant.exe",
    pause_rails: true,
    pause_anchor: true,
    pause_glider: true,
  },
  {
    id: "cs2.exe",
    app_name: "Counter-Strike 2",
    identifier: "cs2.exe",
    pause_rails: true,
    pause_anchor: true,
    pause_glider: true,
  },
  {
    id: "org.blenderfoundation.blender",
    app_name: "Blender",
    identifier: "org.blenderfoundation.blender",
    pause_rails: false,
    pause_anchor: true,
    pause_glider: true,
  },
];

export const DEFAULT_DIMENSIONS_MM: PadDimensionsMm = {
  width_mm: 160,
  height_mm: 100,
  is_estimated: true,
};

export const DEFAULT_ZONE_CONFIG: ZoneConfig = {
  left_rail_mm: 11,
  right_rail_mm: 11,
  top_rail_mm: 10,
  bottom_safe_mm: 12,
  bottom_corner_guard_mm: 16,
  neutral_center_ratio: 0.55,
  lift_cooldown_ms: 450,
};

export const DEFAULT_RAIL_CONFIG: RailConfig = {
  enabled: true,
  brightness_enabled: true,
  volume_enabled: true,
  timeline_enabled: true,
  decision_distance_mm: 2.6,
  direction_ratio: 1.35,
  sweep_mm_full_range: 72.0,
  detent_step_percent: 5.0,
  timeline_step_mm: 6.5,
};

export const DEFAULT_ANCHOR_CONFIG: AnchorConfig = {
  enabled: true,
  mapping_mode: "ContinuousInset",
  lift_cooldown_ms: 450,
  confirm_delay_ms: 35,
  two_finger_undo_window_ms: 150,
  edge_inset_px: 28,
  haptic_on_warp: true,
  show_warp_indicator: true,
};

export const DEFAULT_GLIDER_CONFIG: GliderConfig = {
  enabled: true,
  decision_distance_mm: 3.5,
  direction_ratio: 1.5,
  cancel_upward_mm: 22.0,
  haptic_on_item_change: true,
};

export const ZONE_LABELS: Record<ZoneId, string> = {
  LeftRail: "Brightness rail",
  RightRail: "Volume rail",
  TopRail: "Timeline rail",
  BottomSafe: "Bottom safe",
  BottomGlider: "App glider",
  AnchorTopLeft: "Anchor top-left",
  AnchorTopRight: "Anchor top-right",
  AnchorBottomLeft: "Anchor bottom-left",
  AnchorBottomRight: "Anchor bottom-right",
  NeutralCenter: "Neutral center",
};

export const ANCHOR_SHORT_LABELS: Partial<Record<ZoneId, string>> = {
  AnchorTopLeft: "Top left",
  AnchorTopRight: "Top right",
  AnchorBottomLeft: "Bottom left",
  AnchorBottomRight: "Bottom right",
};
