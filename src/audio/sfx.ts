import type { AudioProfile } from "../types";

/**
 * Procedural Web Audio tactile synthesizer (zero external audio files).
 * Tuned to the 360–920 Hz warm sweet spot with raised-cosine attacks (2–6 ms),
 * exponential decay, and 2-pole Butterworth low-pass filters.
 */
class TactileAudioEngine {
  private ctx: AudioContext | null = null;
  private noiseBuffer: AudioBuffer | null = null;
  private profile: AudioProfile = "DROPLET";

  setProfile(profile: AudioProfile) {
    this.profile = profile;
  }

  getProfile(): AudioProfile {
    return this.profile;
  }

  unlock() {
    const ctx = this.ensureContext();
    if (ctx && ctx.state === "suspended") {
      void ctx.resume();
    }
  }

  private ensureContext(): AudioContext | null {
    if (typeof window === "undefined") return null;
    if (!this.ctx) {
      const AudioCtor = window.AudioContext || (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
      if (!AudioCtor) return null;
      this.ctx = new AudioCtor();
    }
    if (this.ctx.state === "suspended") {
      void this.ctx.resume();
    }
    return this.ctx;
  }

  private getNoiseBuffer(ctx: AudioContext): AudioBuffer {
    if (!this.noiseBuffer || this.noiseBuffer.sampleRate !== ctx.sampleRate) {
      const len = Math.max(1, Math.floor(ctx.sampleRate * 0.012));
      const buf = ctx.createBuffer(1, len, ctx.sampleRate);
      const data = buf.getChannelData(0);
      for (let i = 0; i < len; i++) {
        // Raised-cosine windowed white noise burst for wood mallet transient.
        const win = 0.5 * (1 - Math.cos((2 * Math.PI * i) / (len - 1)));
        data[i] = (Math.random() * 2 - 1) * win;
      }
      this.noiseBuffer = buf;
    }
    return this.noiseBuffer;
  }

  /** Raised-cosine attack ramp followed by smooth exponential decay. */
  private applyCosineEnvelope(
    gain: GainNode,
    t0: number,
    attackS: number,
    decayS: number,
    peak: number
  ) {
    gain.gain.setValueAtTime(0.0001, t0);
    const steps = 6;
    for (let i = 1; i <= steps; i++) {
      const p = i / steps;
      const val = Math.max(0.0001, peak * 0.5 * (1 - Math.cos(Math.PI * p)));
      gain.gain.linearRampToValueAtTime(val, t0 + attackS * p);
    }
    gain.gain.exponentialRampToValueAtTime(0.0001, t0 + attackS + decayS);
  }

  private createLowPass(ctx: AudioContext, freq: number): BiquadFilterNode {
    const lp = ctx.createBiquadFilter();
    lp.type = "lowpass";
    lp.frequency.setValueAtTime(freq, ctx.currentTime);
    lp.Q.setValueAtTime(0.707, ctx.currentTime);
    lp.connect(ctx.destination);
    return lp;
  }

  playDetentTick(valueNorm: number, profileOverride?: AudioProfile) {
    const prof = profileOverride ?? this.profile;
    if (prof === "OFF") return;
    const ctx = this.ensureContext();
    if (!ctx) return;

    const v = Math.min(Math.max(valueNorm, 0), 1);
    const t0 = ctx.currentTime;

    if (prof === "DROPLET") {
      // Exponential pitch glide 380 -> 820 Hz (subtle contour shifted by slider level).
      const lp = this.createLowPass(ctx, 2200);
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      osc.type = "sine";
      const startF = 380 + v * 120;
      const endF = Math.min(920, 740 + v * 160);
      osc.frequency.setValueAtTime(startF, t0);
      osc.frequency.exponentialRampToValueAtTime(endF, t0 + 0.042);

      this.applyCosineEnvelope(gain, t0, 0.003, 0.055, 0.14);
      osc.connect(gain);
      gain.connect(lp);
      osc.start(t0);
      osc.stop(t0 + 0.07);
      return;
    }

    if (prof === "WOOD") {
      // 4 ms band-passed noise mallet transient (900–1400 Hz) + damped fundamental + 2.76x marimba overtone.
      const lp = this.createLowPass(ctx, 1800);
      const baseF = 390 + v * 190;

      const noise = ctx.createBufferSource();
      noise.buffer = this.getNoiseBuffer(ctx);
      const bp = ctx.createBiquadFilter();
      bp.type = "bandpass";
      bp.frequency.setValueAtTime(1150, t0);
      bp.Q.setValueAtTime(2.3, t0);
      const nGain = ctx.createGain();
      nGain.gain.setValueAtTime(0.11, t0);
      nGain.gain.exponentialRampToValueAtTime(0.0001, t0 + 0.008);
      noise.connect(bp);
      bp.connect(nGain);
      nGain.connect(lp);
      noise.start(t0);
      noise.stop(t0 + 0.01);

      const fund = ctx.createOscillator();
      const fGain = ctx.createGain();
      fund.type = "sine";
      fund.frequency.setValueAtTime(baseF, t0);
      this.applyCosineEnvelope(fGain, t0, 0.002, 0.045, 0.18);
      fund.connect(fGain);
      fGain.connect(lp);
      fund.start(t0);
      fund.stop(t0 + 0.055);

      const over = ctx.createOscillator();
      const oGain = ctx.createGain();
      over.type = "sine";
      over.frequency.setValueAtTime(baseF * 2.76, t0);
      this.applyCosineEnvelope(oGain, t0, 0.002, 0.032, 0.18 * 0.22);
      over.connect(oGain);
      oGain.connect(lp);
      over.start(t0);
      over.stop(t0 + 0.042);
      return;
    }

    if (prof === "GLASS") {
      // Frosted crystal harmonics: 1.0x + 2.42x @ 0.28 + 3.85x @ 0.10, airy 130 ms decay.
      const lp = this.createLowPass(ctx, 2900);
      const baseF = 440 + v * 220;
      const partials: Array<[number, number, number]> = [
        [1.0, 1.0, 0.13],
        [2.42, 0.28, 0.105],
        [3.85, 0.1, 0.08],
      ];

      for (const [ratio, weight, decay] of partials) {
        const osc = ctx.createOscillator();
        const gain = ctx.createGain();
        osc.type = "sine";
        osc.frequency.setValueAtTime(baseF * ratio, t0);
        this.applyCosineEnvelope(gain, t0, 0.003, decay, 0.12 * weight);
        osc.connect(gain);
        gain.connect(lp);
        osc.start(t0);
        osc.stop(t0 + decay + 0.02);
      }
    }
  }

  playToggle(isOn: boolean) {
    if (this.profile === "OFF") return;
    const ctx = this.ensureContext();
    if (!ctx) return;

    const t0 = ctx.currentTime;
    const lp = this.createLowPass(ctx, 2200);
    const osc = ctx.createOscillator();
    const gain = ctx.createGain();
    osc.type = "sine";

    if (isOn) {
      osc.frequency.setValueAtTime(340, t0);
      osc.frequency.exponentialRampToValueAtTime(560, t0 + 0.068);
    } else {
      osc.frequency.setValueAtTime(520, t0);
      osc.frequency.exponentialRampToValueAtTime(310, t0 + 0.068);
    }

    this.applyCosineEnvelope(gain, t0, 0.004, 0.085, 0.13);
    osc.connect(gain);
    gain.connect(lp);
    osc.start(t0);
    osc.stop(t0 + 0.105);
  }

  playProfilePreview(profile: AudioProfile) {
    this.setProfile(profile);
    if (profile === "OFF") return;
    this.playDetentTick(0.45, profile);
    window.setTimeout(() => {
      if (this.profile === profile) {
        this.playDetentTick(0.72, profile);
      }
    }, 95);
  }
}

export const tactileAudio = new TactileAudioEngine();
