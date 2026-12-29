use serde::{Deserialize, Serialize};

use crate::types::{PadDimensionsMm, TouchFrame, ZoneConfig, ZoneId};

/// Distance threshold (mm) that confirms a pending single-finger anchor warp early.
const EARLY_CONFIRM_DISTANCE_MM: f32 = 1.2;

/// Screen coordinate projection strategy for anchor touchdowns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AnchorMappingMode {
    /// Maps touchdown proportionally across the screen with `edge_inset_px` margins.
    ContinuousInset,
    /// Snaps cleanly to 4 muscle-memory screen points inset 12% from each corner.
    QuadrantSnap,
}

/// Tuning parameters for Absolute Anchor -> Relative Glide cursor warping.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AnchorConfig {
    pub enabled: bool,
    pub mapping_mode: AnchorMappingMode,
    pub lift_cooldown_ms: u32,
    pub confirm_delay_ms: u32,
    pub two_finger_undo_window_ms: u32,
    pub edge_inset_px: f32,
    pub haptic_on_warp: bool,
    pub show_warp_indicator: bool,
}

impl Default for AnchorConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            mapping_mode: AnchorMappingMode::ContinuousInset,
            lift_cooldown_ms: 450,
            confirm_delay_ms: 35,
            two_finger_undo_window_ms: 150,
            edge_inset_px: 28.0,
            haptic_on_warp: true,
            show_warp_indicator: true,
        }
    }
}

impl AnchorConfig {
    pub fn validate(&self) -> Result<(), String> {
        if self.lift_cooldown_ms > 3000 {
            return Err("lift_cooldown_ms must be <= 3000 ms".into());
        }
        if self.confirm_delay_ms > 300 {
            return Err("confirm_delay_ms must be <= 300 ms".into());
        }
        if self.two_finger_undo_window_ms > 600 {
            return Err("two_finger_undo_window_ms must be <= 600 ms".into());
        }
        if !self.edge_inset_px.is_finite() || !(0.0..=160.0).contains(&self.edge_inset_px) {
            return Err("edge_inset_px must be between 0 and 160 px".into());
        }
        Ok(())
    }
}

/// Serializable visual feedback payload emitted to the main visualizer and HUD pill.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnchorEventPayload {
    pub zone: ZoneId,
    pub pad_x_norm: f32,
    pub pad_y_norm: f32,
    pub screen_x_norm: f32,
    pub screen_y_norm: f32,
    pub undone: bool,
    pub timestamp_ms: u64,
    pub seq: u64,
}

/// Side-effect commands emitted by [`AnchorEngine`].
#[derive(Debug, Clone, PartialEq)]
pub enum AnchorCommand {
    WarpCursor {
        target_x_norm: f32,
        target_y_norm: f32,
        edge_inset_px: f32,
        zone: ZoneId,
        save_undo_snapshot: bool,
    },
    UndoLastWarp,
    HapticAnchorPulse,
    AnchorVisualEvent(AnchorEventPayload),
}

pub fn is_anchor_zone(zone: ZoneId) -> bool {
    matches!(
        zone,
        ZoneId::AnchorTopLeft
            | ZoneId::AnchorTopRight
            | ZoneId::AnchorBottomLeft
            | ZoneId::AnchorBottomRight
    )
}

