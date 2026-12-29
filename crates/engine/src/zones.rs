use crate::types::{PadDimensionsMm, TouchContact, ZoneConfig, ZoneId};

/// Precomputed millimeter rectangles for the active trackpad layout.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ZoneGeometry {
    pub width_mm: f32,
    pub height_mm: f32,
    pub inner_left_mm: f32,
    pub inner_right_mm: f32,
    pub inner_top_mm: f32,
    pub inner_bottom_mm: f32,
    pub inner_center_x_mm: f32,
    pub inner_center_y_mm: f32,
    pub neutral_left_mm: f32,
    pub neutral_right_mm: f32,
    pub neutral_top_mm: f32,
    pub neutral_bottom_mm: f32,
    pub glider_left_mm: f32,
    pub glider_right_mm: f32,
}

/// Computes exact millimeter zone boundaries from pad dimensions and config.
pub fn compute_zone_geometry(dims: PadDimensionsMm, cfg: &ZoneConfig) -> ZoneGeometry {
    let width_mm = dims.width_mm.max(1.0);
    let height_mm = dims.height_mm.max(1.0);

    let left = cfg.left_rail_mm.clamp(0.0, width_mm);
    let right = cfg.right_rail_mm.clamp(0.0, (width_mm - left).max(0.0));
    let top = cfg.top_rail_mm.clamp(0.0, height_mm);
    let bottom = cfg.bottom_safe_mm.clamp(0.0, (height_mm - top).max(0.0));

    let inner_left_mm = left;
    let inner_right_mm = (width_mm - right).max(inner_left_mm);
    let inner_top_mm = top;
    let inner_bottom_mm = (height_mm - bottom).max(inner_top_mm);

    let inner_w = inner_right_mm - inner_left_mm;
    let inner_h = inner_bottom_mm - inner_top_mm;
    let inner_center_x_mm = inner_left_mm + inner_w * 0.5;
    let inner_center_y_mm = inner_top_mm + inner_h * 0.5;

    let ratio = cfg.neutral_center_ratio.clamp(0.0, 1.0);
    let neutral_half_w = inner_w * ratio * 0.5;
    let neutral_half_h = inner_h * ratio * 0.5;

    let guard = cfg.bottom_corner_guard_mm.max(0.0);
    let glider_left_mm = guard.max(inner_left_mm).min(inner_center_x_mm);
    let glider_right_mm = (width_mm - guard).min(inner_right_mm).max(inner_center_x_mm);

    ZoneGeometry {
        width_mm,
        height_mm,
        inner_left_mm,
        inner_right_mm,
        inner_top_mm,
        inner_bottom_mm,
        inner_center_x_mm,
        inner_center_y_mm,
        neutral_left_mm: inner_center_x_mm - neutral_half_w,
        neutral_right_mm: inner_center_x_mm + neutral_half_w,
        neutral_top_mm: inner_center_y_mm - neutral_half_h,
        neutral_bottom_mm: inner_center_y_mm + neutral_half_h,
        glider_left_mm,
        glider_right_mm,
    }
}

/// Classifies a physical coordinate `(x_mm, y_mm)` (top-left origin) into a [`ZoneId`].
///
/// Precedence:
/// 1. Outer vertical rails (`LeftRail`, `RightRail`) run full pad height.
/// 2. `TopRail` spans between side rails.
/// 3. Bottom strip (`y_mm >= inner_bottom_mm`) splits into centered `BottomGlider`
///    and outer corner-guard `BottomSafe` palm zones.
/// 4. Centered `neutral_center_ratio` box inside the active interior is `NeutralCenter`.
/// 5. Remaining four quadrants around the neutral box map to corner anchors.
pub fn classify_mm(x_mm: f32, y_mm: f32, dims: PadDimensionsMm, cfg: &ZoneConfig) -> ZoneId {
    let g = compute_zone_geometry(dims, cfg);
    let x = x_mm.clamp(0.0, g.width_mm);
    let y = y_mm.clamp(0.0, g.height_mm);

    if x <= g.inner_left_mm && cfg.left_rail_mm > 0.0 {
        return ZoneId::LeftRail;
    }
    if x >= g.inner_right_mm && cfg.right_rail_mm > 0.0 {
        return ZoneId::RightRail;
    }
    if y <= g.inner_top_mm && cfg.top_rail_mm > 0.0 {
        return ZoneId::TopRail;
    }
    if y >= g.inner_bottom_mm && cfg.bottom_safe_mm > 0.0 {
        if x >= g.glider_left_mm
            && x <= g.glider_right_mm
            && g.glider_right_mm > g.glider_left_mm
        {
            return ZoneId::BottomGlider;
        }
        return ZoneId::BottomSafe;
    }

    if x >= g.neutral_left_mm
        && x <= g.neutral_right_mm
        && y >= g.neutral_top_mm
        && y <= g.neutral_bottom_mm
    {
        return ZoneId::NeutralCenter;
    }

    match (x < g.inner_center_x_mm, y < g.inner_center_y_mm) {
        (true, true) => ZoneId::AnchorTopLeft,
        (false, true) => ZoneId::AnchorTopRight,
        (true, false) => ZoneId::AnchorBottomLeft,
        (false, false) => ZoneId::AnchorBottomRight,
    }
}

