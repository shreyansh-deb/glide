use serde::{Deserialize, Serialize};

use crate::types::{PadDimensionsMm, TouchFrame, ZoneConfig, ZoneId};
use crate::zones::compute_zone_geometry;

const ARM_TIMEOUT_MS: u64 = 180;
const WATCHDOG_TIMEOUT_MS: u64 = 1500;
const HYSTERESIS_FRACTION: f32 = 0.025;

/// Configuration for the centered bottom App Glider switcher bar.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GliderConfig {
    pub enabled: bool,
    pub decision_distance_mm: f32,
    pub direction_ratio: f32,
    pub cancel_upward_mm: f32,
    pub haptic_on_item_change: bool,
}

impl Default for GliderConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            decision_distance_mm: 3.5,
            direction_ratio: 1.5,
            cancel_upward_mm: 22.0,
            haptic_on_item_change: true,
        }
    }
}

impl GliderConfig {
    pub fn validate(&self) -> Result<(), String> {
        let checks = [
            ("decision_distance_mm", self.decision_distance_mm, 1.0, 15.0),
            ("direction_ratio", self.direction_ratio, 1.0, 5.0),
            ("cancel_upward_mm", self.cancel_upward_mm, 8.0, 60.0),
        ];
        for (name, val, lo, hi) in checks {
            if !val.is_finite() || val < lo || val > hi {
                return Err(format!("{name} must be between {lo} and {hi}"));
            }
        }
        Ok(())
    }
}

/// Running user GUI application entry rendered in the floating App Glider pill.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppEntry {
    pub id: String,
    pub name: String,
    pub pid: u32,
    pub is_active: bool,
    pub icon_png_base64: Option<String>,
}

/// High-level App Glider phase surfaced to the live trackpad visualizer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GliderPhase {
    Idle,
    Armed,
    Active,
    Disarmed,
}

/// Lightweight telemetry pushed to the main window visualizer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GliderTelemetry {
    pub phase: GliderPhase,
    pub cursor_frozen: bool,
    pub cancel_hover: bool,
    pub selected_index: usize,
}

/// Side-effect commands emitted by [`GliderEngine`].
#[derive(Debug, Clone, PartialEq)]
pub enum GliderCommand {
    SetCursorFrozen(bool),
    OpenGlider {
        pointer_norm: f32,
    },
    UpdateSelection {
        selected_index: usize,
        pointer_norm: f32,
        cancel_hover: bool,
    },
    HapticItemTick,
    CommitApp {
        selected_index: usize,
    },
    CancelGlider,
}

#[derive(Debug, Clone, Copy)]
enum InternalState {
    Idle,
    Armed {
        contact_id: u32,
        origin_x: f32,
        origin_y: f32,
        armed_ms: u64,
        last_frame_ms: u64,
    },
    Active {
        contact_id: u32,
        origin_y: f32,
        selected_index: usize,
        pointer_norm: f32,
        cancel_hover: bool,
        last_frame_ms: u64,
    },
    Disarmed,
}

fn pointer_norm_in_glider(x_mm: f32, dims: PadDimensionsMm, zone_cfg: &ZoneConfig) -> f32 {
    let g = compute_zone_geometry(dims, zone_cfg);
    let span = (g.glider_right_mm - g.glider_left_mm).max(1.0);
    ((x_mm - g.glider_left_mm) / span).clamp(0.0, 1.0)
}

fn select_index_with_hysteresis(
    pointer_norm: f32,
    app_count: usize,
    prev_index: usize,
) -> usize {
    if app_count == 0 {
        return 0;
    }
    let count_f = app_count as f32;
    let clamped_prev = prev_index.min(app_count - 1);
    let p = pointer_norm.clamp(0.0, 1.0);

    // Keep hysteresis bounded so narrow tiles (>14 apps) stay crisp and responsive.
    let margin = HYSTERESIS_FRACTION.min(0.35 / count_f);
    let low = (clamped_prev as f32) / count_f - margin;
    let high = ((clamped_prev + 1) as f32) / count_f + margin;
    if p >= low && p <= high {
        return clamped_prev;
    }

    ((p * count_f).floor() as usize).min(app_count - 1)
}

