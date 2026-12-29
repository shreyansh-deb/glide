use serde::{Deserialize, Serialize};

use crate::anchor::AnchorConfig;
use crate::exclusions::ExclusionConfig;
use crate::glider::GliderConfig;
use crate::rails::RailConfig;
use crate::types::ZoneConfig;

pub const CURRENT_SCHEMA_VERSION: u32 = 1;
pub const DEFAULT_PANIC_SHORTCUT: &str = "CommandOrControl+Shift+Alt+G";

const VALID_AUDIO_PROFILES: [&str; 4] = ["off", "droplet", "wood", "glass"];
const VALID_THEMES: [&str; 5] = ["oled", "dark", "dusk", "light", "system"];
const VALID_ACCENT_PALETTES: [&str; 5] = ["orion", "ocean", "forest", "sunset", "rose"];

/// Versioned persistent configuration stored atomically in `settings.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GlideSettings {
    pub schema_version: u32,
    pub master_enabled: bool,
    pub zone_config: ZoneConfig,
    pub rail_config: RailConfig,
    pub anchor_config: AnchorConfig,
    pub glider_config: GliderConfig,
    pub exclusion_config: ExclusionConfig,
    pub audio_profile: String,
    pub haptics_enabled: bool,
    pub theme: String,
    pub accent_palette: String,
    pub launch_at_login: bool,
    pub minimize_to_tray_on_close: bool,
    pub panic_shortcut: String,
}

impl Default for GlideSettings {
    fn default() -> Self {
        Self {
            schema_version: CURRENT_SCHEMA_VERSION,
            master_enabled: true,
            zone_config: ZoneConfig::default(),
            rail_config: RailConfig::default(),
            anchor_config: AnchorConfig::default(),
            glider_config: GliderConfig::default(),
            exclusion_config: ExclusionConfig::default(),
            audio_profile: "droplet".into(),
            haptics_enabled: true,
            theme: "oled".into(),
            accent_palette: "orion".into(),
            launch_at_login: false,
            minimize_to_tray_on_close: true,
            panic_shortcut: DEFAULT_PANIC_SHORTCUT.into(),
        }
    }
}

fn clamp_finite(v: f32, lo: f32, hi: f32, fallback: f32) -> f32 {
    if v.is_finite() {
        v.clamp(lo, hi)
    } else {
        fallback
    }
}

