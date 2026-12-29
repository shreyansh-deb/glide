use serde::{Deserialize, Serialize};

/// Snapshot of the currently focused OS foreground application.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForegroundAppInfo {
    pub name: String,
    /// macOS bundle identifier (e.g. `com.mojang.minecraft`) or Windows exe name (e.g. `minecraft.exe`).
    pub identifier: String,
    pub pid: u32,
    pub is_fullscreen: bool,
}

fn default_true() -> bool {
    true
}

/// Per-application exclusion rule allowing granular pausing of Glide subsystems.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppExclusionRule {
    pub id: String,
    pub app_name: String,
    /// Bundle ID or executable filename matched case-insensitively.
    pub identifier: String,
    #[serde(default = "default_true")]
    pub pause_rails: bool,
    #[serde(default = "default_true")]
    pub pause_anchor: bool,
    #[serde(default = "default_true")]
    pub pause_glider: bool,
}

/// Configuration for automatic app-based and fullscreen exclusions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ExclusionConfig {
    pub enabled: bool,
    /// Off by default so fullscreen video players (YouTube, VLC, Stremio) keep edge rail scrubbing.
    pub pause_all_in_fullscreen: bool,
    pub rules: Vec<AppExclusionRule>,
}

impl Default for ExclusionConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            pause_all_in_fullscreen: false,
            rules: Vec::new(),
        }
    }
}

impl ExclusionConfig {
    /// Returns optional one-click preset rules for common games and creative apps.
    pub fn preset_gaming_rules() -> Vec<AppExclusionRule> {
        vec![
            AppExclusionRule {
                id: "com.mojang.minecraft".into(),
                app_name: "Minecraft".into(),
                identifier: "com.mojang.minecraft".into(),
                pause_rails: true,
                pause_anchor: true,
                pause_glider: true,
            },
            AppExclusionRule {
                id: "valorant.exe".into(),
                app_name: "Valorant".into(),
                identifier: "valorant.exe".into(),
                pause_rails: true,
                pause_anchor: true,
                pause_glider: true,
            },
            AppExclusionRule {
                id: "cs2.exe".into(),
                app_name: "Counter-Strike 2".into(),
                identifier: "cs2.exe".into(),
                pause_rails: true,
                pause_anchor: true,
                pause_glider: true,
            },
            AppExclusionRule {
                id: "org.blenderfoundation.blender".into(),
                app_name: "Blender".into(),
                identifier: "org.blenderfoundation.blender".into(),
                pause_rails: false,
                pause_anchor: true,
                pause_glider: true,
            },
        ]
    }

    /// Cleans whitespace, drops blank identifiers, normalizes IDs to lowercase, and deduplicates.
    pub fn sanitized(mut self) -> Self {
        let mut seen = std::collections::HashSet::new();
        let mut out = Vec::with_capacity(self.rules.len());
        for mut rule in self.rules.drain(..) {
            rule.identifier = rule.identifier.trim().to_string();
            rule.app_name = rule.app_name.trim().to_string();
            if rule.identifier.is_empty() {
                if rule.app_name.is_empty() {
                    continue;
                }
                rule.identifier = rule.app_name.clone();
            }
            if rule.app_name.is_empty() {
                rule.app_name = rule.identifier.clone();
            }
            let key = rule.identifier.to_ascii_lowercase();
            rule.id = key.clone();
            if seen.insert(key) {
                out.push(rule);
            }
        }
        self.rules = out;
        self
    }
}

/// Effective subsystem pause flags computed from [`ExclusionConfig`] and the foreground app.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct EffectivePauseState {
    pub rails_paused: bool,
    pub anchor_paused: bool,
    pub glider_paused: bool,
    pub matched_reason: Option<String>,
}

impl EffectivePauseState {
    pub fn any_paused(&self) -> bool {
        self.rails_paused || self.anchor_paused || self.glider_paused
    }
}

