use serde::{Deserialize, Serialize};

use crate::types::{TouchFrame, ZoneId};

/// Edge slide bar control identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RailKind {
    Brightness,
    Volume,
    Timeline,
}

impl RailKind {
    pub fn label(self) -> &'static str {
        match self {
            RailKind::Brightness => "Brightness",
            RailKind::Volume => "Volume",
            RailKind::Timeline => "Timeline",
        }
    }

    pub fn from_zone(zone: ZoneId) -> Option<Self> {
        match zone {
            ZoneId::LeftRail => Some(RailKind::Brightness),
            ZoneId::RightRail => Some(RailKind::Volume),
            ZoneId::TopRail => Some(RailKind::Timeline),
            _ => None,
        }
    }
}

/// High-level state machine phase surfaced to the live visualizer canvas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RailPhase {
    Idle,
    Armed,
    Active,
    Disarmed,
}

/// Millimeter-gated tuning parameters for the Edge Slide Bars.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RailConfig {
    pub enabled: bool,
    pub brightness_enabled: bool,
    pub volume_enabled: bool,
    pub timeline_enabled: bool,
    pub decision_distance_mm: f32,
    pub direction_ratio: f32,
    pub sweep_mm_full_range: f32,
    pub detent_step_percent: f32,
    pub timeline_step_mm: f32,
}

impl Default for RailConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            brightness_enabled: true,
            volume_enabled: true,
            timeline_enabled: true,
            decision_distance_mm: 2.6,
            direction_ratio: 1.35,
            sweep_mm_full_range: 72.0,
            detent_step_percent: 5.0,
            timeline_step_mm: 6.5,
        }
    }
}

impl RailConfig {
    pub fn is_rail_enabled(&self, rail: RailKind) -> bool {
        if !self.enabled {
            return false;
        }
        match rail {
            RailKind::Brightness => self.brightness_enabled,
            RailKind::Volume => self.volume_enabled,
            RailKind::Timeline => self.timeline_enabled,
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        let checks = [
            ("decision_distance_mm", self.decision_distance_mm, 0.5, 15.0),
            ("direction_ratio", self.direction_ratio, 1.0, 5.0),
            ("sweep_mm_full_range", self.sweep_mm_full_range, 20.0, 200.0),
            ("detent_step_percent", self.detent_step_percent, 1.0, 25.0),
            ("timeline_step_mm", self.timeline_step_mm, 1.5, 30.0),
        ];
        for (name, val, lo, hi) in checks {
            if !val.is_finite() || val < lo || val > hi {
                return Err(format!("{name} must be between {lo} and {hi}"));
            }
        }
        Ok(())
    }
}

/// Serializable state pushed to the floating click-through HUD window.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HudState {
    pub visible: bool,
    pub rail: RailKind,
    pub value_norm: f32,
    pub label: String,
    pub steps: i32,
    pub detent_seq: u64,
}

/// Lightweight phase/lock snapshot pushed to the main visualizer window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RailTelemetry {
    pub phase: RailPhase,
    pub rail: Option<RailKind>,
    pub cursor_frozen: bool,
}

/// Side-effect commands emitted by [`RailEngine`] for the OS adapter and HUD.
#[derive(Debug, Clone, PartialEq)]
pub enum EngineCommand {
    SetCursorFrozen(bool),
    AdjustBrightnessDelta(f32),
    AdjustVolumeDelta(f32),
    TimelineSeekStep { direction: i8, cumulative_steps: i32 },
    HapticDetent(RailKind),
    HudUpdate(HudState),
    HudHide,
}

#[derive(Debug, Clone, Copy)]
enum InternalState {
    Idle,
    Armed {
        rail: RailKind,
        contact_id: u32,
        origin_x: f32,
        origin_y: f32,
        armed_ms: u64,
        last_frame_ms: u64,
    },
    Active {
        rail: RailKind,
        contact_id: u32,
        last_x: f32,
        last_y: f32,
        detent_accum_pct: f32,
        timeline_accum_mm: f32,
        cumulative_steps: i32,
        last_frame_ms: u64,
    },
    Disarmed,
}