/// Pure-Rust, OS-agnostic Bottom Taskbar / App Glider state machine.
#[derive(Debug, Clone)]
pub struct GliderEngine {
    config: GliderConfig,
    state: InternalState,
    cursor_frozen: bool,
    app_count: usize,
}

impl Default for GliderEngine {
    fn default() -> Self {
        Self::new(GliderConfig::default())
    }
}

impl GliderEngine {
    pub fn new(config: GliderConfig) -> Self {
        Self {
            config,
            state: InternalState::Idle,
            cursor_frozen: false,
            app_count: 0,
        }
    }

    pub fn config(&self) -> GliderConfig {
        self.config
    }

    pub fn set_config(&mut self, config: GliderConfig) -> Vec<GliderCommand> {
        self.config = config;
        let mut cmds = Vec::new();
        if !self.config.enabled
            && matches!(self.state, InternalState::Armed { .. } | InternalState::Active { .. })
        {
            self.cancel_to_idle(&mut cmds);
        }
        cmds
    }

    /// Updates the running app count after `OpenGlider` snapshots the OS app list.
    pub fn set_app_count(&mut self, app_count: usize, initial_pointer_norm: f32) -> usize {
        self.app_count = app_count;
        let idx = if app_count == 0 {
            0
        } else {
            ((initial_pointer_norm.clamp(0.0, 1.0) * app_count as f32).floor() as usize)
                .min(app_count - 1)
        };
        if let InternalState::Active {
            selected_index,
            pointer_norm,
            ..
        } = &mut self.state
        {
            *selected_index = idx;
            *pointer_norm = initial_pointer_norm.clamp(0.0, 1.0);
        }
        idx
    }

    pub fn telemetry(&self) -> GliderTelemetry {
        match self.state {
            InternalState::Idle => GliderTelemetry {
                phase: GliderPhase::Idle,
                cursor_frozen: self.cursor_frozen,
                cancel_hover: false,
                selected_index: 0,
            },
            InternalState::Armed { .. } => GliderTelemetry {
                phase: GliderPhase::Armed,
                cursor_frozen: self.cursor_frozen,
                cancel_hover: false,
                selected_index: 0,
            },
            InternalState::Active {
                selected_index,
                cancel_hover,
                ..
            } => GliderTelemetry {
                phase: GliderPhase::Active,
                cursor_frozen: self.cursor_frozen,
                cancel_hover,
                selected_index,
            },
            InternalState::Disarmed => GliderTelemetry {
                phase: GliderPhase::Disarmed,
                cursor_frozen: self.cursor_frozen,
                cancel_hover: false,
                selected_index: 0,
            },
        }
    }

    pub fn is_busy(&self) -> bool {
        matches!(self.state, InternalState::Armed { .. } | InternalState::Active { .. })
    }