/// Evaluates whether the currently focused app (or fullscreen state) should pause Glide subsystems.
pub fn evaluate_exclusions(
    config: &ExclusionConfig,
    fg: Option<&ForegroundAppInfo>,
) -> EffectivePauseState {
    if !config.enabled {
        return EffectivePauseState::default();
    }
    let Some(app) = fg else {
        return EffectivePauseState::default();
    };

    if config.pause_all_in_fullscreen && app.is_fullscreen {
        return EffectivePauseState {
            rails_paused: true,
            anchor_paused: true,
            glider_paused: true,
            matched_reason: Some("Paused in fullscreen".into()),
        };
    }

    let fg_id_lower = app.identifier.trim().to_ascii_lowercase();
    let fg_name_lower = app.name.trim().to_ascii_lowercase();

    let mut rails_paused = false;
    let mut anchor_paused = false;
    let mut glider_paused = false;
    let mut matched_label: Option<String> = None;

    for rule in &config.rules {
        let needle = rule.identifier.trim().to_ascii_lowercase();
        if needle.is_empty() {
            continue;
        }
        let id_match = !fg_id_lower.is_empty() && fg_id_lower == needle;
        let name_match = !fg_name_lower.is_empty() && fg_name_lower == needle;
        if id_match || name_match {
            rails_paused |= rule.pause_rails;
            anchor_paused |= rule.pause_anchor;
            glider_paused |= rule.pause_glider;
            if matched_label.is_none() && (rule.pause_rails || rule.pause_anchor || rule.pause_glider) {
                let label = if rule.app_name.trim().is_empty() {
                    app.name.clone()
                } else {
                    rule.app_name.clone()
                };
                matched_label = Some(format!("Paused for {label}"));
            }
        }
    }

    EffectivePauseState {
        rails_paused,
        anchor_paused,
        glider_paused,
        matched_reason: matched_label,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fg(name: &str, id: &str, is_fullscreen: bool) -> ForegroundAppInfo {
        ForegroundAppInfo {
            name: name.into(),
            identifier: id.into(),
            pid: 1234,
            is_fullscreen,
        }
    }

    #[test]
    fn exact_bundle_id_and_windows_exe_case_insensitive_match() {
        let cfg = ExclusionConfig {
            enabled: true,
            pause_all_in_fullscreen: false,
            rules: vec![
                AppExclusionRule {
                    id: "com.mojang.minecraft".into(),
                    app_name: "Minecraft".into(),
                    identifier: "com.mojang.minecraft".into(),
                    pause_rails: true,
                    pause_anchor: true,
                    pause_glider: true,
                },
                AppExclusionRule {
                    id: "valorant.exe".into(),
                    app_name: "Valorant".into(),
                    identifier: "Valorant.EXE".into(),
                    pause_rails: true,
                    pause_anchor: true,
                    pause_glider: true,
                },
            ],
        };

        let mc = evaluate_exclusions(&cfg, Some(&fg("Minecraft", "COM.MOJANG.MINECRAFT", false)));
        assert!(mc.rails_paused && mc.anchor_paused && mc.glider_paused);
        assert_eq!(mc.matched_reason.as_deref(), Some("Paused for Minecraft"));

        let val = evaluate_exclusions(&cfg, Some(&fg("VALORANT", "valorant.exe", true)));
        assert!(val.rails_paused && val.anchor_paused && val.glider_paused);
        assert_eq!(val.matched_reason.as_deref(), Some("Paused for Valorant"));

        let safari = evaluate_exclusions(&cfg, Some(&fg("Safari", "com.apple.Safari", false)));
        assert!(!safari.any_paused());
        assert!(safari.matched_reason.is_none());
    }

    #[test]
    fn partial_per_subsystem_pause_and_rule_merging() {
        let cfg = ExclusionConfig {
            enabled: true,
            pause_all_in_fullscreen: false,
            rules: vec![
                AppExclusionRule {
                    id: "blender".into(),
                    app_name: "Blender".into(),
                    identifier: "org.blenderfoundation.blender".into(),
                    pause_rails: false,
                    pause_anchor: true,
                    pause_glider: false,
                },
                AppExclusionRule {
                    id: "blender-name".into(),
                    app_name: "Blender".into(),
                    identifier: "Blender".into(),
                    pause_rails: false,
                    pause_anchor: false,
                    pause_glider: true,
                },
            ],
        };

        let state = evaluate_exclusions(
            &cfg,
            Some(&fg("Blender", "org.blenderfoundation.blender", false)),
        );
        assert!(!state.rails_paused);
        assert!(state.anchor_paused);
        assert!(state.glider_paused);
        assert_eq!(state.matched_reason.as_deref(), Some("Paused for Blender"));
    }

    #[test]
    fn fullscreen_toggle_and_disabled_exclusions() {
        let app = fg("VLC", "org.videolan.vlc", true);

        let fs_off = ExclusionConfig {
            enabled: true,
            pause_all_in_fullscreen: false,
            rules: Vec::new(),
        };
        assert!(!evaluate_exclusions(&fs_off, Some(&app)).any_paused());

        let fs_on = ExclusionConfig {
            enabled: true,
            pause_all_in_fullscreen: true,
            rules: Vec::new(),
        };
        let paused = evaluate_exclusions(&fs_on, Some(&app));
        assert!(paused.rails_paused && paused.anchor_paused && paused.glider_paused);
        assert_eq!(paused.matched_reason.as_deref(), Some("Paused in fullscreen"));

        let disabled = ExclusionConfig {
            enabled: false,
            pause_all_in_fullscreen: true,
            rules: ExclusionConfig::preset_gaming_rules(),
        };
        assert!(!evaluate_exclusions(&disabled, Some(&app)).any_paused());
        assert!(!evaluate_exclusions(&fs_on, None).any_paused());
    }
}