/// Armed timeout before a non-committal edge touch releases the cursor.
const ARM_TIMEOUT_MS: u64 = 160;
/// Safety watchdog timeout to guarantee the cursor never stays frozen if packets stop.
const WATCHDOG_TIMEOUT_MS: u64 = 1200;

/// Pure-Rust, OS-agnostic Edge Slide Bar state machine.
#[derive(Debug, Clone)]
pub struct RailEngine {
    config: RailConfig,
    state: InternalState,
    cursor_frozen: bool,
    brightness_norm: f32,
    volume_norm: f32,
    detent_seq: u64,
}

impl Default for RailEngine {
    fn default() -> Self {
        Self::new(RailConfig::default())
    }
}

impl RailEngine {
    pub fn new(config: RailConfig) -> Self {
        Self {
            config,
            state: InternalState::Idle,
            cursor_frozen: false,
            brightness_norm: 0.5,
            volume_norm: 0.5,
            detent_seq: 0,
        }
    }

    pub fn config(&self) -> RailConfig {
        self.config
    }

    pub fn set_config(&mut self, config: RailConfig) -> Vec<EngineCommand> {
        self.config = config;
        let mut cmds = Vec::new();
        match self.state {
            InternalState::Armed { rail, .. } | InternalState::Active { rail, .. }
                if !self.config.is_rail_enabled(rail) =>
            {
                self.cancel_to_idle(&mut cmds, true);
            }
            _ => {}
        }
        cmds
    }

    /// Seeds the current OS brightness or volume (`0.0..=1.0`) so HUD readouts match reality.
    pub fn sync_rail_value(&mut self, rail: RailKind, value_norm: f32) {
        let clamped = value_norm.clamp(0.0, 1.0);
        match rail {
            RailKind::Brightness => self.brightness_norm = clamped,
            RailKind::Volume => self.volume_norm = clamped,
            RailKind::Timeline => {}
        }
    }

    pub fn telemetry(&self) -> RailTelemetry {
        let (phase, rail) = match self.state {
            InternalState::Idle => (RailPhase::Idle, None),
            InternalState::Armed { rail, .. } => (RailPhase::Armed, Some(rail)),
            InternalState::Active { rail, .. } => (RailPhase::Active, Some(rail)),
            InternalState::Disarmed => (RailPhase::Disarmed, None),
        };
        RailTelemetry {
            phase,
            rail,
            cursor_frozen: self.cursor_frozen,
        }
    }