    /// Processes a single multitouch frame alongside `rail_active` and `mouse_button_down`.
    pub fn process_frame(
        &mut self,
        frame: &TouchFrame,
        rail_active: bool,
        mouse_button_down: bool,
        dims: PadDimensionsMm,
        zone_cfg: &ZoneConfig,
    ) -> Vec<GliderCommand> {
        let mut cmds = Vec::new();
        let now_ms = frame.timestamp_ms;

        if !self.config.enabled {
            if self.cursor_frozen || matches!(self.state, InternalState::Active { .. }) {
                self.cancel_to_idle(&mut cmds);
            } else {
                self.state = InternalState::Idle;
            }
            return cmds;
        }

        // Finger lift: commit or cancel if active, always unfreezing cursor.
        if frame.contacts.is_empty() {
            match self.state {
                InternalState::Active {
                    selected_index,
                    cancel_hover,
                    ..
                } => {
                    if self.cursor_frozen {
                        cmds.push(GliderCommand::SetCursorFrozen(false));
                        self.cursor_frozen = false;
                    }
                    if cancel_hover || self.app_count == 0 {
                        cmds.push(GliderCommand::CancelGlider);
                    } else {
                        cmds.push(GliderCommand::CommitApp { selected_index });
                    }
                    self.state = InternalState::Idle;
                }
                InternalState::Armed { .. } => {
                    if self.cursor_frozen {
                        cmds.push(GliderCommand::SetCursorFrozen(false));
                        self.cursor_frozen = false;
                    }
                    self.state = InternalState::Idle;
                }
                _ => {
                    self.state = InternalState::Idle;
                }
            }
            return cmds;
        }

        // Strict single-finger gate: 2nd finger cancels immediately.
        if frame.contacts.len() > 1 {
            let was_active = matches!(self.state, InternalState::Active { .. });
            if self.cursor_frozen {
                cmds.push(GliderCommand::SetCursorFrozen(false));
                self.cursor_frozen = false;
            }
            if was_active {
                cmds.push(GliderCommand::CancelGlider);
            }
            self.state = InternalState::Disarmed;
            return cmds;
        }

        if rail_active || mouse_button_down {
            let was_active = matches!(self.state, InternalState::Active { .. });
            if self.cursor_frozen {
                cmds.push(GliderCommand::SetCursorFrozen(false));
                self.cursor_frozen = false;
            }
            if was_active {
                cmds.push(GliderCommand::CancelGlider);
            }
            self.state = InternalState::Disarmed;
            return cmds;
        }

        let contact = &frame.contacts[0];

        // Ignore palm rejection candidates completely.
        if !contact.confidence {
            let was_active = matches!(self.state, InternalState::Active { .. });
            if self.cursor_frozen {
                cmds.push(GliderCommand::SetCursorFrozen(false));
                self.cursor_frozen = false;
            }
            if was_active {
                cmds.push(GliderCommand::CancelGlider);
            }
            self.state = InternalState::Disarmed;
            return cmds;
        }

        match self.state {
            InternalState::Idle => {
                if contact.zone == ZoneId::BottomGlider {
                    self.cursor_frozen = true;
                    cmds.push(GliderCommand::SetCursorFrozen(true));
                    self.state = InternalState::Armed {
                        contact_id: contact.id,
                        origin_x: contact.x_mm,
                        origin_y: contact.y_mm,
                        armed_ms: now_ms,
                        last_frame_ms: now_ms,
                    };
                } else {
                    self.state = InternalState::Disarmed;
                }
            }

            InternalState::Armed {
                contact_id,
                origin_x,
                origin_y,
                armed_ms,
                ..
            } => {
                if contact.id != contact_id {
                    self.release_to_disarmed(&mut cmds, false);
                    return cmds;
                }

                let dx = contact.x_mm - origin_x;
                let dy = contact.y_mm - origin_y;
                let dist = dx.hypot(dy);
                let elapsed = now_ms.saturating_sub(armed_ms);

                if elapsed > ARM_TIMEOUT_MS && dist < self.config.decision_distance_mm {
                    self.release_to_disarmed(&mut cmds, false);
                    return cmds;
                }

                if dist >= self.config.decision_distance_mm {
                    if dx.abs() >= dy.abs() * self.config.direction_ratio {
                        let ptr_norm = pointer_norm_in_glider(contact.x_mm, dims, zone_cfg);
                        cmds.push(GliderCommand::OpenGlider {
                            pointer_norm: ptr_norm,
                        });
                        let initial_idx = if self.app_count == 0 {
                            0
                        } else {
                            ((ptr_norm * self.app_count as f32).floor() as usize)
                                .min(self.app_count - 1)
                        };
                        self.state = InternalState::Active {
                            contact_id,
                            origin_y,
                            selected_index: initial_idx,
                            pointer_norm: ptr_norm,
                            cancel_hover: false,
                            last_frame_ms: now_ms,
                        };
                    } else {
                        // Upward swipe or vertical jitter -> disarm immediately to preserve native input.
                        self.release_to_disarmed(&mut cmds, false);
                    }
                    return cmds;
                }

                self.state = InternalState::Armed {
                    contact_id,
                    origin_x,
                    origin_y,
                    armed_ms,
                    last_frame_ms: now_ms,
                };
            }

            InternalState::Active {
                contact_id,
                origin_y,
                selected_index: prev_idx,
                pointer_norm: prev_norm,
                cancel_hover: prev_cancel,
                ..
            } => {
                if contact.id != contact_id {
                    self.release_to_disarmed(&mut cmds, true);
                    return cmds;
                }

                let ptr_norm = pointer_norm_in_glider(contact.x_mm, dims, zone_cfg);
                let cancel_hover = (origin_y - contact.y_mm) >= self.config.cancel_upward_mm;
                let next_idx = if self.app_count == 0 {
                    0
                } else {
                    select_index_with_hysteresis(ptr_norm, self.app_count, prev_idx)
                };

                let item_changed = next_idx != prev_idx && self.app_count > 0;
                if item_changed && !cancel_hover && self.config.haptic_on_item_change {
                    cmds.push(GliderCommand::HapticItemTick);
                }

                if item_changed
                    || cancel_hover != prev_cancel
                    || (ptr_norm - prev_norm).abs() > 0.002
                {
                    cmds.push(GliderCommand::UpdateSelection {
                        selected_index: next_idx,
                        pointer_norm: ptr_norm,
                        cancel_hover,
                    });
                }

                self.state = InternalState::Active {
                    contact_id,
                    origin_y,
                    selected_index: next_idx,
                    pointer_norm: ptr_norm,
                    cancel_hover,
                    last_frame_ms: now_ms,
                };
            }

            InternalState::Disarmed => {}
        }

        cmds
    }