/// Re-classifies an existing [`TouchContact`] using the supplied dimensions and config.
pub fn classify_contact(contact: &mut TouchContact, dims: PadDimensionsMm, cfg: &ZoneConfig) {
    contact.zone = classify_mm(contact.x_mm, contact.y_mm, dims, cfg);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mbp16_dims() -> PadDimensionsMm {
        PadDimensionsMm {
            width_mm: 160.0,
            height_mm: 100.0,
            is_estimated: false,
        }
    }

    #[test]
    fn outer_rails_and_bottom_strip_precedence() {
        let dims = mbp16_dims();
        let cfg = ZoneConfig::default(); // 11 / 11 / 10 / 12, corner_guard=16, 0.55

        // Left & right rails win full height including corners
        assert_eq!(classify_mm(0.0, 0.0, dims, &cfg), ZoneId::LeftRail);
        assert_eq!(classify_mm(11.0, 50.0, dims, &cfg), ZoneId::LeftRail);
        assert_eq!(classify_mm(11.0, 99.0, dims, &cfg), ZoneId::LeftRail);

        assert_eq!(classify_mm(149.0, 0.0, dims, &cfg), ZoneId::RightRail);
        assert_eq!(classify_mm(160.0, 50.0, dims, &cfg), ZoneId::RightRail);
        assert_eq!(classify_mm(155.0, 98.0, dims, &cfg), ZoneId::RightRail);

        // Top rail spans between left and right rails
        assert_eq!(classify_mm(11.1, 0.0, dims, &cfg), ZoneId::TopRail);
        assert_eq!(classify_mm(80.0, 10.0, dims, &cfg), ZoneId::TopRail);
        assert_eq!(classify_mm(148.9, 9.5, dims, &cfg), ZoneId::TopRail);

        // Bottom strip: outer corner guards stay BottomSafe; center maps to BottomGlider.
        assert_eq!(classify_mm(12.0, 88.0, dims, &cfg), ZoneId::BottomSafe);
        assert_eq!(classify_mm(15.9, 95.0, dims, &cfg), ZoneId::BottomSafe);
        assert_eq!(classify_mm(144.1, 95.0, dims, &cfg), ZoneId::BottomSafe);
        assert_eq!(classify_mm(148.0, 95.0, dims, &cfg), ZoneId::BottomSafe);

        assert_eq!(classify_mm(16.0, 95.0, dims, &cfg), ZoneId::BottomGlider);
        assert_eq!(classify_mm(80.0, 100.0, dims, &cfg), ZoneId::BottomGlider);
        assert_eq!(classify_mm(144.0, 88.0, dims, &cfg), ZoneId::BottomGlider);
    }

    #[test]
    fn neutral_center_exact_55_percent_box() {
        let dims = mbp16_dims();
        let cfg = ZoneConfig::default();
        let g = compute_zone_geometry(dims, &cfg);

        assert!((g.neutral_right_mm - g.neutral_left_mm - 138.0 * 0.55).abs() < 1e-4);
        assert!((g.neutral_bottom_mm - g.neutral_top_mm - 78.0 * 0.55).abs() < 1e-4);

        assert_eq!(
            classify_mm(g.inner_center_x_mm, g.inner_center_y_mm, dims, &cfg),
            ZoneId::NeutralCenter
        );
        assert_eq!(
            classify_mm(g.neutral_left_mm, g.neutral_top_mm, dims, &cfg),
            ZoneId::NeutralCenter
        );
        assert_eq!(
            classify_mm(g.neutral_right_mm, g.neutral_bottom_mm, dims, &cfg),
            ZoneId::NeutralCenter
        );
        assert_eq!(
            classify_mm(g.neutral_left_mm - 0.1, g.neutral_top_mm, dims, &cfg),
            ZoneId::AnchorTopLeft
        );
    }

    #[test]
    fn four_corner_anchor_quadrants() {
        let dims = mbp16_dims();
        let cfg = ZoneConfig::default();

        assert_eq!(classify_mm(15.0, 15.0, dims, &cfg), ZoneId::AnchorTopLeft);
        assert_eq!(classify_mm(145.0, 15.0, dims, &cfg), ZoneId::AnchorTopRight);
        assert_eq!(classify_mm(15.0, 80.0, dims, &cfg), ZoneId::AnchorBottomLeft);
        assert_eq!(classify_mm(145.0, 80.0, dims, &cfg), ZoneId::AnchorBottomRight);
    }

    #[test]
    fn zero_width_rails_do_not_capture_edges() {
        let dims = mbp16_dims();
        let cfg = ZoneConfig {
            left_rail_mm: 0.0,
            right_rail_mm: 0.0,
            top_rail_mm: 0.0,
            bottom_safe_mm: 0.0,
            bottom_corner_guard_mm: 0.0,
            neutral_center_ratio: 0.5,
            lift_cooldown_ms: 450,
        };

        assert_eq!(classify_mm(0.0, 0.0, dims, &cfg), ZoneId::AnchorTopLeft);
        assert_eq!(classify_mm(160.0, 0.0, dims, &cfg), ZoneId::AnchorTopRight);
        assert_eq!(classify_mm(0.0, 100.0, dims, &cfg), ZoneId::AnchorBottomLeft);
        assert_eq!(classify_mm(160.0, 100.0, dims, &cfg), ZoneId::AnchorBottomRight);
    }

    #[test]
    fn out_of_bounds_coordinates_clamp_safely() {
        let dims = mbp16_dims();
        let cfg = ZoneConfig::default();

        assert_eq!(classify_mm(-50.0, -20.0, dims, &cfg), ZoneId::LeftRail);
        assert_eq!(classify_mm(300.0, 150.0, dims, &cfg), ZoneId::RightRail);
        assert_eq!(classify_mm(80.0, -10.0, dims, &cfg), ZoneId::TopRail);
        assert_eq!(classify_mm(80.0, 200.0, dims, &cfg), ZoneId::BottomGlider);
    }

    #[test]
    fn small_trackpad_and_validation_rules() {
        let dims = PadDimensionsMm {
            width_mm: 100.0,
            height_mm: 65.0,
            is_estimated: false,
        };
        let cfg = ZoneConfig::default();
        assert!(cfg.validate(dims).is_ok());
        assert_eq!(classify_mm(50.0, 32.0, dims, &cfg), ZoneId::NeutralCenter);

        let bad_cfg = ZoneConfig {
            left_rail_mm: 60.0,
            right_rail_mm: 40.0,
            ..ZoneConfig::default()
        };
        assert!(bad_cfg.validate(dims).is_err());

        let bad_guard = ZoneConfig {
            bottom_corner_guard_mm: 45.0,
            ..ZoneConfig::default()
        };
        assert!(bad_guard.validate(dims).is_err());
    }

    #[test]
    fn degenerate_config_does_not_panic() {
        let dims = PadDimensionsMm {
            width_mm: 10.0,
            height_mm: 10.0,
            is_estimated: true,
        };
        let cfg = ZoneConfig {
            left_rail_mm: 30.0,
            right_rail_mm: 30.0,
            top_rail_mm: 30.0,
            bottom_safe_mm: 30.0,
            bottom_corner_guard_mm: 30.0,
            neutral_center_ratio: 0.55,
            lift_cooldown_ms: 450,
        };
        let _ = classify_mm(5.0, 5.0, dims, &cfg);
    }
}