    /// Processes a single multitouch frame and returns ordered commands to dispatch.
    pub fn process_frame(&mut self, frame: &TouchFrame) -> Vec<EngineCommand> {
        let mut cmds = Vec::new();

        // Master or all-rail disable immediately releases any active lock.
        if !self.config.enabled {
            if self.cursor_frozen || matches!(self.state, InternalState::Active { .. }) {
                self.cancel_to_idle(&mut cmds, true);
            } else {
                self.state = InternalState::Idle;
            }
            return cmds;
        }

        // Finger lift / empty frame always resets cleanly to Idle.
        if frame.contacts.is_empty() {
            let had_hud = matches!(self.state, InternalState::Active { .. });
            if self.cursor_frozen || had_hud {
                self.cancel_to_idle(&mut cmds, had_hud);
            } else {
                self.state = InternalState::Idle;
            }
            return cmds;
        }

        // Strict single-finger gate: 2+ fingers immediately cancel to protect OS gestures.
        if frame.contacts.len() > 1 {
            let had_hud = matches!(self.state, InternalState::Active { .. });
            if self.cursor_frozen || had_hud {
                cmds.push(EngineCommand::SetCursorFrozen(false));
                self.cursor_frozen = false;
                if had_hud {
                    cmds.push(EngineCommand::HudHide);
                }
            }
            self.state = InternalState::Disarmed;
            return cmds;
        }

        let contact = &frame.contacts[0];

        // Ignore palm candidates (confidence == false) completely.
        if !contact.confidence {
            let had_hud = matches!(self.state, InternalState::Active { .. });
            if self.cursor_frozen || had_hud {
                cmds.push(EngineCommand::SetCursorFrozen(false));
                self.cursor_frozen = false;
                if had_hud {
                    cmds.push(EngineCommand::HudHide);
                }
                self.state = InternalState::Disarmed;
            }
            return cmds;
        }

        match self.state {
            InternalState::Idle => {
                if let Some(rail) = RailKind::from_zone(contact.zone) {
                    if self.config.is_rail_enabled(rail) {
                        self.cursor_frozen = true;
                        cmds.push(EngineCommand::SetCursorFrozen(true));
                        self.state = InternalState::Armed {
                            rail,
                            contact_id: contact.id,
                            origin_x: contact.x_mm,
                            origin_y: contact.y_mm,
                            armed_ms: frame.timestamp_ms,
                            last_frame_ms: frame.timestamp_ms,
                        };
                        return cmds;
                    }
                }
                // Touchdown started outside an enabled rail — stay disarmed until lift.
                self.state = InternalState::Disarmed;
            }

            InternalState::Armed {
                rail,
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
                let elapsed = frame.timestamp_ms.saturating_sub(armed_ms);

                if elapsed > ARM_TIMEOUT_MS && dist < self.config.decision_distance_mm {
                    self.release_to_disarmed(&mut cmds, false);
                    return cmds;
                }

                if dist >= self.config.decision_distance_mm {
                    let ratio = self.config.direction_ratio;
                    let locked = match rail {
                        RailKind::Brightness | RailKind::Volume => dy.abs() >= dx.abs() * ratio,
                        RailKind::Timeline => dx.abs() >= dy.abs() * ratio,
                    };

                    if locked {
                        self.state = InternalState::Active {
                            rail,
                            contact_id,
                            last_x: origin_x,
                            last_y: origin_y,
                            detent_accum_pct: 0.0,
                            timeline_accum_mm: 0.0,
                            cumulative_steps: 0,
                            last_frame_ms: frame.timestamp_ms,
                        };
                        self.step_active(contact.x_mm, contact.y_mm, frame.timestamp_ms, &mut cmds);
                        // Ensure HUD always becomes visible immediately on lock even if step was tiny.
                        if !cmds.iter().any(|c| matches!(c, EngineCommand::HudUpdate(_))) {
                            cmds.push(EngineCommand::HudUpdate(self.build_hud_state(rail, 0)));
                        }
                    } else {
                        self.release_to_disarmed(&mut cmds, false);
                    }
                    return cmds;
                }

                self.state = InternalState::Armed {
                    rail,
                    contact_id,
                    origin_x,
                    origin_y,
                    armed_ms,
                    last_frame_ms: frame.timestamp_ms,
                };
            }

            InternalState::Active { contact_id, .. } => {
                if contact.id != contact_id {
                    self.release_to_disarmed(&mut cmds, true);
                    return cmds;
                }
                self.step_active(contact.x_mm, contact.y_mm, frame.timestamp_ms, &mut cmds);
            }

            InternalState::Disarmed => {}
        }

        cmds
    }

    /// Immediately cancels any active/armed rail lock and resets back to Idle.
    pub fn force_cancel(&mut self) -> Vec<EngineCommand> {
        let mut cmds = Vec::new();
        let had_hud = matches!(self.state, InternalState::Active { .. });
        if self.cursor_frozen || had_hud {
            self.cancel_to_idle(&mut cmds, had_hud);
        } else {
            self.state = InternalState::Idle;
        }
        cmds
    }

    /// Safety watchdog: unfreezes cursor if no packets arrive for > 1200 ms while locked.
    pub fn check_watchdog(&mut self, now_ms: u64) -> Vec<EngineCommand> {
        let mut cmds = Vec::new();
        match self.state {
            InternalState::Armed { last_frame_ms, .. }
                if now_ms.saturating_sub(last_frame_ms) > WATCHDOG_TIMEOUT_MS =>
            {
                self.cancel_to_idle(&mut cmds, false);
            }
            InternalState::Active { last_frame_ms, .. }
                if now_ms.saturating_sub(last_frame_ms) > WATCHDOG_TIMEOUT_MS =>
            {
                self.cancel_to_idle(&mut cmds, true);
            }
            _ => {}
        }
        cmds
    }