pub fn map_anchor_to_screen(
    zone: ZoneId,
    pad_x_norm: f32,
    pad_y_norm: f32,
    mode: AnchorMappingMode,
    dims: PadDimensionsMm,
    zone_cfg: &ZoneConfig,
) -> (f32, f32) {
    match mode {
        AnchorMappingMode::QuadrantSnap => match zone {
            ZoneId::AnchorTopLeft => (0.12, 0.12),
            ZoneId::AnchorTopRight => (0.88, 0.12),
            ZoneId::AnchorBottomLeft => (0.12, 0.88),
            ZoneId::AnchorBottomRight => (0.88, 0.88),
            _ => (0.5, 0.5),
        },
        AnchorMappingMode::ContinuousInset => {
            let w = dims.width_mm.max(1.0);
            let h = dims.height_mm.max(1.0);
            let left_norm = (zone_cfg.left_rail_mm / w).clamp(0.0, 0.45);
            let right_norm = (zone_cfg.right_rail_mm / w).clamp(0.0, 0.45);
            let top_norm = (zone_cfg.top_rail_mm / h).clamp(0.0, 0.45);
            let bottom_norm = (zone_cfg.bottom_safe_mm / h).clamp(0.0, 0.45);

            let span_x = (1.0 - left_norm - right_norm).max(0.05);
            let span_y = (1.0 - top_norm - bottom_norm).max(0.05);

            let sx = ((pad_x_norm - left_norm) / span_x).clamp(0.0, 1.0);
            let sy = ((pad_y_norm - top_norm) / span_y).clamp(0.0, 1.0);
            (sx, sy)
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum AnchorState {
    Idle,
    PendingConfirm {
        contact_id: u32,
        zone: ZoneId,
        origin_x_mm: f32,
        origin_y_mm: f32,
        origin_x_norm: f32,
        origin_y_norm: f32,
        down_ms: u64,
    },
    Warped {
        zone: ZoneId,
        pad_x_norm: f32,
        pad_y_norm: f32,
        screen_x_norm: f32,
        screen_y_norm: f32,
        warped_at_ms: u64,
    },
    SuppressedUntilLift,
}

/// Pure-Rust, OS-agnostic Absolute Anchor -> Relative Glide state machine.
#[derive(Debug, Clone)]
pub struct AnchorEngine {
    config: AnchorConfig,
    state: AnchorState,
    last_all_lifted_ms: Option<u64>,
    had_contacts: bool,
    seq: u64,
}

impl Default for AnchorEngine {
    fn default() -> Self {
        Self::new(AnchorConfig::default())
    }
}

impl AnchorEngine {
    pub fn new(config: AnchorConfig) -> Self {
        Self {
            config,
            state: AnchorState::Idle,
            last_all_lifted_ms: None,
            had_contacts: false,
            seq: 0,
        }
    }

    pub fn config(&self) -> AnchorConfig {
        self.config
    }

    pub fn set_config(&mut self, config: AnchorConfig) {
        self.config = config;
        if !self.config.enabled && matches!(self.state, AnchorState::PendingConfirm { .. }) {
            self.state = AnchorState::SuppressedUntilLift;
        }
    }

    /// Resets any pending/warped anchor state safely (used on panic pause or exclusion switch).
    pub fn reset(&mut self) {
        self.state = AnchorState::Idle;
    }

    /// Remaining cooldown time (ms) before the next fresh anchor touchdown can warp.
    pub fn cooldown_remaining_ms(&self, now_ms: u64) -> u64 {
        let Some(lifted) = self.last_all_lifted_ms else {
            return 0;
        };
        let elapsed = now_ms.saturating_sub(lifted);
        (self.config.lift_cooldown_ms as u64).saturating_sub(elapsed)
    }

    /// Processes one multitouch frame alongside `RailEngine` busy state and mouse button state.
    pub fn process_frame(
        &mut self,
        frame: &TouchFrame,
        rail_busy: bool,
        mouse_button_down: bool,
        dims: PadDimensionsMm,
        zone_cfg: &ZoneConfig,
    ) -> Vec<AnchorCommand> {
        let mut cmds = Vec::new();
        let now_ms = frame.timestamp_ms;

        // Track empty lift transition so lift-cooldown protects rapid local re-touches / rowing.
        if frame.contacts.is_empty() {
            if self.had_contacts {
                self.last_all_lifted_ms = Some(now_ms);
                self.had_contacts = false;
            }
            self.state = AnchorState::Idle;
            return cmds;
        }

        let is_fresh_touchdown = !self.had_contacts;
        self.had_contacts = true;

        if !self.config.enabled {
            self.state = AnchorState::SuppressedUntilLift;
            return cmds;
        }

        // Handle multi-touch immediately (staggered 2-finger scroll safety & undo).
        if frame.contacts.len() > 1 {
            match self.state {
                AnchorState::Warped {
                    zone,
                    pad_x_norm,
                    pad_y_norm,
                    screen_x_norm,
                    screen_y_norm,
                    warped_at_ms,
                } if now_ms.saturating_sub(warped_at_ms)
                    <= self.config.two_finger_undo_window_ms as u64 =>
                {
                    self.seq = self.seq.wrapping_add(1);
                    cmds.push(AnchorCommand::UndoLastWarp);
                    cmds.push(AnchorCommand::AnchorVisualEvent(AnchorEventPayload {
                        zone,
                        pad_x_norm,
                        pad_y_norm,
                        screen_x_norm,
                        screen_y_norm,
                        undone: true,
                        timestamp_ms: now_ms,
                        seq: self.seq,
                    }));
                }
                _ => {}
            }
            self.state = AnchorState::SuppressedUntilLift;
            return cmds;
        }

        // Rail priority & drag protection: never warp while edge rails or mouse buttons are active.
        if rail_busy || mouse_button_down {
            self.state = AnchorState::SuppressedUntilLift;
            return cmds;
        }

        let contact = &frame.contacts[0];

        // Ignore palm rejection candidates completely.
        if !contact.confidence {
            if matches!(self.state, AnchorState::PendingConfirm { .. }) {
                self.state = AnchorState::SuppressedUntilLift;
            }
            return cmds;
        }

        match self.state {
            AnchorState::Idle => {
                if !is_fresh_touchdown || !is_anchor_zone(contact.zone) {
                    self.state = AnchorState::SuppressedUntilLift;
                    return cmds;
                }

                // Enforce lift-cooldown so rapid re-touches / rowing remain pure relative.
                if self.cooldown_remaining_ms(now_ms) > 0 {
                    self.state = AnchorState::SuppressedUntilLift;
                    return cmds;
                }

                self.state = AnchorState::PendingConfirm {
                    contact_id: contact.id,
                    zone: contact.zone,
                    origin_x_mm: contact.x_mm,
                    origin_y_mm: contact.y_mm,
                    origin_x_norm: contact.x_norm,
                    origin_y_norm: contact.y_norm,
                    down_ms: now_ms,
                };

                // Support instant confirm when confirm_delay_ms == 0.
                if self.config.confirm_delay_ms == 0 {
                    self.commit_warp(now_ms, dims, zone_cfg, &mut cmds);
                }
            }

            AnchorState::PendingConfirm {
                contact_id,
                origin_x_mm,
                origin_y_mm,
                down_ms,
                ..
            } => {
                if contact.id != contact_id {
                    self.state = AnchorState::SuppressedUntilLift;
                    return cmds;
                }

                let travel = (contact.x_mm - origin_x_mm).hypot(contact.y_mm - origin_y_mm);
                let elapsed = now_ms.saturating_sub(down_ms);
                if elapsed >= self.config.confirm_delay_ms as u64
                    || travel >= EARLY_CONFIRM_DISTANCE_MM
                {
                    self.commit_warp(now_ms, dims, zone_cfg, &mut cmds);
                }
            }

            // Once warped, keep cursor strictly in seamless native OS relative glide until lift.
            AnchorState::Warped { .. } | AnchorState::SuppressedUntilLift => {}
        }

        cmds
    }

    /// Checks whether a stationary finger in `PendingConfirm` has satisfied `confirm_delay_ms`
    /// even if the trackpad driver pauses duplicate frame emission while the finger holds still.
    pub fn poll_confirm(
        &mut self,
        now_ms: u64,
        rail_busy: bool,
        mouse_button_down: bool,
        dims: PadDimensionsMm,
        zone_cfg: &ZoneConfig,
    ) -> Vec<AnchorCommand> {
        let mut cmds = Vec::new();
        if rail_busy || mouse_button_down || !self.config.enabled {
            if matches!(self.state, AnchorState::PendingConfirm { .. }) {
                self.state = AnchorState::SuppressedUntilLift;
            }
            return cmds;
        }
        if let AnchorState::PendingConfirm { down_ms, .. } = self.state {
            if now_ms.saturating_sub(down_ms) >= self.config.confirm_delay_ms as u64 {
                self.commit_warp(now_ms, dims, zone_cfg, &mut cmds);
            }
        }
        cmds
    }

    fn commit_warp(
        &mut self,
        now_ms: u64,
        dims: PadDimensionsMm,
        zone_cfg: &ZoneConfig,
        cmds: &mut Vec<AnchorCommand>,
    ) {
        let AnchorState::PendingConfirm {
            zone,
            origin_x_norm,
            origin_y_norm,
            ..
        } = self.state
        else {
            return;
        };

        let (sx, sy) = map_anchor_to_screen(
            zone,
            origin_x_norm,
            origin_y_norm,
            self.config.mapping_mode,
            dims,
            zone_cfg,
        );

        self.seq = self.seq.wrapping_add(1);
        cmds.push(AnchorCommand::WarpCursor {
            target_x_norm: sx,
            target_y_norm: sy,
            edge_inset_px: self.config.edge_inset_px,
            zone,
            save_undo_snapshot: true,
        });
        if self.config.haptic_on_warp {
            cmds.push(AnchorCommand::HapticAnchorPulse);
        }
        cmds.push(AnchorCommand::AnchorVisualEvent(AnchorEventPayload {
            zone,
            pad_x_norm: origin_x_norm,
            pad_y_norm: origin_y_norm,
            screen_x_norm: sx,
            screen_y_norm: sy,
            undone: false,
            timestamp_ms: now_ms,
            seq: self.seq,
        }));

        self.state = AnchorState::Warped {
            zone,
            pad_x_norm: origin_x_norm,
            pad_y_norm: origin_y_norm,
            screen_x_norm: sx,
            screen_y_norm: sy,
            warped_at_ms: now_ms,
        };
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
        ZoneConfig::default()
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
    fn all_four_anchors_warp_after_confirm_delay_continuous_and_snap() {
        let d = dims();
        let z = zcfg();

        // ContinuousInset mode
        let mut eng = AnchorEngine::default();
        let corners = [
            (20.0, 18.0, ZoneId::AnchorTopLeft),
            (140.0, 18.0, ZoneId::AnchorTopRight),
            (20.0, 80.0, ZoneId::AnchorBottomLeft),
            (140.0, 80.0, ZoneId::AnchorBottomRight),
        ];
        let mut t = 1000u64;
        for (x, y, expected_zone) in corners {
            let c1 = eng.process_frame(&frame(t, vec![touch(1, x, y, true)]), false, false, d, &z);
            assert!(c1.is_empty(), "should wait for confirm delay");
            let c2 = eng.process_frame(
                &frame(t + 40, vec![touch(1, x, y, true)]),
                false,
                false,
                d,
                &z,
            );
            let warped = c2.iter().find_map(|c| match c {
                AnchorCommand::WarpCursor {
                    zone,
                    target_x_norm,
                    target_y_norm,
                    save_undo_snapshot,
                    ..
                } => Some((*zone, *target_x_norm, *target_y_norm, *save_undo_snapshot)),
                _ => None,
            });
            let (zone, sx, sy, undo) = warped.expect("expected warp");
            assert_eq!(zone, expected_zone);
            assert!((0.0..=1.0).contains(&sx));
            assert!((0.0..=1.0).contains(&sy));
            assert!(undo);
            assert!(c2.iter().any(|c| matches!(c, AnchorCommand::HapticAnchorPulse)));
            // Lift and wait past 450 ms cooldown
            let _ = eng.process_frame(&frame(t + 80, vec![]), false, false, d, &z);
            t += 600;
        }

        // QuadrantSnap mode
        let mut snap = AnchorEngine::new(AnchorConfig {
            mapping_mode: AnchorMappingMode::QuadrantSnap,
            ..Default::default()
        });
        let _ = snap.process_frame(&frame(0, vec![touch(1, 140.0, 18.0, true)]), false, false, d, &z);
        // Early confirm via >= 1.2 mm travel
        let c = snap.process_frame(&frame(8, vec![touch(1, 141.5, 18.0, true)]), false, false, d, &z);
        assert!(c.iter().any(|cmd| matches!(
            cmd,
            AnchorCommand::WarpCursor {
                target_x_norm,
                target_y_norm,
                zone: ZoneId::AnchorTopRight,
                ..
            } if (*target_x_norm - 0.88).abs() < 1e-5 && (*target_y_norm - 0.12).abs() < 1e-5
        )));
    }

    #[test]
    fn non_anchor_zones_and_rail_busy_never_warp() {
        let d = dims();
        let z = zcfg();
        let mut eng = AnchorEngine::default();
        for (x, y) in [(80.0, 50.0), (5.0, 50.0), (155.0, 50.0), (80.0, 5.0), (80.0, 95.0)] {
            let c1 = eng.process_frame(&frame(0, vec![touch(1, x, y, true)]), false, false, d, &z);
            let c2 = eng.process_frame(&frame(50, vec![touch(1, x + 2.0, y, true)]), false, false, d, &z);
            assert!(c1.is_empty() && c2.is_empty());
            let _ = eng.process_frame(&frame(80, vec![]), false, false, d, &z);
        }

        let busy = eng.process_frame(&frame(1000, vec![touch(1, 20.0, 18.0, true)]), true, false, d, &z);
        let busy2 = eng.process_frame(&frame(1060, vec![touch(1, 22.0, 18.0, true)]), true, false, d, &z);
        assert!(busy.is_empty() && busy2.is_empty());
    }

    #[test]
    fn lift_cooldown_suppresses_rapid_retouch_then_allows_after_450ms() {
        let d = dims();
        let z = zcfg();
        let mut eng = AnchorEngine::default();

        // First warp at t=100..140, lift at t=200
        let _ = eng.process_frame(&frame(100, vec![touch(1, 20.0, 18.0, true)]), false, false, d, &z);
        let first = eng.process_frame(&frame(140, vec![touch(1, 20.0, 18.0, true)]), false, false, d, &z);
        assert!(first.iter().any(|c| matches!(c, AnchorCommand::WarpCursor { .. })));
        let _ = eng.process_frame(&frame(200, vec![]), false, false, d, &z);

        // Re-touch at t=500 (300 ms < 450 ms) => suppressed!
        assert_eq!(eng.cooldown_remaining_ms(500), 150);
        let _ = eng.process_frame(&frame(500, vec![touch(2, 140.0, 18.0, true)]), false, false, d, &z);
        let sup = eng.process_frame(&frame(560, vec![touch(2, 142.0, 18.0, true)]), false, false, d, &z);
        assert!(sup.is_empty());
        let _ = eng.process_frame(&frame(600, vec![]), false, false, d, &z);

        // Re-touch at t=1060 (460 ms >= 450 ms) => warps!
        assert_eq!(eng.cooldown_remaining_ms(1060), 0);
        let _ = eng.process_frame(&frame(1060, vec![touch(3, 140.0, 18.0, true)]), false, false, d, &z);
        let ok = eng.process_frame(&frame(1100, vec![touch(3, 140.0, 18.0, true)]), false, false, d, &z);
        assert!(ok.iter().any(|c| matches!(c, AnchorCommand::WarpCursor { .. })));
    }

    #[test]
    fn staggered_second_finger_blocks_or_undoes_warp() {
        let d = dims();
        let z = zcfg();
        let mut eng = AnchorEngine::default();

        // 2nd finger lands inside confirm_delay_ms => zero warp
        let _ = eng.process_frame(&frame(100, vec![touch(1, 20.0, 18.0, true)]), false, false, d, &z);
        let block = eng.process_frame(
            &frame(115, vec![touch(1, 20.0, 18.0, true), touch(2, 80.0, 50.0, true)]),
            false,
            false,
            d,
            &z,
        );
        assert!(block.is_empty());
        let _ = eng.process_frame(&frame(200, vec![]), false, false, d, &z);

        // 2nd finger lands 60 ms after warp (<= 150 ms undo window) => UndoLastWarp!
        let _ = eng.process_frame(&frame(1000, vec![touch(3, 140.0, 18.0, true)]), false, false, d, &z);
        let w = eng.process_frame(&frame(1040, vec![touch(3, 140.0, 18.0, true)]), false, false, d, &z);
        assert!(w.iter().any(|c| matches!(c, AnchorCommand::WarpCursor { .. })));

        let undo = eng.process_frame(
            &frame(1100, vec![touch(3, 140.0, 18.0, true), touch(4, 80.0, 50.0, true)]),
            false,
            false,
            d,
            &z,
        );
        assert!(undo.contains(&AnchorCommand::UndoLastWarp));
        assert!(undo.iter().any(|c| matches!(
            c,
            AnchorCommand::AnchorVisualEvent(ev) if ev.undone
        )));
    }

    #[test]
    fn palm_and_mouse_button_down_never_warp() {
        let d = dims();
        let z = zcfg();
        let mut eng = AnchorEngine::default();

        let p1 = eng.process_frame(&frame(0, vec![touch(1, 20.0, 18.0, false)]), false, false, d, &z);
        let p2 = eng.process_frame(&frame(50, vec![touch(1, 22.0, 18.0, false)]), false, false, d, &z);
        assert!(p1.is_empty() && p2.is_empty());
        let _ = eng.process_frame(&frame(80, vec![]), false, false, d, &z);

        let b1 = eng.process_frame(&frame(900, vec![touch(2, 20.0, 18.0, true)]), false, true, d, &z);
        let b2 = eng.process_frame(&frame(960, vec![touch(2, 22.0, 18.0, true)]), false, true, d, &z);
        assert!(b1.is_empty() && b2.is_empty());
    }
}
