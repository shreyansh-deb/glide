/**
 * Generates an exact G2 continuous squircle SVG path (`cubic lead-in -> circular
 * apex arc -> cubic lead-out`, mirror-symmetric across 45 degrees).
 *
 * Continuity guarantees:
 * - At straight-edge joins (P0): curvature k = 0 identically (P0, P1, P2 collinear).
 * - At circular-arc joins (P3): curvature k = 1/r identically.
 * - As `radius` approaches `min(width, height) / 2`, effective smoothing smoothly
 *   tapers toward 0 so capsules/pills collapse to exact arcs with zero loops.
 */
export function buildG2SquirclePath(
  width: number,
  height: number,
  radius: number,
  smoothing = 0.6,
  inset = 0
): string {
  const x0 = inset;
  const y0 = inset;
  const w = Math.max(0, width - inset * 2);
  const h = Math.max(0, height - inset * 2);

  if (w <= 0 || h <= 0) {
    return "";
  }

  const maxR = Math.min(w, h) / 2;
  const r = Math.max(0, Math.min(radius, maxR));
  if (r <= 0.01) {
    return `M ${f(x0)} ${f(y0)} H ${f(x0 + w)} V ${f(y0 + h)} H ${f(x0)} Z`;
  }

  const requestedS = Math.max(0, Math.min(smoothing, 1));
  const clampedP = Math.min(r * (1 + requestedS), maxR);
  const s = r > 0 ? Math.max(0, Math.min(clampedP / r - 1, requestedS)) : 0;

  // Pure circular corners when smoothing tapers to zero (e.g. full pills/circles).
  if (s <= 0.002) {
    return [
      `M ${f(x0 + r)} ${f(y0)}`,
      `H ${f(x0 + w - r)}`,
      `A ${f(r)} ${f(r)} 0 0 1 ${f(x0 + w)} ${f(y0 + r)}`,
      `V ${f(y0 + h - r)}`,
      `A ${f(r)} ${f(r)} 0 0 1 ${f(x0 + w - r)} ${f(y0 + h)}`,
      `H ${f(x0 + r)}`,
      `A ${f(r)} ${f(r)} 0 0 1 ${f(x0)} ${f(y0 + h - r)}`,
      `V ${f(y0 + r)}`,
      `A ${f(r)} ${f(r)} 0 0 1 ${f(x0 + r)} ${f(y0)}`,
      "Z",
    ].join(" ");
  }

  const p = r * (1 + s);
  const angleBeta = (Math.PI / 2) * (1 - s); // Circular apex central angle
  const theta = (Math.PI / 2 - angleBeta) / 2; // Turn angle of each cubic lead-in
  const sinT = Math.sin(theta);
  const cosT = Math.cos(theta);
  const tanHalfT = Math.tan(theta / 2);

  // Tangent segment from arc join P3 back to edge intersection I (collinear with edge).
  const b = r * tanHalfT;
  const edgeToI = Math.max(0, p - (r - b));
  // Exact curvature match k(1) = 1/r => |I - P1| = (3/2) * b^2 / (r * sin(theta)).
  const idealP1FromI = sinT > 1e-6 ? (1.5 * b * b) / (r * sinT) : 0;
  const p1FromI = Math.min(idealP1FromI, edgeToI);
  // Distance along edge from corner start P0 to P1.
  const d1 = edgeToI - p1FromI;
  // Distance along edge from corner start P0 to P2 (= I).
  const d2 = edgeToI;
  // Distance from corner vertex to arc join along tangent/normal axes.
  const ax = r * (1 - sinT);
  const ay = r * (1 - cosT);

  const rx = x0 + w;
  const by = y0 + h;

  const d: string[] = [
    `M ${f(x0 + p)} ${f(y0)}`,
    `L ${f(rx - p)} ${f(y0)}`,

    // Top-right corner
    `C ${f(rx - p + d1)} ${f(y0)}, ${f(rx - p + d2)} ${f(y0)}, ${f(rx - ax)} ${f(y0 + ay)}`,
    `A ${f(r)} ${f(r)} 0 0 1 ${f(rx - ay)} ${f(y0 + ax)}`,
    `C ${f(rx)} ${f(y0 + p - d2)}, ${f(rx)} ${f(y0 + p - d1)}, ${f(rx)} ${f(y0 + p)}`,

    `L ${f(rx)} ${f(by - p)}`,

    // Bottom-right corner
    `C ${f(rx)} ${f(by - p + d1)}, ${f(rx)} ${f(by - p + d2)}, ${f(rx - ay)} ${f(by - ax)}`,
    `A ${f(r)} ${f(r)} 0 0 1 ${f(rx - ax)} ${f(by - ay)}`,
    `C ${f(rx - p + d2)} ${f(by)}, ${f(rx - p + d1)} ${f(by)}, ${f(rx - p)} ${f(by)}`,

    `L ${f(x0 + p)} ${f(by)}`,

    // Bottom-left corner
    `C ${f(x0 + p - d1)} ${f(by)}, ${f(x0 + p - d2)} ${f(by)}, ${f(x0 + ax)} ${f(by - ay)}`,
    `A ${f(r)} ${f(r)} 0 0 1 ${f(x0 + ay)} ${f(by - ax)}`,
    `C ${f(x0)} ${f(by - p + d2)}, ${f(x0)} ${f(by - p + d1)}, ${f(x0)} ${f(by - p)}`,

    `L ${f(x0)} ${f(y0 + p)}`,

    // Top-left corner
    `C ${f(x0)} ${f(y0 + p - d1)}, ${f(x0)} ${f(y0 + p - d2)}, ${f(x0 + ay)} ${f(y0 + ax)}`,
    `A ${f(r)} ${f(r)} 0 0 1 ${f(x0 + ax)} ${f(y0 + ay)}`,
    `C ${f(x0 + p - d2)} ${f(y0)}, ${f(x0 + p - d1)} ${f(y0)}, ${f(x0 + p)} ${f(y0)}`,

    "Z",
  ];

  return d.join(" ");
}

function f(n: number): string {
  return n.toFixed(2);
}