    fn step_active(
        &mut self,
        x_mm: f32,
        y_mm: f32,
        timestamp_ms: u64,
        cmds: &mut Vec<EngineCommand>,
    ) {
        let InternalState::Active {
            rail,
            contact_id,
            last_x,
            last_y,
            detent_accum_pct,
            timeline_accum_mm,
            cumulative_steps,
            ..
        } = self.state
        else {
            return;
        };

        let mut new_detent_accum = detent_accum_pct;
        let mut new_timeline_accum = timeline_accum_mm;
        let mut new_steps = cumulative_steps;

        match rail {
            RailKind::Brightness | RailKind::Volume => {
                // Top-left origin: moving finger UP decreases y_mm => positive delta.
                let dy_up = last_y - y_mm;
                let sweep = self.config.sweep_mm_full_range.max(10.0);
                let delta_norm = dy_up / sweep;

                if delta_norm.abs() > 1e-5 {
                    match rail {
                        RailKind::Brightness => {
                            self.brightness_norm = (self.brightness_norm + delta_norm).clamp(0.0, 1.0);
                            cmds.push(EngineCommand::AdjustBrightnessDelta(delta_norm));
                        }
                        RailKind::Volume => {
                            self.volume_norm = (self.volume_norm + delta_norm).clamp(0.0, 1.0);
                            cmds.push(EngineCommand::AdjustVolumeDelta(delta_norm));
                        }
                        RailKind::Timeline => unreachable!(),
                    }

                    new_detent_accum += delta_norm * 100.0;
                    let step_pct = self.config.detent_step_percent.max(1.0);
                    while new_detent_accum.abs() >= step_pct {
                        let sign = if new_detent_accum > 0.0 { 1.0 } else { -1.0 };
                        new_detent_accum -= sign * step_pct;
                        self.detent_seq = self.detent_seq.wrapping_add(1);
                        cmds.push(EngineCommand::HapticDetent(rail));
                    }

                    cmds.push(EngineCommand::HudUpdate(self.build_hud_state(rail, 0)));
                }
            }
            RailKind::Timeline => {
                new_timeline_accum += x_mm - last_x;
                let step_mm = self.config.timeline_step_mm.max(1.0);
                let mut stepped = false;
                while new_timeline_accum.abs() >= step_mm {
                    let direction: i8 = if new_timeline_accum > 0.0 { 1 } else { -1 };
                    new_timeline_accum -= (direction as f32) * step_mm;
                    new_steps += direction as i32;
                    self.detent_seq = self.detent_seq.wrapping_add(1);
                    cmds.push(EngineCommand::TimelineSeekStep {
                        direction,
                        cumulative_steps: new_steps,
                    });
                    cmds.push(EngineCommand::HapticDetent(RailKind::Timeline));
                    stepped = true;
                }
                if stepped {
                    cmds.push(EngineCommand::HudUpdate(
                        self.build_hud_state(RailKind::Timeline, new_steps),
                    ));
                }
            }
        }

        self.state = InternalState::Active {
            rail,
            contact_id,
            last_x: x_mm,
            last_y: y_mm,
            detent_accum_pct: new_detent_accum,
            timeline_accum_mm: new_timeline_accum,
            cumulative_steps: new_steps,
            last_frame_ms: timestamp_ms,
        };
    }

    fn build_hud_state(&self, rail: RailKind, steps: i32) -> HudState {
        let value_norm = match rail {
            RailKind::Brightness => self.brightness_norm,
            RailKind::Volume => self.volume_norm,
            RailKind::Timeline => (0.5 + (steps as f32) * 0.08).clamp(0.0, 1.0),
        };
        HudState {
            visible: true,
            rail,
            value_norm,
            label: rail.label().to_string(),
            steps,
            detent_seq: self.detent_seq,
        }
    }

    fn cancel_to_idle(&mut self, cmds: &mut Vec<EngineCommand>, hide_hud: bool) {
        if self.cursor_frozen {
            cmds.push(EngineCommand::SetCursorFrozen(false));
            self.cursor_frozen = false;
        }
        if hide_hud {
            cmds.push(EngineCommand::HudHide);
        }
        self.state = InternalState::Idle;
    }

