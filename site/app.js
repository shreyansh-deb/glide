/* ============================================================================
   Glide GitHub Pages Showcase — Interactive Trackpad Engine & UI Controller
   Zero external deps · G2 squircles (0.6) · 5 solid themes · Procedural WebAudio
   ============================================================================ */
(() => {
  "use strict";

  const PAD_W_MM = 157.8;
  const PAD_H_MM = 97.6;
  const LEFT_RAIL_MM = 11.0;
  const RIGHT_RAIL_MM = 11.0;
  const TOP_RAIL_MM = 10.0;
  const BOTTOM_SAFE_MM = 12.0;
  const CORNER_GUARD_MM = 16.0;
  const NEUTRAL_RATIO = 0.55;

  const RAIL_DECISION_MM = 2.6;
  const RAIL_DIR_RATIO = 1.35;
  const SWEEP_FULL_MM = 72.0;
  const TIMELINE_STEP_MM = 6.5;

  const GLIDER_DECISION_MM = 3.5;
  const GLIDER_DIR_RATIO = 1.5;
  const GLIDER_CANCEL_UP_MM = 22.0;

  const LIFT_COOLDOWN_MS = 450;
  const ANCHOR_CONFIRM_MS = 35;

  const REDUCED_MOTION = () =>
    window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches;

  /* --------------------------------------------------------------------------
     1. Exact G2 Continuous Squircle Generator (smoothing = 0.6)
     -------------------------------------------------------------------------- */
  function fmt(n) {
    return n.toFixed(2);
  }

  function buildG2SquirclePath(width, height, radius, smoothing = 0.6, inset = 0) {
    const x0 = inset;
    const y0 = inset;
    const w = Math.max(0, width - inset * 2);
    const h = Math.max(0, height - inset * 2);
    if (w <= 0 || h <= 0) return "";

    const maxR = Math.min(w, h) / 2;
    const r = Math.max(0, Math.min(radius, maxR));
    if (r <= 0.01) {
      return `M ${fmt(x0)} ${fmt(y0)} H ${fmt(x0 + w)} V ${fmt(y0 + h)} H ${fmt(x0)} Z`;
    }

    const reqS = Math.max(0, Math.min(smoothing, 1));
    const clampedP = Math.min(r * (1 + reqS), maxR);
    const s = r > 0 ? Math.max(0, Math.min(clampedP / r - 1, reqS)) : 0;

    if (s <= 0.002) {
      return [
        `M ${fmt(x0 + r)} ${fmt(y0)}`,
        `H ${fmt(x0 + w - r)}`,
        `A ${fmt(r)} ${fmt(r)} 0 0 1 ${fmt(x0 + w)} ${fmt(y0 + r)}`,
        `V ${fmt(y0 + h - r)}`,
        `A ${fmt(r)} ${fmt(r)} 0 0 1 ${fmt(x0 + w - r)} ${fmt(y0 + h)}`,
        `H ${fmt(x0 + r)}`,
        `A ${fmt(r)} ${fmt(r)} 0 0 1 ${fmt(x0)} ${fmt(y0 + h - r)}`,
        `V ${fmt(y0 + r)}`,
        `A ${fmt(r)} ${fmt(r)} 0 0 1 ${fmt(x0 + r)} ${fmt(y0)}`,
        "Z",
      ].join(" ");
    }

    const p = r * (1 + s);
    const angleBeta = (Math.PI / 2) * (1 - s);
    const theta = (Math.PI / 2 - angleBeta) / 2;
    const sinT = Math.sin(theta);
    const cosT = Math.cos(theta);
    const tanHalfT = Math.tan(theta / 2);

    const b = r * tanHalfT;
    const edgeToI = Math.max(0, p - (r - b));
    const idealP1FromI = sinT > 1e-6 ? (1.5 * b * b) / (r * sinT) : 0;
    const p1FromI = Math.min(idealP1FromI, edgeToI);
    const d1 = edgeToI - p1FromI;
    const d2 = edgeToI;
    const ax = r * (1 - sinT);
    const ay = r * (1 - cosT);

    const rx = x0 + w;
    const by = y0 + h;

    return [
      `M ${fmt(x0 + p)} ${fmt(y0)}`,
      `L ${fmt(rx - p)} ${fmt(y0)}`,
      `C ${fmt(rx - p + d1)} ${fmt(y0)}, ${fmt(rx - p + d2)} ${fmt(y0)}, ${fmt(rx - ax)} ${fmt(y0 + ay)}`,
      `A ${fmt(r)} ${fmt(r)} 0 0 1 ${fmt(rx - ay)} ${fmt(y0 + ax)}`,
      `C ${fmt(rx)} ${fmt(y0 + p - d2)}, ${fmt(rx)} ${fmt(y0 + p - d1)}, ${fmt(rx)} ${fmt(y0 + p)}`,
      `L ${fmt(rx)} ${fmt(by - p)}`,
      `C ${fmt(rx)} ${fmt(by - p + d1)}, ${fmt(rx)} ${fmt(by - p + d2)}, ${fmt(rx - ay)} ${fmt(by - ax)}`,
      `A ${fmt(r)} ${fmt(r)} 0 0 1 ${fmt(rx - ax)} ${fmt(by - ay)}`,
      `C ${fmt(rx - p + d2)} ${fmt(by)}, ${fmt(rx - p + d1)} ${fmt(by)}, ${fmt(rx - p)} ${fmt(by)}`,
      `L ${fmt(x0 + p)} ${fmt(by)}`,
      `C ${fmt(x0 + p - d1)} ${fmt(by)}, ${fmt(x0 + p - d2)} ${fmt(by)}, ${fmt(x0 + ax)} ${fmt(by - ay)}`,
      `A ${fmt(r)} ${fmt(r)} 0 0 1 ${fmt(x0 + ay)} ${fmt(by - ax)}`,
      `C ${fmt(x0)} ${fmt(by - p + d2)}, ${fmt(x0)} ${fmt(by - p + d1)}, ${fmt(x0)} ${fmt(by - p)}`,
      `L ${fmt(x0)} ${fmt(y0 + p)}`,
      `C ${fmt(x0)} ${fmt(y0 + p - d1)}, ${fmt(x0)} ${fmt(y0 + p - d2)}, ${fmt(x0 + ay)} ${fmt(y0 + ax)}`,
      `A ${fmt(r)} ${fmt(r)} 0 0 1 ${fmt(x0 + ax)} ${fmt(y0 + ay)}`,
      `C ${fmt(x0 + p - d2)} ${fmt(y0)}, ${fmt(x0 + p - d1)} ${fmt(y0)}, ${fmt(x0 + p)} ${fmt(y0)}`,
      "Z",
    ].join(" ");
  }

  function initG2Surfaces() {
    const surfaces = document.querySelectorAll(".g2-surface");
    const svgNS = "http://www.w3.org/2000/svg";

    const update = (el) => {
      const rect = el.getBoundingClientRect();
      const w = Math.round(rect.width);
      const h = Math.round(rect.height);
      if (w < 4 || h < 4) return;
      const radius = Number(el.dataset.g2Radius || 24);
      const clipD = buildG2SquirclePath(w, h, radius, 0.6, 0);
      const rimD = buildG2SquirclePath(w, h, Math.max(0, radius - 0.5), 0.6, 0.5);
      el.style.clipPath = `path("${clipD}")`;
      el.style.webkitClipPath = `path("${clipD}")`;

      let svg = el.querySelector(":scope > .g2-rim-svg");
      if (!svg) {
        svg = document.createElementNS(svgNS, "svg");
        svg.classList.add("g2-rim-svg");
        svg.setAttribute("aria-hidden", "true");
        const path = document.createElementNS(svgNS, "path");
        path.setAttribute("fill", "none");
        path.setAttribute("stroke", "var(--rim-hairline)");
        path.setAttribute("stroke-width", "1");
        svg.appendChild(path);
        el.appendChild(svg);
      }
      svg.setAttribute("viewBox", `0 0 ${w} ${h}`);
      svg.firstElementChild.setAttribute("d", rimD);
    };

    if ("ResizeObserver" in window) {
      const ro = new ResizeObserver((entries) => {
        for (const entry of entries) update(entry.target);
      });
      surfaces.forEach((el) => {
        update(el);
        ro.observe(el);
      });
    } else {
      surfaces.forEach(update);
      window.addEventListener("resize", () => surfaces.forEach(update));
    }

    // Re-sync G2 rims when <details> accordions toggle height
    document.querySelectorAll("details.g2-surface").forEach((det) => {
      det.addEventListener("toggle", () => {
        requestAnimationFrame(() => update(det));
        setTimeout(() => update(det), 280);
      });
    });
  }

  /* --------------------------------------------------------------------------
     2. 5-Theme System (OLED, Dark, Dusk, Light, System)
     -------------------------------------------------------------------------- */
  const THEMES = [
    {
      id: "oled",
      label: "OLED",
      icon: `<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m12 3-1.9 5.8a2 2 0 0 1-1.3 1.3L3 12l5.8 1.9a2 2 0 0 1 1.3 1.3L12 21l1.9-5.8a2 2 0 0 1 1.3-1.3L21 12l-5.8-1.9a2 2 0 0 1-1.3-1.3Z"/></svg>`,
    },
    {
      id: "dark",
      label: "Dark",
      icon: `<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3a6 6 0 0 0 9 9 9 9 0 1 1-9-9Z"/></svg>`,
    },
    {
      id: "dusk",
      label: "Dusk",
      icon: `<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 10V2"/><path d="m4.93 10.93 1.41 1.41"/><path d="M2 18h2"/><path d="M20 18h2"/><path d="m19.07 10.93-1.41 1.41"/><path d="M22 22H2"/><path d="M16 18a4 4 0 0 0-8 0"/></svg>`,
    },
    {
      id: "light",
      label: "Light",
      icon: `<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2m-7.07-17.07 1.41 1.41m11.32 11.32 1.41 1.41M2 12h2m16 0h2m-17.07 7.07 1.41-1.41m11.32-11.32 1.41-1.41"/></svg>`,
    },
    {
      id: "system",
      label: "System",
      icon: `<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect width="20" height="14" x="2" y="3" rx="2"/><line x1="8" x2="16" y1="21" y2="21"/><line x1="12" x2="12" y1="17" y2="21"/></svg>`,
    },
  ];

  const metaScheme = document.querySelector('meta[name="color-scheme"]');
  const themeBtn = document.getElementById("theme-cycle-btn");
  const themeIconEl = document.getElementById("theme-icon");
  const themeLabelEl = document.getElementById("theme-label");
  const systemMQ = window.matchMedia("(prefers-color-scheme: light)");

  function getResolvedTheme(pref) {
    if (pref === "system") return systemMQ.matches ? "light" : "oled";
    return pref;
  }

  function applyTheme(pref, persist = true) {
    const valid = THEMES.find((t) => t.id === pref) || THEMES[0];
    const resolved = getResolvedTheme(valid.id);
    document.documentElement.dataset.themePref = valid.id;
    document.documentElement.dataset.theme = resolved;
    if (metaScheme) {
      metaScheme.content = valid.id === "system" ? "light dark" : resolved === "light" ? "light" : "dark";
    }
    if (persist) {
      try {
        localStorage.setItem("glide-site-theme", valid.id);
      } catch (e) {}
    }
    if (themeIconEl) themeIconEl.innerHTML = valid.icon;
    if (themeLabelEl) themeLabelEl.textContent = valid.label;
    if (themeBtn) {
      themeBtn.setAttribute("aria-label", `Theme: ${valid.label}. Click to cycle theme.`);
    }
    drawPad();
  }

  applyTheme(document.documentElement.dataset.themePref || "oled", false);

  if (themeBtn) {
    themeBtn.addEventListener("click", () => {
      const curr = document.documentElement.dataset.themePref || "oled";
      const idx = THEMES.findIndex((t) => t.id === curr);
      const next = THEMES[(idx + 1) % THEMES.length];
      applyTheme(next.id, true);
      audio.playToggle(true);
    });
  }

  systemMQ.addEventListener("change", () => {
    if (document.documentElement.dataset.themePref === "system") {
      applyTheme("system", false);
    }
  });

  window.addEventListener("storage", (e) => {
    if (e.key === "glide-site-theme" && e.newValue) {
      applyTheme(e.newValue, false);
    }
  });

  /* --------------------------------------------------------------------------
     3. Procedural WebAudio Tactile Engine (Droplet / Wood / Glass)
     -------------------------------------------------------------------------- */
  class TactileAudio {
    constructor() {
      this.ctx = null;
      this.noiseBuf = null;
      this.profile = "OFF";
    }

    ensure() {
      if (!this.ctx) {
        const Ctor = window.AudioContext || window.webkitAudioContext;
        if (!Ctor) return null;
        this.ctx = new Ctor();
      }
      if (this.ctx.state === "suspended") this.ctx.resume().catch(() => {});
      return this.ctx;
    }

    noise(ctx) {
      if (!this.noiseBuf || this.noiseBuf.sampleRate !== ctx.sampleRate) {
        const len = Math.max(1, Math.floor(ctx.sampleRate * 0.012));
        const buf = ctx.createBuffer(1, len, ctx.sampleRate);
        const ch = buf.getChannelData(0);
        for (let i = 0; i < len; i++) {
          ch[i] = (Math.random() * 2 - 1) * 0.5 * (1 - Math.cos((2 * Math.PI * i) / (len - 1)));
        }
        this.noiseBuf = buf;
      }
      return this.noiseBuf;
    }

    cosineEnv(gain, t0, atk, dec, peak) {
      gain.gain.setValueAtTime(0.0001, t0);
      for (let i = 1; i <= 6; i++) {
        const p = i / 6;
        gain.gain.linearRampToValueAtTime(
          Math.max(0.0001, peak * 0.5 * (1 - Math.cos(Math.PI * p))),
          t0 + atk * p
        );
      }
      gain.gain.exponentialRampToValueAtTime(0.0001, t0 + atk + dec);
    }

    lowpass(ctx, freq) {
      const lp = ctx.createBiquadFilter();
      lp.type = "lowpass";
      lp.frequency.setValueAtTime(freq, ctx.currentTime);
      lp.Q.setValueAtTime(0.707, ctx.currentTime);
      lp.connect(ctx.destination);
      return lp;
    }

    playTick(valueNorm = 0.5, override) {
      const prof = override || this.profile;
      if (prof === "OFF") return;
      const ctx = this.ensure();
      if (!ctx) return;
      const v = Math.max(0, Math.min(1, valueNorm));
      const t0 = ctx.currentTime;

      if (prof === "DROPLET") {
        const lp = this.lowpass(ctx, 2200);
        const osc = ctx.createOscillator();
        const g = ctx.createGain();
        osc.type = "sine";
        osc.frequency.setValueAtTime(380 + v * 120, t0);
        osc.frequency.exponentialRampToValueAtTime(Math.min(920, 740 + v * 160), t0 + 0.042);
        this.cosineEnv(g, t0, 0.003, 0.055, 0.14);
        osc.connect(g);
        g.connect(lp);
        osc.start(t0);
        osc.stop(t0 + 0.07);
      } else if (prof === "WOOD") {
        const lp = this.lowpass(ctx, 1800);
        const f = 390 + v * 190;
        const n = ctx.createBufferSource();
        n.buffer = this.noise(ctx);
        const bp = ctx.createBiquadFilter();
        bp.type = "bandpass";
        bp.frequency.setValueAtTime(1150, t0);
        bp.Q.setValueAtTime(2.3, t0);
        const ng = ctx.createGain();
        ng.gain.setValueAtTime(0.11, t0);
        ng.gain.exponentialRampToValueAtTime(0.0001, t0 + 0.008);
        n.connect(bp);
        bp.connect(ng);
        ng.connect(lp);
        n.start(t0);
        n.stop(t0 + 0.01);

        const o1 = ctx.createOscillator();
        const g1 = ctx.createGain();
        o1.type = "sine";
        o1.frequency.setValueAtTime(f, t0);
        this.cosineEnv(g1, t0, 0.002, 0.045, 0.18);
        o1.connect(g1);
        g1.connect(lp);
        o1.start(t0);
        o1.stop(t0 + 0.055);

        const o2 = ctx.createOscillator();
        const g2 = ctx.createGain();
        o2.type = "sine";
        o2.frequency.setValueAtTime(f * 2.76, t0);
        this.cosineEnv(g2, t0, 0.002, 0.032, 0.04);
        o2.connect(g2);
        g2.connect(lp);
        o2.start(t0);
        o2.stop(t0 + 0.042);
      } else if (prof === "GLASS") {
        const lp = this.lowpass(ctx, 2900);
        const f = 440 + v * 220;
        [
          [1.0, 1.0, 0.13],
          [2.42, 0.28, 0.105],
          [3.85, 0.1, 0.08],
        ].forEach(([ratio, w, dec]) => {
          const o = ctx.createOscillator();
          const g = ctx.createGain();
          o.type = "sine";
          o.frequency.setValueAtTime(f * ratio, t0);
          this.cosineEnv(g, t0, 0.003, dec, 0.12 * w);
          o.connect(g);
          g.connect(lp);
          o.start(t0);
          o.stop(t0 + dec + 0.02);
        });
      }
    }

    playToggle(isOn) {
      if (this.profile === "OFF") return;
      const ctx = this.ensure();
      if (!ctx) return;
      const t0 = ctx.currentTime;
      const lp = this.lowpass(ctx, 2200);
      const o = ctx.createOscillator();
      const g = ctx.createGain();
      o.type = "sine";
      o.frequency.setValueAtTime(isOn ? 340 : 520, t0);
      o.frequency.exponentialRampToValueAtTime(isOn ? 560 : 310, t0 + 0.068);
      this.cosineEnv(g, t0, 0.004, 0.085, 0.13);
      o.connect(g);
      g.connect(lp);
      o.start(t0);
      o.stop(t0 + 0.1);
    }

    preview(profile) {
      this.profile = profile;
      if (profile === "OFF") return;
      this.playTick(0.45, profile);
      setTimeout(() => {
        if (this.profile === profile) this.playTick(0.72, profile);
      }, 95);
    }
  }

  const audio = new TactileAudio();

  /* --------------------------------------------------------------------------
     4. Simulated Trackpad Sandbox + Paired Mini Screen
     -------------------------------------------------------------------------- */
  const APPS = [
    {
      name: "Browser",
      title: "Browser — Glide Showcase",
      icon: `<svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><path d="M3.6 9h16.8M3.6 15h16.8M12 3a14 14 0 0 0 0 18M12 3a14 14 0 0 1 0 18"/></svg>`,
    },
    {
      name: "Editor",
      title: "Editor — crates/engine/src/anchor.rs",
      icon: `<svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="16 18 22 12 16 6"/><polyline points="8 6 2 12 8 18"/></svg>`,
    },
    {
      name: "Terminal",
      title: "Terminal — cargo test --workspace",
      icon: `<svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="4 17 10 11 4 5"/><line x1="12" x2="20" y1="19" y2="19"/></svg>`,
    },
    {
      name: "Notes",
      title: "Notes — Phase 4 Launch Checklist",
      icon: `<svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8Z"/><path d="M14 2v6h6M8 13h8M8 17h5"/></svg>`,
    },
    {
      name: "Music",
      title: "Music — Studio Acoustics",
      icon: `<svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M9 18V5l12-2v13"/><circle cx="6" cy="18" r="3"/><circle cx="18" cy="16" r="3"/></svg>`,
    },
    {
      name: "Files",
      title: "Files — ~/Projects/glide",
      icon: `<svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2Z"/></svg>`,
    },
  ];

  const ICONS = {
    brightness: `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2m-7.07-17.07 1.41 1.41m11.32 11.32 1.41 1.41M2 12h2m16 0h2m-17.07 7.07 1.41-1.41m11.32-11.32 1.41-1.41"/></svg>`,
    volume: `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"/><path d="M15.54 8.46a5 5 0 0 1 0 7.07"/><path d="M19.07 4.93a10 10 0 0 1 0 14.14"/></svg>`,
    timeline: `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"><polygon points="13 19 22 12 13 5 13 19"/><polygon points="2 19 11 12 2 5 2 19"/></svg>`,
    anchor: `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="8"/><circle cx="12" cy="12" r="2"/></svg>`,
  };

  const canvas = document.getElementById("glide-pad-canvas");
  const ctx = canvas.getContext("2d");

  const telePos = document.getElementById("tele-pos");
  const teleZone = document.getElementById("tele-zone");
  const teleHz = document.getElementById("tele-hz");
  const teleState = document.getElementById("tele-state");
  const cooldownChip = document.getElementById("cooldown-chip");
  const simStatusText = document.getElementById("sim-status-text");

  const miniDisplay = document.getElementById("mini-display");
  const brightnessDimmer = document.getElementById("brightness-dimmer");
  const miniBrightnessVal = document.getElementById("mini-brightness-val");
  const miniVolumeVal = document.getElementById("mini-volume-val");
  const mockMenuApp = document.getElementById("mock-menu-app");
  const mockWinTitle = document.getElementById("mock-win-title");
  const activeAppLabel = document.getElementById("active-app-label");
  const mockVideoTime = document.getElementById("mock-video-time");
  const mockProgressFill = document.getElementById("mock-progress-fill");
  const mockCursor = document.getElementById("mock-cursor");
  const cursorRipple = document.getElementById("cursor-ripple");

  const floatingHud = document.getElementById("floating-hud");
  const hudIconWrap = document.getElementById("hud-icon-wrap");
  const hudTitle = document.getElementById("hud-title");
  const hudFill = document.getElementById("hud-fill");
  const hudValue = document.getElementById("hud-value");

  const floatingGlider = document.getElementById("floating-glider");
  const gliderBadge = document.getElementById("glider-badge");
  const gliderItems = document.getElementById("glider-items");

  const sim = {
    showZones: true,
    anchorMode: "ContinuousInset",
    brightness: 0.78,
    volume: 0.62,
    timelineSec: 90, // out of 240s (04:00)
    activeAppIdx: 0,
    cursorX: 0.5,
    cursorY: 0.5,
    lastLiftMs: 0,
    dragging: false,
    pointerId: null,
    originX: 0,
    originY: 0,
    lastX: 0,
    lastY: 0,
    downMs: 0,
    startZone: "Idle",
    // Mode: 'idle' | 'rail-armed' | 'rail-active' | 'glider-armed' | 'glider-active' | 'anchor-pending' | 'relative'
    mode: "idle",
    activeRail: null,
    railBaseVal: 0,
    railLastTickStep: 0,
    timelineAccumMm: 0,
    timelineSteps: 0,
    gliderIdx: 0,
    gliderCancel: false,
    confirmTimer: null,
    hudTimer: null,
    lastFrameMs: 0,
    hzEma: 0,
    trail: [],
    padRipples: [],
  };

  function buildGliderItems() {
    gliderItems.innerHTML = APPS.map((app, idx) => {
      const cls = [
        "glider-tile",
        idx === sim.gliderIdx && !sim.gliderCancel ? "is-selected" : "",
        sim.gliderCancel ? "is-dimmed" : "",
      ]
        .filter(Boolean)
        .join(" ");
      const dot = idx === sim.activeAppIdx ? `<span class="glider-active-dot" aria-hidden="true"></span>` : "";
      return `<div class="${cls}" data-app-idx="${idx}">${app.icon}${dot}</div>`;
    }).join("");

    if (sim.gliderCancel) {
      gliderBadge.textContent = "Release to cancel";
      gliderBadge.classList.add("is-cancel");
    } else {
      gliderBadge.textContent = APPS[sim.gliderIdx].name;
      gliderBadge.classList.remove("is-cancel");
    }
  }

  buildGliderItems();

  function classifyMm(x, y) {
    if (x <= LEFT_RAIL_MM) return "LeftRail";
    if (x >= PAD_W_MM - RIGHT_RAIL_MM) return "RightRail";
    if (y <= TOP_RAIL_MM) return "TopRail";
    if (y >= PAD_H_MM - BOTTOM_SAFE_MM) {
      if (x >= CORNER_GUARD_MM && x <= PAD_W_MM - CORNER_GUARD_MM) return "BottomGlider";
      return "BottomSafe";
    }
    const iw = PAD_W_MM - LEFT_RAIL_MM - RIGHT_RAIL_MM;
    const ih = PAD_H_MM - TOP_RAIL_MM - BOTTOM_SAFE_MM;
    const nw = iw * NEUTRAL_RATIO;
    const nh = ih * NEUTRAL_RATIO;
    const cx = LEFT_RAIL_MM + iw / 2;
    const cy = TOP_RAIL_MM + ih / 2;
    if (Math.abs(x - cx) <= nw / 2 && Math.abs(y - cy) <= nh / 2) return "NeutralCenter";
    if (x < cx && y < cy) return "AnchorTopLeft";
    if (x >= cx && y < cy) return "AnchorTopRight";
    if (x < cx && y >= cy) return "AnchorBottomLeft";
    return "AnchorBottomRight";
  }

  const ZONE_LABELS = {
    Idle: "Idle",
    LeftRail: "Brightness rail",
    RightRail: "Volume rail",
    TopRail: "Timeline rail",
    BottomSafe: "Palm safe",
    BottomGlider: "App glider",
    AnchorTopLeft: "Anchor top-left",
    AnchorTopRight: "Anchor top-right",
    AnchorBottomLeft: "Anchor bottom-left",
    AnchorBottomRight: "Anchor bottom-right",
    NeutralCenter: "Neutral center",
  };

  function isAnchorZone(z) {
    return (
      z === "AnchorTopLeft" ||
      z === "AnchorTopRight" ||
      z === "AnchorBottomLeft" ||
      z === "AnchorBottomRight"
    );
  }

  function formatTime(sec) {
    const s = Math.max(0, Math.min(240, Math.round(sec)));
    const m = Math.floor(s / 60);
    const r = s % 60;
    return `${String(m).padStart(2, "0")}:${String(r).padStart(2, "0")}`;
  }

  function syncScreenState() {
    const pctB = Math.round(sim.brightness * 100);
    const pctV = Math.round(sim.volume * 100);
    miniBrightnessVal.textContent = `${pctB}%`;
    miniVolumeVal.textContent = `${pctV}%`;
    // Simulate display dimming subtly (max 0.62 black overlay so UI remains legible)
    brightnessDimmer.style.opacity = ((1 - sim.brightness) * 0.62).toFixed(3);
    mockVideoTime.textContent = `${formatTime(sim.timelineSec)} / 04:00`;
    mockProgressFill.style.width = `${(sim.timelineSec / 240) * 100}%`;

    const app = APPS[sim.activeAppIdx];
    mockMenuApp.textContent = app.name;
    mockWinTitle.textContent = app.title;
    activeAppLabel.textContent = `Focused: ${app.name}`;

    mockCursor.style.left = `${(sim.cursorX * 100).toFixed(2)}%`;
    mockCursor.style.top = `${(sim.cursorY * 100).toFixed(2)}%`;
  }

  syncScreenState();

  function showHud(kind, title, valueNorm, labelText, holdMs = 760) {
    clearTimeout(sim.hudTimer);
    hudIconWrap.className = "hud-icon-wrap";
    hudFill.className = "hud-fill";
    if (kind === "volume") {
      hudIconWrap.classList.add("is-volume");
      hudFill.classList.add("is-volume");
      hudIconWrap.innerHTML = ICONS.volume;
    } else if (kind === "timeline") {
      hudIconWrap.classList.add("is-timeline");
      hudFill.classList.add("is-timeline");
      hudIconWrap.innerHTML = ICONS.timeline;
    } else if (kind === "anchor") {
      hudIconWrap.classList.add("is-anchor");
      hudFill.classList.add("is-anchor");
      hudIconWrap.innerHTML = ICONS.anchor;
    } else {
      hudIconWrap.innerHTML = ICONS.brightness;
    }
    hudTitle.textContent = title;
    hudValue.textContent = labelText;
    hudFill.style.width = `${Math.round(Math.max(0, Math.min(1, valueNorm)) * 100)}%`;
    floatingHud.classList.add("is-visible");
    if (holdMs > 0) {
      sim.hudTimer = setTimeout(() => {
        floatingHud.classList.remove("is-visible");
      }, holdMs);
    }
  }

  function triggerScreenRipple() {
    cursorRipple.style.left = `${(sim.cursorX * 100).toFixed(2)}%`;
    cursorRipple.style.top = `${(sim.cursorY * 100).toFixed(2)}%`;
    cursorRipple.classList.remove("is-animating");
    void cursorRipple.offsetWidth;
    cursorRipple.classList.add("is-animating");
  }

  function updateAnchorCooldownUI() {
    if (sim.mode === "rail-active" || sim.mode === "glider-active") {
      cooldownChip.textContent = "Cursor frozen";
      cooldownChip.className = "cooldown-chip tabular is-locked";
      return;
    }
    const elapsed = performance.now() - sim.lastLiftMs;
    if (sim.lastLiftMs > 0 && elapsed < LIFT_COOLDOWN_MS) {
      const rem = Math.max(0, Math.ceil(LIFT_COOLDOWN_MS - elapsed));
      cooldownChip.textContent = `Relative · ${rem} ms`;
      cooldownChip.className = "cooldown-chip tabular is-relative";
      simStatusText.textContent = "Relative window";
    } else {
      cooldownChip.textContent = "Anchor ready";
      cooldownChip.className = "cooldown-chip tabular";
      if (!sim.dragging) simStatusText.textContent = "Ready · Anchor armed";
    }
  }

  function fireAnchorWarp(xMm, yMm, zone) {
    let tx;
    let ty;
    if (sim.anchorMode === "QuadrantSnap") {
      tx = zone.includes("Left") ? 0.14 : 0.86;
      ty = zone.includes("Top") ? 0.16 : 0.84;
    } else {
      const nx = (xMm - LEFT_RAIL_MM) / (PAD_W_MM - LEFT_RAIL_MM - RIGHT_RAIL_MM);
      const ny = (yMm - TOP_RAIL_MM) / (PAD_H_MM - TOP_RAIL_MM - BOTTOM_SAFE_MM);
      tx = Math.max(0.06, Math.min(0.94, nx));
      ty = Math.max(0.08, Math.min(0.92, ny));
    }
    sim.cursorX = tx;
    sim.cursorY = ty;
    sim.mode = "relative";
    sim.padRipples.push({ xMm, yMm, start: performance.now() });
    syncScreenState();
    triggerScreenRipple();
    audio.playTick(0.62);

    const short =
      zone === "AnchorTopLeft"
        ? "Top left"
        : zone === "AnchorTopRight"
          ? "Top right"
          : zone === "AnchorBottomLeft"
            ? "Bottom left"
            : "Bottom right";
    teleState.textContent = "Warped -> Glide";
    simStatusText.textContent = `${short} -> Glide`;
    showHud("anchor", short, tx, "Glide", 620);
  }

  function pointerToMm(e) {
    const rect = canvas.getBoundingClientRect();
    const xNorm = Math.max(0, Math.min(1, (e.clientX - rect.left) / rect.width));
    const yNorm = Math.max(0, Math.min(1, (e.clientY - rect.top) / rect.height));
    return { xMm: xNorm * PAD_W_MM, yMm: yNorm * PAD_H_MM, xNorm, yNorm };
  }

  canvas.addEventListener("pointerdown", (e) => {
    canvas.setPointerCapture(e.pointerId);
    audio.ensure();
    const { xMm, yMm } = pointerToMm(e);
    const now = performance.now();
    const zone = classifyMm(xMm, yMm);

    sim.dragging = true;
    sim.pointerId = e.pointerId;
    sim.originX = xMm;
    sim.originY = yMm;
    sim.lastX = xMm;
    sim.lastY = yMm;
    sim.downMs = now;
    sim.lastFrameMs = now;
    sim.startZone = zone;
    sim.trail = [{ xMm, yMm, t: now }];
    clearTimeout(sim.confirmTimer);

    telePos.textContent = `${xMm.toFixed(1)}, ${yMm.toFixed(1)} mm`;
    teleZone.textContent = ZONE_LABELS[zone];

    if (zone === "LeftRail" || zone === "RightRail" || zone === "TopRail") {
      sim.mode = "rail-armed";
      sim.activeRail = zone === "LeftRail" ? "brightness" : zone === "RightRail" ? "volume" : "timeline";
      sim.railBaseVal = sim.activeRail === "brightness" ? sim.brightness : sim.volume;
      sim.railLastTickStep = Math.round(sim.railBaseVal * 20);
      sim.timelineAccumMm = 0;
      sim.timelineSteps = 0;
      teleState.textContent = "Rail armed";
      simStatusText.textContent = `${ZONE_LABELS[zone]} armed`;
    } else if (zone === "BottomGlider") {
      sim.mode = "glider-armed";
      sim.gliderCancel = false;
      sim.gliderIdx = sim.activeAppIdx;
      teleState.textContent = "Glider armed";
      simStatusText.textContent = "Slide sideways for apps";
    } else if (isAnchorZone(zone) && now - sim.lastLiftMs >= LIFT_COOLDOWN_MS) {
      sim.mode = "anchor-pending";
      teleState.textContent = "Confirming...";
      sim.confirmTimer = setTimeout(() => {
        if (sim.dragging && sim.mode === "anchor-pending") {
          fireAnchorWarp(sim.originX, sim.originY, sim.startZone);
        }
      }, ANCHOR_CONFIRM_MS);
    } else {
      sim.mode = "relative";
      teleState.textContent = "Relative";
      simStatusText.textContent = "Relative gliding";
    }

    updateAnchorCooldownUI();
    drawPad();
  });

  canvas.addEventListener("pointermove", (e) => {
    if (!sim.dragging || e.pointerId !== sim.pointerId) return;
    const { xMm, yMm } = pointerToMm(e);
    const now = performance.now();
    const dt = now - sim.lastFrameMs;
    if (dt > 1 && dt < 250) {
      const instHz = Math.min(240, 1000 / dt);
      sim.hzEma = sim.hzEma ? sim.hzEma * 0.8 + instHz * 0.2 : instHz;
    }
    sim.lastFrameMs = now;

    const dx = xMm - sim.originX;
    const dy = yMm - sim.originY;
    const dist = Math.hypot(dx, dy);
    const stepDx = xMm - sim.lastX;
    const stepDy = yMm - sim.lastY;
    sim.lastX = xMm;
    sim.lastY = yMm;

    sim.trail.push({ xMm, yMm, t: now });
    if (sim.trail.length > 26) sim.trail.shift();

    const zone = classifyMm(xMm, yMm);
    telePos.textContent = `${xMm.toFixed(1)}, ${yMm.toFixed(1)} mm`;
    teleZone.textContent = ZONE_LABELS[zone];
    teleHz.textContent = `${Math.round(sim.hzEma || 60)} Hz`;

    if (sim.mode === "rail-armed") {
      if (dist >= RAIL_DECISION_MM) {
        const vertical = sim.activeRail === "brightness" || sim.activeRail === "volume";
        const ok = vertical
          ? Math.abs(dy) >= Math.abs(dx) * RAIL_DIR_RATIO
          : Math.abs(dx) >= Math.abs(dy) * RAIL_DIR_RATIO;
        if (ok) {
          sim.mode = "rail-active";
          teleState.textContent = "Rail locked";
          simStatusText.textContent = `Locked · ${sim.activeRail}`;
          audio.playTick(sim.railBaseVal);
        } else {
          sim.mode = "relative";
          teleState.textContent = "Disarmed -> Glide";
          simStatusText.textContent = "Inward swipe · Relative";
        }
      }
    } else if (sim.mode === "rail-active") {
      if (sim.activeRail === "brightness") {
        // Moving UP (dy < 0) increases brightness
        const next = Math.max(0.15, Math.min(1, sim.railBaseVal - dy / SWEEP_FULL_MM));
        sim.brightness = next;
        const step = Math.round(next * 20);
        if (step !== sim.railLastTickStep) {
          sim.railLastTickStep = step;
          audio.playTick(next);
        }
        syncScreenState();
        showHud("brightness", "Brightness", next, `${Math.round(next * 100)}%`, 0);
      } else if (sim.activeRail === "volume") {
        const next = Math.max(0, Math.min(1, sim.railBaseVal - dy / SWEEP_FULL_MM));
        sim.volume = next;
        const step = Math.round(next * 20);
        if (step !== sim.railLastTickStep) {
          sim.railLastTickStep = step;
          audio.playTick(next);
        }
        syncScreenState();
        showHud("volume", "Volume", next, next <= 0.01 ? "Muted" : `${Math.round(next * 100)}%`, 0);
      } else if (sim.activeRail === "timeline") {
        sim.timelineAccumMm += stepDx;
        while (sim.timelineAccumMm >= TIMELINE_STEP_MM) {
          sim.timelineAccumMm -= TIMELINE_STEP_MM;
          sim.timelineSteps += 1;
          sim.timelineSec = Math.min(240, sim.timelineSec + 5);
          audio.playTick(sim.timelineSec / 240);
        }
        while (sim.timelineAccumMm <= -TIMELINE_STEP_MM) {
          sim.timelineAccumMm += TIMELINE_STEP_MM;
          sim.timelineSteps -= 1;
          sim.timelineSec = Math.max(0, sim.timelineSec - 5);
          audio.playTick(sim.timelineSec / 240);
        }
        const deltaSec = sim.timelineSteps * 5;
        const sign = deltaSec > 0 ? `+${deltaSec}s` : `${deltaSec}s`;
        syncScreenState();
        showHud("timeline", "Timeline", sim.timelineSec / 240, deltaSec === 0 ? "0s" : sign, 0);
      }
    } else if (sim.mode === "glider-armed") {
      if (dist >= GLIDER_DECISION_MM) {
        if (Math.abs(dx) >= Math.abs(dy) * GLIDER_DIR_RATIO) {
          sim.mode = "glider-active";
          teleState.textContent = "App glider";
          simStatusText.textContent = "Release to switch app";
          floatingHud.classList.remove("is-visible");
          floatingGlider.classList.add("is-visible");
          audio.playTick(0.5);
          buildGliderItems();
        } else {
          sim.mode = "relative";
          teleState.textContent = "Disarmed -> Glide";
          simStatusText.textContent = "Upward swipe · Relative";
        }
      }
    } else if (sim.mode === "glider-active") {
      const cancelNow = sim.originY - yMm >= GLIDER_CANCEL_UP_MM;
      const span = PAD_W_MM - CORNER_GUARD_MM * 2;
      const pNorm = Math.max(0, Math.min(1, (xMm - CORNER_GUARD_MM) / span));
      const rawIdx = Math.min(APPS.length - 1, Math.floor(pNorm * APPS.length));
      // Hysteresis around item edges
      let nextIdx = sim.gliderIdx;
      if (rawIdx !== sim.gliderIdx) {
        const boundary = rawIdx > sim.gliderIdx ? rawIdx / APPS.length : (rawIdx + 1) / APPS.length;
        if (Math.abs(pNorm - boundary) >= 0.025) nextIdx = rawIdx;
      }
      if (nextIdx !== sim.gliderIdx || cancelNow !== sim.gliderCancel) {
        const changedItem = nextIdx !== sim.gliderIdx;
        sim.gliderIdx = nextIdx;
        sim.gliderCancel = cancelNow;
        if (changedItem && !cancelNow) {
          audio.playTick(0.32 + (nextIdx / (APPS.length - 1)) * 0.45);
        }
        simStatusText.textContent = cancelNow
          ? "Release to cancel"
          : `Switch -> ${APPS[sim.gliderIdx].name}`;
        buildGliderItems();
      }
    } else if (sim.mode === "anchor-pending") {
      if (dist >= 1.2) {
        clearTimeout(sim.confirmTimer);
        fireAnchorWarp(sim.originX, sim.originY, sim.startZone);
      }
    } else if (sim.mode === "relative") {
      sim.cursorX = Math.max(0.04, Math.min(0.96, sim.cursorX + (stepDx / PAD_W_MM) * 1.45));
      sim.cursorY = Math.max(0.06, Math.min(0.94, sim.cursorY + (stepDy / PAD_H_MM) * 1.45));
      syncScreenState();
    }

    updateAnchorCooldownUI();
  });

  function endPointer(e) {
    if (!sim.dragging || e.pointerId !== sim.pointerId) return;
    clearTimeout(sim.confirmTimer);

    if (sim.mode === "rail-active") {
      // Fade HUD smoothly after lift
      sim.hudTimer = setTimeout(() => {
        floatingHud.classList.remove("is-visible");
      }, 650);
    } else if (sim.mode === "glider-active") {
      floatingGlider.classList.remove("is-visible");
      if (!sim.gliderCancel) {
        sim.activeAppIdx = sim.gliderIdx;
        syncScreenState();
        audio.playToggle(true);
        simStatusText.textContent = `Switched to ${APPS[sim.activeAppIdx].name}`;
      } else {
        audio.playToggle(false);
        simStatusText.textContent = "App switch cancelled";
      }
      buildGliderItems();
    }

    sim.dragging = false;
    sim.pointerId = null;
    sim.mode = "idle";
    sim.activeRail = null;
    sim.lastLiftMs = performance.now();
    sim.hzEma = 0;
    teleHz.textContent = "0 Hz";
    teleState.textContent = "Relative";
    updateAnchorCooldownUI();
    drawPad();
  }

  canvas.addEventListener("pointerup", endPointer);
  canvas.addEventListener("pointercancel", endPointer);

  /* Pad Canvas Renderer (theme-aware, solid tonal fills) */
  function resizeCanvas() {
    const rect = canvas.getBoundingClientRect();
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    canvas.width = Math.max(1, Math.round(rect.width * dpr));
    canvas.height = Math.max(1, Math.round(rect.height * dpr));
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    drawPad();
  }

  function drawPad() {
    const rect = canvas.getBoundingClientRect();
    const w = rect.width;
    const h = rect.height;
    if (w < 10 || h < 10) return;

    const isLight = document.documentElement.dataset.theme === "light";
    const sx = w / PAD_W_MM;
    const sy = h / PAD_H_MM;
    const lx = LEFT_RAIL_MM * sx;
    const rx = (PAD_W_MM - RIGHT_RAIL_MM) * sx;
    const ty = TOP_RAIL_MM * sy;
    const by = (PAD_H_MM - BOTTOM_SAFE_MM) * sy;
    const glx = CORNER_GUARD_MM * sx;
    const grx = (PAD_W_MM - CORNER_GUARD_MM) * sx;

    ctx.clearRect(0, 0, w, h);

    // Solid base pad fill
    ctx.fillStyle = isLight ? "#FFFFFF" : "#171722";
    ctx.fillRect(0, 0, w, h);

    if (sim.showZones) {
      // Anchor quadrants fill
      ctx.fillStyle = isLight ? "#EEF0FD" : "#1D203C";
      ctx.fillRect(lx, ty, rx - lx, by - ty);

      // Quadrant dividers
      ctx.strokeStyle = isLight ? "rgba(67, 71, 199, 0.22)" : "rgba(180, 184, 255, 0.16)";
      ctx.lineWidth = 1;
      ctx.setLineDash([4, 5]);
      ctx.beginPath();
      ctx.moveTo((lx + rx) / 2, ty);
      ctx.lineTo((lx + rx) / 2, by);
      ctx.moveTo(lx, (ty + by) / 2);
      ctx.lineTo(rx, (ty + by) / 2);
      ctx.stroke();
      ctx.setLineDash([]);

      // Neutral 55% center
      const iw = rx - lx;
      const ih = by - ty;
      const nw = iw * NEUTRAL_RATIO;
      const nh = ih * NEUTRAL_RATIO;
      const nx = lx + (iw - nw) / 2;
      const ny = ty + (ih - nh) / 2;
      ctx.fillStyle = isLight ? "#FFFFFF" : "#151520";
      ctx.beginPath();
      ctx.roundRect(nx, ny, nw, nh, 14);
      ctx.fill();
      ctx.strokeStyle = isLight ? "rgba(67, 71, 199, 0.35)" : "rgba(180, 184, 255, 0.32)";
      ctx.setLineDash([5, 4]);
      ctx.stroke();
      ctx.setLineDash([]);

      // Left Brightness Rail
      const leftHot = sim.activeRail === "brightness" && sim.mode === "rail-active";
      ctx.fillStyle = leftHot
        ? isLight ? "#9BE3DD" : "#1C5A5F"
        : isLight ? "#D8F2EF" : "#13363A";
      ctx.fillRect(0, ty, lx, h - ty);

      // Right Volume Rail
      const rightHot = sim.activeRail === "volume" && sim.mode === "rail-active";
      ctx.fillStyle = rightHot
        ? isLight ? "#B5CFFE" : "#22458C"
        : isLight ? "#DCE8FD" : "#162A56";
      ctx.fillRect(rx, ty, w - rx, h - ty);

      // Top Timeline Rail
      const topHot = sim.activeRail === "timeline" && sim.mode === "rail-active";
      ctx.fillStyle = topHot
        ? isLight ? "#D8B4FA" : "#55297D"
        : isLight ? "#ECE0FA" : "#341B4C";
      ctx.fillRect(0, 0, w, ty);

      // Bottom Strip: Palm corner guards + Centered App Glider
      ctx.fillStyle = isLight ? "#E4E4EE" : "#20202C";
      ctx.fillRect(lx, by, glx - lx, h - by);
      ctx.fillRect(grx, by, rx - grx, h - by);

      const gliderHot = sim.mode === "glider-active";
      ctx.fillStyle = sim.gliderCancel && gliderHot
        ? isLight ? "#FFD6DE" : "#4E1A26"
        : gliderHot
          ? isLight ? "#F2D299" : "#6B4A1B"
          : isLight ? "#F6E7CB" : "#432F12";
      ctx.fillRect(glx, by, grx - glx, h - by);

      // Subtle rail hairline dividers
      ctx.lineWidth = 1.25;
      ctx.strokeStyle = isLight ? "rgba(14,111,104,0.45)" : "rgba(32,185,174,0.55)";
      ctx.beginPath();
      ctx.moveTo(lx, ty);
      ctx.lineTo(lx, h);
      ctx.stroke();

      ctx.strokeStyle = isLight ? "rgba(33,78,181,0.45)" : "rgba(74,128,255,0.55)";
      ctx.beginPath();
      ctx.moveTo(rx, ty);
      ctx.lineTo(rx, h);
      ctx.stroke();

      ctx.strokeStyle = isLight ? "rgba(107,44,168,0.45)" : "rgba(168,85,247,0.55)";
      ctx.beginPath();
      ctx.moveTo(0, ty);
      ctx.lineTo(w, ty);
      ctx.stroke();

      ctx.strokeStyle = isLight ? "rgba(135,85,12,0.45)" : "rgba(212,154,58,0.55)";
      ctx.beginPath();
      ctx.moveTo(lx, by);
      ctx.lineTo(rx, by);
      ctx.stroke();

      // Zone labels
      ctx.font = '600 10.5px "Plus Jakarta Sans", system-ui, sans-serif';
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";

      ctx.fillStyle = isLight ? "#6B2CA8" : "#DFB8FF";
      ctx.fillText("TIMELINE · 10 mm", w / 2, ty / 2);

      ctx.fillStyle = isLight ? "#87550C" : "#FCD997";
      ctx.fillText(
        sim.gliderCancel && gliderHot ? "CANCEL HOVER — RELEASE" : "APP GLIDER · 12 mm",
        w / 2,
        by + (h - by) / 2
      );

      ctx.fillStyle = isLight ? "#43466F" : "#A6AAD1";
      ctx.font = '600 11.5px "Plus Jakarta Sans", system-ui, sans-serif';
      ctx.fillText("Neutral Relative Center (55%)", w / 2, (ty + by) / 2);

      ctx.save();
      ctx.translate(lx / 2, (ty + h) / 2);
      ctx.rotate(-Math.PI / 2);
      ctx.font = '600 10px "Plus Jakarta Sans", system-ui, sans-serif';
      ctx.fillStyle = isLight ? "#0E6F68" : "#8DEAE2";
      ctx.fillText("BRIGHTNESS", 0, 0);
      ctx.restore();

      ctx.save();
      ctx.translate(rx + (w - rx) / 2, (ty + h) / 2);
      ctx.rotate(Math.PI / 2);
      ctx.font = '600 10px "Plus Jakarta Sans", system-ui, sans-serif';
      ctx.fillStyle = isLight ? "#214EB5" : "#AFC7FF";
      ctx.fillText("VOLUME", 0, 0);
      ctx.restore();

      // Anchor corner brackets
      ctx.strokeStyle = isLight ? "#4347C7" : "#B4B8FF";
      ctx.lineWidth = 2;
      ctx.lineCap = "round";
      const pad = 10;
      const arm = 12;
      ctx.beginPath();
      ctx.moveTo(lx + pad, ty + pad + arm);
      ctx.lineTo(lx + pad, ty + pad);
      ctx.lineTo(lx + pad + arm, ty + pad);
      ctx.moveTo(rx - pad, ty + pad + arm);
      ctx.lineTo(rx - pad, ty + pad);
      ctx.lineTo(rx - pad - arm, ty + pad);
      ctx.moveTo(lx + pad, by - pad - arm);
      ctx.lineTo(lx + pad, by - pad);
      ctx.lineTo(lx + pad + arm, by - pad);
      ctx.moveTo(rx - pad, by - pad - arm);
      ctx.lineTo(rx - pad, by - pad);
      ctx.lineTo(rx - pad - arm, by - pad);
      ctx.stroke();
    }

    // Expanding anchor warp ripples on the glass
    const now = performance.now();
    sim.padRipples = sim.padRipples.filter((r) => now - r.start < 500);
    for (const r of sim.padRipples) {
      const p = (now - r.start) / 500;
      ctx.beginPath();
      ctx.arc(r.xMm * sx, r.yMm * sy, 8 + p * 34, 0, Math.PI * 2);
      ctx.strokeStyle = isLight
        ? `rgba(67, 71, 199, ${(1 - p) * 0.85})`
        : `rgba(180, 184, 255, ${(1 - p) * 0.9})`;
      ctx.lineWidth = 2;
      ctx.stroke();
    }

    // Motion trail & live finger dot
    if (sim.trail.length > 1) {
      ctx.beginPath();
      ctx.moveTo(sim.trail[0].xMm * sx, sim.trail[0].yMm * sy);
      for (let i = 1; i < sim.trail.length; i++) {
        ctx.lineTo(sim.trail[i].xMm * sx, sim.trail[i].yMm * sy);
      }
      ctx.strokeStyle = isLight ? "rgba(67, 71, 199, 0.35)" : "rgba(180, 184, 255, 0.42)";
      ctx.lineWidth = 3;
      ctx.lineCap = "round";
      ctx.lineJoin = "round";
      ctx.stroke();
    }

    if (sim.dragging) {
      const cx = sim.lastX * sx;
      const cy = sim.lastY * sy;
      ctx.beginPath();
      ctx.arc(cx, cy, 13, 0, Math.PI * 2);
      ctx.fillStyle = sim.gliderCancel && sim.mode === "glider-active"
        ? "rgba(255, 92, 119, 0.30)"
        : isLight
          ? "rgba(67, 71, 199, 0.22)"
          : "rgba(180, 184, 255, 0.26)";
      ctx.fill();
      ctx.beginPath();
      ctx.arc(cx, cy, 6, 0, Math.PI * 2);
      ctx.fillStyle = isLight ? "#4347C7" : "#FFFFFF";
      ctx.fill();
    }
  }

  let rafId = 0;
  function tick() {
    const needAnim =
      sim.dragging ||
      sim.padRipples.length > 0 ||
      (sim.lastLiftMs > 0 && performance.now() - sim.lastLiftMs < LIFT_COOLDOWN_MS + 40);
    if (needAnim) {
      if (!REDUCED_MOTION() || sim.dragging) drawPad();
      updateAnchorCooldownUI();
    }
    rafId = requestAnimationFrame(tick);
  }
  rafId = requestAnimationFrame(tick);

  if ("ResizeObserver" in window) {
    new ResizeObserver(resizeCanvas).observe(canvas);
  }
  window.addEventListener("resize", resizeCanvas);
  resizeCanvas();

  /* Control Strip Listeners */
  document.querySelectorAll("[data-audio]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const prof = btn.dataset.audio;
      document.querySelectorAll("[data-audio]").forEach((b) => b.classList.toggle("is-selected", b === btn));
      audio.preview(prof);
    });
  });

  document.querySelectorAll("[data-anchor]").forEach((btn) => {
    btn.addEventListener("click", () => {
      sim.anchorMode = btn.dataset.anchor;
      document.querySelectorAll("[data-anchor]").forEach((b) => b.classList.toggle("is-selected", b === btn));
      audio.playToggle(true);
    });
  });

  const zoneToggle = document.getElementById("toggle-zones");
  if (zoneToggle) {
    zoneToggle.addEventListener("change", () => {
      sim.showZones = zoneToggle.checked;
      audio.playToggle(sim.showZones);
      drawPad();
    });
  }

  /* --------------------------------------------------------------------------
     5. Accessible OS Build Tabs & Copy Buttons
     -------------------------------------------------------------------------- */
  const tabs = Array.from(document.querySelectorAll(".os-tab"));
  const selectTab = (tab, focus = false) => {
    tabs.forEach((t) => {
      const active = t === tab;
      t.setAttribute("aria-selected", active ? "true" : "false");
      t.setAttribute("tabindex", active ? "0" : "-1");
      const panel = document.getElementById(t.dataset.panel);
      if (panel) panel.hidden = !active;
    });
    if (focus) tab.focus();
  };

  tabs.forEach((tab, idx) => {
    tab.addEventListener("click", () => selectTab(tab));
    tab.addEventListener("keydown", (e) => {
      if (e.key === "ArrowRight") selectTab(tabs[(idx + 1) % tabs.length], true);
      if (e.key === "ArrowLeft") selectTab(tabs[(idx - 1 + tabs.length) % tabs.length], true);
    });
  });

  document.querySelectorAll(".copy-btn").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const codeEl = document.getElementById(btn.dataset.copyTarget);
      if (!codeEl) return;
      try {
        await navigator.clipboard.writeText(codeEl.textContent);
        btn.textContent = "Copied";
        btn.classList.add("is-copied");
        setTimeout(() => {
          btn.textContent = "Copy";
          btn.classList.remove("is-copied");
        }, 1500);
      } catch (err) {
        btn.textContent = "Select text";
      }
    });
  });

  /* Boot G2 continuous squircles once fonts/layout settle */
  initG2Surfaces();
  if (document.fonts && document.fonts.ready) {
    document.fonts.ready.then(() => drawPad());
  }

  window.addEventListener("pagehide", () => cancelAnimationFrame(rafId));
})();