    /// Immediately cancels any active/armed glider lock and resets back to Idle.
    pub fn force_cancel(&mut self) -> Vec<GliderCommand> {
        let mut cmds = Vec::new();
        if self.cursor_frozen || matches!(self.state, InternalState::Active { .. }) {
            self.cancel_to_idle(&mut cmds);
        } else {
            self.state = InternalState::Idle;
        }
        cmds
    }

    /// Safety watchdog: cancels and unfreezes if no frame arrives for > 1500 ms.
    pub fn check_watchdog(&mut self, now_ms: u64) -> Vec<GliderCommand> {
        let mut cmds = Vec::new();
        match self.state {
            InternalState::Armed { last_frame_ms, .. }
                if now_ms.saturating_sub(last_frame_ms) > WATCHDOG_TIMEOUT_MS =>
            {
                self.cancel_to_idle(&mut cmds);
            }
            InternalState::Active { last_frame_ms, .. }
                if now_ms.saturating_sub(last_frame_ms) > WATCHDOG_TIMEOUT_MS =>
            {
                self.cancel_to_idle(&mut cmds);
            }
            _ => {}
        }
        cmds
    }

    fn cancel_to_idle(&mut self, cmds: &mut Vec<GliderCommand>) {
        let was_active = matches!(self.state, InternalState::Active { .. });
        if self.cursor_frozen {
            cmds.push(GliderCommand::SetCursorFrozen(false));
            self.cursor_frozen = false;
        }
        if was_active {
            cmds.push(GliderCommand::CancelGlider);
        }
        self.state = InternalState::Idle;
    }