    fn release_to_disarmed(&mut self, cmds: &mut Vec<EngineCommand>, hide_hud: bool) {
        if self.cursor_frozen {
            cmds.push(EngineCommand::SetCursorFrozen(false));
            self.cursor_frozen = false;
        }
        if hide_hud {
            cmds.push(EngineCommand::HudHide);
        }
        self.state = InternalState::Disarmed;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{PadDimensionsMm, TouchContact, ZoneConfig};
    use crate::zones::classify_mm;

    fn frame(ts: u64, contacts: Vec<TouchContact>) -> TouchFrame {
        TouchFrame {
            timestamp_ms: ts,
            scan_time: ts as u32,
            contacts,
            hz: 125.0,
        }
    }

    fn touch(id: u32, x_mm: f32, y_mm: f32, confidence: bool) -> TouchContact {
        let dims = PadDimensionsMm {
            width_mm: 160.0,
            height_mm: 100.0,
            is_estimated: false,
        };
        let cfg = ZoneConfig::default();
        TouchContact {
            id,
            x_norm: x_mm / dims.width_mm,
            y_norm: y_mm / dims.height_mm,
            x_mm,
            y_mm,
            width_mm: 8.0,
            height_mm: 8.0,
            confidence,
            tip_down: true,
            zone: classify_mm(x_mm, y_mm, dims, &cfg),
        }
    }

    #[test]
    fn left_rail_vertical_slide_locks_brightness_and_up_is_positive() {
        let mut engine = RailEngine::default();
        engine.sync_rail_value(RailKind::Brightness, 0.5);

        // Fresh touchdown in LeftRail freezes cursor and arms Brightness.
        let c1 = engine.process_frame(&frame(0, vec![touch(1, 5.0, 60.0, true)]));
        assert_eq!(c1, vec![EngineCommand::SetCursorFrozen(true)]);
        assert_eq!(engine.telemetry().phase, RailPhase::Armed);
        assert_eq!(engine.telemetry().rail, Some(RailKind::Brightness));

        // Slide UP by 4.0 mm (> 2.6 mm decision distance, pure vertical).
        let c2 = engine.process_frame(&frame(16, vec![touch(1, 5.2, 56.0, true)]));
        assert_eq!(engine.telemetry().phase, RailPhase::Active);
        let delta = c2.iter().find_map(|c| match c {
            EngineCommand::AdjustBrightnessDelta(d) => Some(*d),
            _ => None,
        });
        assert!(delta.expect("expected brightness delta") > 0.0);
        assert!(c2.iter().any(|c| matches!(c, EngineCommand::HapticDetent(RailKind::Brightness))));
        assert!(c2.iter().any(|c| matches!(c, EngineCommand::HudUpdate(_))));

        // Finger lift immediately unfreezes and hides HUD.
        let c3 = engine.process_frame(&frame(40, vec![]));
        assert_eq!(c3, vec![EngineCommand::SetCursorFrozen(false), EngineCommand::HudHide]);
        assert_eq!(engine.telemetry().phase, RailPhase::Idle);
        assert!(!engine.telemetry().cursor_frozen);
    }

    #[test]
    fn right_rail_vertical_slide_locks_volume_and_down_is_negative() {
        let mut engine = RailEngine::default();
        let _ = engine.process_frame(&frame(0, vec![touch(2, 155.0, 30.0, true)]));
        assert_eq!(engine.telemetry().rail, Some(RailKind::Volume));

        let c2 = engine.process_frame(&frame(20, vec![touch(2, 155.0, 38.0, true)]));
        let delta = c2.iter().find_map(|c| match c {
            EngineCommand::AdjustVolumeDelta(d) => Some(*d),
            _ => None,
        });
        assert!(delta.expect("expected volume delta") < 0.0);
        assert!(c2.iter().any(|c| matches!(c, EngineCommand::HapticDetent(RailKind::Volume))));
    }

    #[test]
    fn inward_swipe_disarms_and_unfreezes_cursor() {
        let mut engine = RailEngine::default();
        let c1 = engine.process_frame(&frame(0, vec![touch(1, 5.0, 50.0, true)]));
        assert_eq!(c1, vec![EngineCommand::SetCursorFrozen(true)]);

        // Swipe inward horizontally (+5 mm X, +0.5 mm Y)
        let c2 = engine.process_frame(&frame(20, vec![touch(1, 10.0, 50.5, true)]));
        assert_eq!(c2, vec![EngineCommand::SetCursorFrozen(false)]);
        assert_eq!(engine.telemetry().phase, RailPhase::Disarmed);
        assert!(!engine.telemetry().cursor_frozen);

        // Remains disarmed even if moving vertically later before lift.
        let c3 = engine.process_frame(&frame(36, vec![touch(1, 10.0, 30.0, true)]));
        assert!(c3.is_empty());
    }

    #[test]
    fn arm_timeout_disarms_and_unfreezes() {
        let mut engine = RailEngine::default();
        let _ = engine.process_frame(&frame(0, vec![touch(1, 5.0, 50.0, true)]));
        let c2 = engine.process_frame(&frame(200, vec![touch(1, 5.0, 50.5, true)]));
        assert_eq!(c2, vec![EngineCommand::SetCursorFrozen(false)]);
        assert_eq!(engine.telemetry().phase, RailPhase::Disarmed);
    }

    #[test]
    fn top_rail_horizontal_drag_emits_timeline_seek_steps() {
        let mut engine = RailEngine::default();
        let _ = engine.process_frame(&frame(0, vec![touch(3, 60.0, 4.0, true)]));
        assert_eq!(engine.telemetry().rail, Some(RailKind::Timeline));

        // Drag right by 14 mm (timeline_step_mm = 6.5 => 2 forward steps)
        let c2 = engine.process_frame(&frame(30, vec![touch(3, 74.0, 4.5, true)]));
        let steps: Vec<(i8, i32)> = c2
            .iter()
            .filter_map(|c| match c {
                EngineCommand::TimelineSeekStep {
                    direction,
                    cumulative_steps,
                } => Some((*direction, *cumulative_steps)),
                _ => None,
            })
            .collect();
        assert_eq!(steps, vec![(1, 1), (1, 2)]);

        // Moving left by 7 mm with +1.0 mm remainder gives -6.0 mm (just shy of -6.5 mm).
        let c_mid = engine.process_frame(&frame(45, vec![touch(3, 67.0, 4.5, true)]));
        assert!(c_mid.is_empty());

        // Moving 1 mm further left crosses -6.5 mm => 1 backward step (cumulative 1).
        let c3 = engine.process_frame(&frame(55, vec![touch(3, 66.0, 4.5, true)]));
        assert!(c3.contains(&EngineCommand::TimelineSeekStep {
            direction: -1,
            cumulative_steps: 1,
        }));
    }

    #[test]
    fn second_finger_immediately_cancels_and_unfreezes() {
        let mut engine = RailEngine::default();
        let _ = engine.process_frame(&frame(0, vec![touch(1, 5.0, 60.0, true)]));
        let _ = engine.process_frame(&frame(16, vec![touch(1, 5.0, 52.0, true)]));
        assert_eq!(engine.telemetry().phase, RailPhase::Active);

        let cancel = engine.process_frame(&frame(
            24,
            vec![touch(1, 5.0, 52.0, true), touch(2, 80.0, 50.0, true)],
        ));
        assert_eq!(
            cancel,
            vec![EngineCommand::SetCursorFrozen(false), EngineCommand::HudHide]
        );
        assert_eq!(engine.telemetry().phase, RailPhase::Disarmed);
        assert!(!engine.telemetry().cursor_frozen);
    }

    #[test]
    fn palm_candidate_never_arms_rail() {
        let mut engine = RailEngine::default();
        let c = engine.process_frame(&frame(0, vec![touch(9, 5.0, 50.0, false)]));
        assert!(c.is_empty());
        assert_eq!(engine.telemetry().phase, RailPhase::Idle);
        assert!(!engine.telemetry().cursor_frozen);
    }

    #[test]
    fn watchdog_releases_stuck_cursor_after_timeout() {
        let mut engine = RailEngine::default();
        let _ = engine.process_frame(&frame(100, vec![touch(1, 5.0, 50.0, true)]));
        let _ = engine.process_frame(&frame(120, vec![touch(1, 5.0, 44.0, true)]));
        assert!(engine.telemetry().cursor_frozen);

        assert!(engine.check_watchdog(900).is_empty());
        let tripped = engine.check_watchdog(1400);
        assert_eq!(
            tripped,
            vec![EngineCommand::SetCursorFrozen(false), EngineCommand::HudHide]
        );
        assert_eq!(engine.telemetry().phase, RailPhase::Idle);
    }
}