impl GlideSettings {
    /// Clamps numeric tuning ranges, sanitizes exclusion rules, and normalizes enum strings
    /// so partially edited or older JSON files always load into a safe state.
    pub fn sanitized(mut self) -> Self {
        self.schema_version = CURRENT_SCHEMA_VERSION;

        let z_def = ZoneConfig::default();
        self.zone_config.left_rail_mm =
            clamp_finite(self.zone_config.left_rail_mm, 0.0, 40.0, z_def.left_rail_mm);
        self.zone_config.right_rail_mm =
            clamp_finite(self.zone_config.right_rail_mm, 0.0, 40.0, z_def.right_rail_mm);
        self.zone_config.top_rail_mm =
            clamp_finite(self.zone_config.top_rail_mm, 0.0, 35.0, z_def.top_rail_mm);
        self.zone_config.bottom_safe_mm =
            clamp_finite(self.zone_config.bottom_safe_mm, 4.0, 30.0, z_def.bottom_safe_mm);
        self.zone_config.bottom_corner_guard_mm = clamp_finite(
            self.zone_config.bottom_corner_guard_mm,
            0.0,
            40.0,
            z_def.bottom_corner_guard_mm,
        );
        self.zone_config.neutral_center_ratio = clamp_finite(
            self.zone_config.neutral_center_ratio,
            0.1,
            0.95,
            z_def.neutral_center_ratio,
        );
        self.zone_config.lift_cooldown_ms = self.zone_config.lift_cooldown_ms.min(5000);

        let r_def = RailConfig::default();
        self.rail_config.decision_distance_mm = clamp_finite(
            self.rail_config.decision_distance_mm,
            0.5,
            15.0,
            r_def.decision_distance_mm,
        );
        self.rail_config.direction_ratio = clamp_finite(
            self.rail_config.direction_ratio,
            1.0,
            5.0,
            r_def.direction_ratio,
        );
        self.rail_config.sweep_mm_full_range = clamp_finite(
            self.rail_config.sweep_mm_full_range,
            20.0,
            200.0,
            r_def.sweep_mm_full_range,
        );
        self.rail_config.detent_step_percent = clamp_finite(
            self.rail_config.detent_step_percent,
            1.0,
            25.0,
            r_def.detent_step_percent,
        );
        self.rail_config.timeline_step_mm = clamp_finite(
            self.rail_config.timeline_step_mm,
            1.5,
            30.0,
            r_def.timeline_step_mm,
        );

        let a_def = AnchorConfig::default();
        self.anchor_config.lift_cooldown_ms = self.anchor_config.lift_cooldown_ms.min(3000);
        self.anchor_config.confirm_delay_ms = self.anchor_config.confirm_delay_ms.min(300);
        self.anchor_config.two_finger_undo_window_ms =
            self.anchor_config.two_finger_undo_window_ms.min(600);
        self.anchor_config.edge_inset_px = clamp_finite(
            self.anchor_config.edge_inset_px,
            0.0,
            160.0,
            a_def.edge_inset_px,
        );

        let g_def = GliderConfig::default();
        self.glider_config.decision_distance_mm = clamp_finite(
            self.glider_config.decision_distance_mm,
            1.0,
            15.0,
            g_def.decision_distance_mm,
        );
        self.glider_config.direction_ratio = clamp_finite(
            self.glider_config.direction_ratio,
            1.0,
            5.0,
            g_def.direction_ratio,
        );
        self.glider_config.cancel_upward_mm = clamp_finite(
            self.glider_config.cancel_upward_mm,
            8.0,
            60.0,
            g_def.cancel_upward_mm,
        );

        self.exclusion_config = self.exclusion_config.sanitized();

        let audio = self.audio_profile.trim().to_ascii_lowercase();
        self.audio_profile = if VALID_AUDIO_PROFILES.contains(&audio.as_str()) {
            audio
        } else {
            "droplet".into()
        };

        let theme = self.theme.trim().to_ascii_lowercase();
        self.theme = if VALID_THEMES.contains(&theme.as_str()) {
            theme
        } else {
            "oled".into()
        };

        let accent = self.accent_palette.trim().to_ascii_lowercase();
        self.accent_palette = if VALID_ACCENT_PALETTES.contains(&accent.as_str()) {
            accent
        } else {
            "orion".into()
        };

        if self.panic_shortcut.trim().is_empty() {
            self.panic_shortcut = DEFAULT_PANIC_SHORTCUT.into();
        } else {
            self.panic_shortcut = self.panic_shortcut.trim().to_string();
        }

        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_round_trips_json() {
        let orig = GlideSettings::default();
        let json = serde_json::to_string_pretty(&orig).expect("serialize");
        let back: GlideSettings = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(orig, back);
    }

    #[test]
    fn empty_json_migrates_to_defaults() {
        let parsed: GlideSettings = serde_json::from_str("{}").expect("empty migrate");
        assert_eq!(parsed, GlideSettings::default());
    }

    #[test]
    fn sanitized_clamps_out_of_range_and_invalid_strings() {
        let mut s = GlideSettings::default();
        s.schema_version = 99;
        s.zone_config.left_rail_mm = -12.0;
        s.zone_config.neutral_center_ratio = 5.0;
        s.rail_config.direction_ratio = 0.2;
        s.anchor_config.lift_cooldown_ms = 9999;
        s.anchor_config.edge_inset_px = f32::NAN;
        s.glider_config.cancel_upward_mm = 200.0;
        s.audio_profile = "BASS_BOOST".into();
        s.theme = "neon_cyber".into();
        s.accent_palette = "ultraviolet".into();
        s.panic_shortcut = "   ".into();

        let clean = s.sanitized();
        assert_eq!(clean.schema_version, CURRENT_SCHEMA_VERSION);
        assert_eq!(clean.zone_config.left_rail_mm, 0.0);
        assert_eq!(clean.zone_config.neutral_center_ratio, 0.95);
        assert_eq!(clean.rail_config.direction_ratio, 1.0);
        assert_eq!(clean.anchor_config.lift_cooldown_ms, 3000);
        assert_eq!(clean.anchor_config.edge_inset_px, 28.0);
        assert_eq!(clean.glider_config.cancel_upward_mm, 60.0);
        assert_eq!(clean.audio_profile, "droplet");
        assert_eq!(clean.theme, "oled");
        assert_eq!(clean.accent_palette, "orion");
        assert_eq!(clean.panic_shortcut, DEFAULT_PANIC_SHORTCUT);
    }
}
