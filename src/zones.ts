import type { PadDimensionsMm, ZoneConfig, ZoneId } from "./types";

export interface ZoneGeometry {
  widthMm: number;
  heightMm: number;
  innerLeftMm: number;
  innerRightMm: number;
  innerTopMm: number;
  innerBottomMm: number;
  innerCenterXMm: number;
  innerCenterYMm: number;
  neutralLeftMm: number;
  neutralRightMm: number;
  neutralTopMm: number;
  neutralBottomMm: number;
  gliderLeftMm: number;
  gliderRightMm: number;
}

/**
 * Exact mirror of `crates/engine/src/zones.rs` so canvas overlays
 * and the virtual pad simulator match Rust hit classification pixel-for-pixel.
 */
export function computeZoneGeometry(
  dims: PadDimensionsMm,
  cfg: ZoneConfig
): ZoneGeometry {
  const widthMm = Math.max(dims.width_mm, 1);
  const heightMm = Math.max(dims.height_mm, 1);

  const left = Math.min(Math.max(cfg.left_rail_mm, 0), widthMm);
  const right = Math.min(Math.max(cfg.right_rail_mm, 0), Math.max(widthMm - left, 0));
  const top = Math.min(Math.max(cfg.top_rail_mm, 0), heightMm);
  const bottom = Math.min(Math.max(cfg.bottom_safe_mm, 0), Math.max(heightMm - top, 0));

  const innerLeftMm = left;
  const innerRightMm = Math.max(widthMm - right, innerLeftMm);
  const innerTopMm = top;
  const innerBottomMm = Math.max(heightMm - bottom, innerTopMm);

  const innerW = innerRightMm - innerLeftMm;
  const innerH = innerBottomMm - innerTopMm;
  const innerCenterXMm = innerLeftMm + innerW * 0.5;
  const innerCenterYMm = innerTopMm + innerH * 0.5;

  const ratio = Math.min(Math.max(cfg.neutral_center_ratio, 0), 1);
  const neutralHalfW = innerW * ratio * 0.5;
  const neutralHalfH = innerH * ratio * 0.5;

  const guard = Math.max(cfg.bottom_corner_guard_mm, 0);
  const gliderLeftMm = Math.min(Math.max(guard, innerLeftMm), innerCenterXMm);
  const gliderRightMm = Math.max(Math.min(widthMm - guard, innerRightMm), innerCenterXMm);

  return {
    widthMm,
    heightMm,
    innerLeftMm,
    innerRightMm,
    innerTopMm,
    innerBottomMm,
    innerCenterXMm,
    innerCenterYMm,
    neutralLeftMm: innerCenterXMm - neutralHalfW,
    neutralRightMm: innerCenterXMm + neutralHalfW,
    neutralTopMm: innerCenterYMm - neutralHalfH,
    neutralBottomMm: innerCenterYMm + neutralHalfH,
    gliderLeftMm,
    gliderRightMm,
  };
}

export function classifyMm(
  xMm: number,
  yMm: number,
  dims: PadDimensionsMm,
  cfg: ZoneConfig
): ZoneId {
  const g = computeZoneGeometry(dims, cfg);
  const x = Math.min(Math.max(xMm, 0), g.widthMm);
  const y = Math.min(Math.max(yMm, 0), g.heightMm);

  if (x <= g.innerLeftMm && cfg.left_rail_mm > 0) return "LeftRail";
  if (x >= g.innerRightMm && cfg.right_rail_mm > 0) return "RightRail";
  if (y <= g.innerTopMm && cfg.top_rail_mm > 0) return "TopRail";
  if (y >= g.innerBottomMm && cfg.bottom_safe_mm > 0) {
    if (
      x >= g.gliderLeftMm &&
      x <= g.gliderRightMm &&
      g.gliderRightMm > g.gliderLeftMm
    ) {
      return "BottomGlider";
    }
    return "BottomSafe";
  }

  if (
    x >= g.neutralLeftMm &&
    x <= g.neutralRightMm &&
    y >= g.neutralTopMm &&
    y <= g.neutralBottomMm
  ) {
    return "NeutralCenter";
  }

  if (x < g.innerCenterXMm && y < g.innerCenterYMm) return "AnchorTopLeft";
  if (x >= g.innerCenterXMm && y < g.innerCenterYMm) return "AnchorTopRight";
  if (x < g.innerCenterXMm && y >= g.innerCenterYMm) return "AnchorBottomLeft";
  return "AnchorBottomRight";
}