    fn release_to_disarmed(&mut self, cmds: &mut Vec<GliderCommand>, was_active: bool) {
        if self.cursor_frozen {
            cmds.push(GliderCommand::SetCursorFrozen(false));
            self.cursor_frozen = false;
        }
        if was_active {
            cmds.push(GliderCommand::CancelGlider);
        }
        self.state = InternalState::Disarmed;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::TouchContact;
    use crate::zones::classify_mm;

    fn dims() -> PadDimensionsMm {
        PadDimensionsMm {
            width_mm: 160.0,
            height_mm: 100.0,
            is_estimated: false,
        }
    }

    fn zcfg() -> ZoneConfig {
        ZoneConfig::default() // glider x: [16..144] (128mm), y: [88..100]
    }

    fn frame(ts: u64, contacts: Vec<TouchContact>) -> TouchFrame {
        TouchFrame {
            timestamp_ms: ts,
            scan_time: ts as u32,
            contacts,
            hz: 125.0,
        }
    }

    fn touch(id: u32, x_mm: f32, y_mm: f32, confidence: bool) -> TouchContact {
        let d = dims();
        let z = zcfg();
        TouchContact {
            id,
            x_norm: x_mm / d.width_mm,
            y_norm: y_mm / d.height_mm,
            x_mm,
            y_mm,
            width_mm: 8.0,
            height_mm: 8.0,
            confidence,
            tip_down: true,
            zone: classify_mm(x_mm, y_mm, d, &z),
        }
    }

    #[test]
    fn horizontal_slide_opens_selects_with_hysteresis_and_commits() {
        let d = dims();
        let z = zcfg();
        let mut eng = GliderEngine::default();

        let c1 = eng.process_frame(&frame(0, vec![touch(1, 30.0, 94.0, true)]), false, false, d, &z);
        assert_eq!(c1, vec![GliderCommand::SetCursorFrozen(true)]);
        assert_eq!(eng.telemetry().phase, GliderPhase::Armed);

        // Slide right 5 mm (> 3.5 mm, horizontal) -> OpenGlider
        let c2 = eng.process_frame(&frame(24, vec![touch(1, 35.0, 94.5, true)]), false, false, d, &z);
        let ptr_norm = c2.iter().find_map(|c| match c {
            GliderCommand::OpenGlider { pointer_norm } => Some(*pointer_norm),
            _ => None,
        }).expect("expected OpenGlider");
        assert_eq!(eng.telemetry().phase, GliderPhase::Active);

        // Populate 4 apps (boundaries at 0.25, 0.50, 0.75)
        let init_idx = eng.set_app_count(4, ptr_norm);
        assert_eq!(init_idx, 0);

        // Just past 0.25 boundary (0.26 -> x = 16 + 128*0.26 = 49.28) stays on 0 due to 2.5% hysteresis
        let c_hyst = eng.process_frame(&frame(40, vec![touch(1, 49.28, 94.5, true)]), false, false, d, &z);
        assert!(!c_hyst.iter().any(|c| matches!(c, GliderCommand::HapticItemTick)));
        assert_eq!(eng.telemetry().selected_index, 0);

        // Move firmly into app 2 (x = 88 mm => norm = 0.5625)
        let c_move = eng.process_frame(&frame(60, vec![touch(1, 88.0, 94.5, true)]), false, false, d, &z);
        assert!(c_move.contains(&GliderCommand::HapticItemTick));
        assert_eq!(eng.telemetry().selected_index, 2);

        // Lift finger -> unfreezes and commits app 2
        let c_lift = eng.process_frame(&frame(90, vec![]), false, false, d, &z);
        assert_eq!(
            c_lift,
            vec![
                GliderCommand::SetCursorFrozen(false),
                GliderCommand::CommitApp { selected_index: 2 },
            ]
        );
        assert_eq!(eng.telemetry().phase, GliderPhase::Idle);
    }

    #[test]
    fn upward_swipe_disarms_and_quick_tap_never_opens() {
        let d = dims();
        let z = zcfg();
        let mut eng = GliderEngine::default();

        // Upward swipe
        let _ = eng.process_frame(&frame(0, vec![touch(1, 80.0, 94.0, true)]), false, false, d, &z);
        let c = eng.process_frame(&frame(20, vec![touch(1, 80.5, 88.0, true)]), false, false, d, &z);
        assert_eq!(c, vec![GliderCommand::SetCursorFrozen(false)]);
        assert_eq!(eng.telemetry().phase, GliderPhase::Disarmed);
        let _ = eng.process_frame(&frame(40, vec![]), false, false, d, &z);

        // Quick tap
        let _ = eng.process_frame(&frame(200, vec![touch(2, 80.0, 94.0, true)]), false, false, d, &z);
        let tap_lift = eng.process_frame(&frame(240, vec![]), false, false, d, &z);
        assert_eq!(tap_lift, vec![GliderCommand::SetCursorFrozen(false)]);
        assert_eq!(eng.telemetry().phase, GliderPhase::Idle);
    }

    #[test]
    fn upward_pull_while_active_triggers_cancel_hover_and_cancels_on_lift() {
        let d = dims();
        let z = zcfg();
        let mut eng = GliderEngine::default();

        let _ = eng.process_frame(&frame(0, vec![touch(1, 40.0, 95.0, true)]), false, false, d, &z);
        let c2 = eng.process_frame(&frame(20, vec![touch(1, 46.0, 95.0, true)]), false, false, d, &z);
        let p = match c2[0] {
            GliderCommand::OpenGlider { pointer_norm } => pointer_norm,
            _ => panic!("expected OpenGlider"),
        };
        eng.set_app_count(5, p);

        // Pull upward 24 mm (>= 22 mm cancel_upward_mm)
        let c_up = eng.process_frame(&frame(50, vec![touch(1, 70.0, 71.0, true)]), false, false, d, &z);
        assert!(eng.telemetry().cancel_hover);
        assert!(c_up.iter().any(|c| matches!(
            c,
            GliderCommand::UpdateSelection { cancel_hover: true, .. }
        )));

        let c_lift = eng.process_frame(&frame(80, vec![]), false, false, d, &z);
        assert_eq!(
            c_lift,
            vec![GliderCommand::SetCursorFrozen(false), GliderCommand::CancelGlider]
        );
    }

    #[test]
    fn second_finger_palm_button_and_empty_apps_are_safe() {
        let d = dims();
        let z = zcfg();
        let mut eng = GliderEngine::default();

        // Second finger cancels active glider
        let _ = eng.process_frame(&frame(0, vec![touch(1, 40.0, 94.0, true)]), false, false, d, &z);
        let _ = eng.process_frame(&frame(20, vec![touch(1, 46.0, 94.0, true)]), false, false, d, &z);
        eng.set_app_count(3, 0.25);
        let c2 = eng.process_frame(
            &frame(40, vec![touch(1, 46.0, 94.0, true), touch(2, 80.0, 50.0, true)]),
            false,
            false,
            d,
            &z,
        );
        assert_eq!(
            c2,
            vec![GliderCommand::SetCursorFrozen(false), GliderCommand::CancelGlider]
        );
        let _ = eng.process_frame(&frame(60, vec![]), false, false, d, &z);

        // Palm never arms
        assert!(eng.process_frame(&frame(200, vec![touch(3, 80.0, 94.0, false)]), false, false, d, &z).is_empty());
        let _ = eng.process_frame(&frame(220, vec![]), false, false, d, &z);

        // Mouse button held never arms
        assert!(eng.process_frame(&frame(300, vec![touch(4, 80.0, 94.0, true)]), false, true, d, &z).is_empty());
        let _ = eng.process_frame(&frame(320, vec![]), false, false, d, &z);

        // app_count == 0 never panics and cancels cleanly
        let _ = eng.process_frame(&frame(400, vec![touch(5, 40.0, 94.0, true)]), false, false, d, &z);
        let _ = eng.process_frame(&frame(420, vec![touch(5, 46.0, 94.0, true)]), false, false, d, &z);
        eng.set_app_count(0, 0.25);
        let _ = eng.process_frame(&frame(440, vec![touch(5, 90.0, 94.0, true)]), false, false, d, &z);
        let lift = eng.process_frame(&frame(460, vec![]), false, false, d, &z);
        assert_eq!(
            lift,
            vec![GliderCommand::SetCursorFrozen(false), GliderCommand::CancelGlider]
        );
    }

    #[test]
    fn watchdog_cancels_after_silence() {
        let d = dims();
        let z = zcfg();
        let mut eng = GliderEngine::default();
        let _ = eng.process_frame(&frame(100, vec![touch(1, 40.0, 94.0, true)]), false, false, d, &z);
        let _ = eng.process_frame(&frame(120, vec![touch(1, 46.0, 94.0, true)]), false, false, d, &z);
        assert!(eng.check_watchdog(1000).is_empty());
        assert_eq!(
            eng.check_watchdog(1700),
            vec![GliderCommand::SetCursorFrozen(false), GliderCommand::CancelGlider]
        );
    }
}
