import type { FeedbackKind, ScopedDelta } from './types';

/**
 * 程序化 Web Audio API 红石音效合成器，零外部音频依赖，直接驱动自 Rust 内核的 Feedback 事件流。
 */
export class RedstoneAudio {
  private ctx: AudioContext | null = null;
  public muted = false;
  private lastSoundTime = 0;

  private ensureContext(): AudioContext | null {
    if (this.muted) return null;
    if (!this.ctx && typeof window !== 'undefined') {
      const AudioCtx = window.AudioContext || (window as unknown as { webkitAudioContext: typeof AudioContext }).webkitAudioContext;
      if (AudioCtx) {
        this.ctx = new AudioCtx();
      }
    }
    if (this.ctx && this.ctx.state === 'suspended') {
      void this.ctx.resume();
    }
    return this.ctx;
  }

  public playDeltas(deltas: ScopedDelta[]): void {
    if (this.muted || deltas.length === 0) return;
    const notes: number[] = [];
    const others: FeedbackKind[] = [];
    for (const d of deltas) {
      if ('Feedback' in d.event && d.event.Feedback) {
        const fb = d.event.Feedback as { kind: FeedbackKind };
        if (typeof fb.kind === 'object' && 'NotePlayed' in fb.kind) {
          if (notes.length < 6) notes.push(fb.kind.NotePlayed.note);
        } else if (others.length < 3) {
          others.push(fb.kind);
        }
      }
    }
    if (notes.length > 0) {
      this.playChord(notes);
    }
    for (const kind of others) {
      this.playFeedback(kind);
    }
  }

  private playChord(notes: number[]): void {
    const ctx = this.ensureContext();
    if (!ctx) return;
    const now = ctx.currentTime;
    const scale = 1 / Math.sqrt(notes.length);
    for (const note of notes) {
      if (note <= 2) {
        // 低音区（如街机失误提示音）：短促低沉蜂鸣
        const osc = ctx.createOscillator();
        const filter = ctx.createBiquadFilter();
        const gain = ctx.createGain();
        osc.type = 'sawtooth';
        osc.frequency.setValueAtTime(118, now);
        osc.frequency.exponentialRampToValueAtTime(84, now + 0.16);
        filter.type = 'lowpass';
        filter.frequency.value = 380;
        gain.gain.setValueAtTime(0.001, now);
        gain.gain.linearRampToValueAtTime(0.09 * scale, now + 0.01);
        gain.gain.exponentialRampToValueAtTime(0.001, now + 0.18);
        osc.connect(filter).connect(gain).connect(ctx.destination);
        osc.start(now);
        osc.stop(now + 0.2);
        continue;
      }

      // 标准 MC 25 音阶（F#3 ~ F#5，note=12 为 F#4 ≈ 370Hz）+ 八音盒泛音包络
      const freq = 369.994 * Math.pow(2, (note - 12) / 12);
      const fund = ctx.createOscillator();
      const overtone = ctx.createOscillator();
      const gFund = ctx.createGain();
      const gOver = ctx.createGain();

      fund.type = 'triangle';
      fund.frequency.setValueAtTime(freq, now);
      gFund.gain.setValueAtTime(0.001, now);
      gFund.gain.linearRampToValueAtTime(0.11 * scale, now + 0.008);
      gFund.gain.exponentialRampToValueAtTime(0.001, now + 0.42);

      overtone.type = 'sine';
      overtone.frequency.setValueAtTime(freq * 2, now);
      gOver.gain.setValueAtTime(0.001, now);
      gOver.gain.linearRampToValueAtTime(0.028 * scale, now + 0.005);
      gOver.gain.exponentialRampToValueAtTime(0.001, now + 0.18);

      fund.connect(gFund).connect(ctx.destination);
      overtone.connect(gOver).connect(ctx.destination);
      fund.start(now);
      overtone.start(now);
      fund.stop(now + 0.44);
      overtone.stop(now + 0.2);
    }
  }

  public playPlace(): void {
    const ctx = this.ensureContext();
    if (!ctx) return;
    const now = ctx.currentTime;
    const osc = ctx.createOscillator();
    const gain = ctx.createGain();
    osc.type = 'triangle';
    osc.frequency.setValueAtTime(220, now);
    osc.frequency.exponentialRampToValueAtTime(140, now + 0.045);
    gain.gain.setValueAtTime(0.08, now);
    gain.gain.exponentialRampToValueAtTime(0.001, now + 0.05);
    osc.connect(gain).connect(ctx.destination);
    osc.start(now);
    osc.stop(now + 0.055);
  }

  public playDelete(): void {
    const ctx = this.ensureContext();
    if (!ctx) return;
    const now = ctx.currentTime;
    const osc = ctx.createOscillator();
    const gain = ctx.createGain();
    osc.type = 'sine';
    osc.frequency.setValueAtTime(160, now);
    osc.frequency.exponentialRampToValueAtTime(85, now + 0.055);
    gain.gain.setValueAtTime(0.07, now);
    gain.gain.exponentialRampToValueAtTime(0.001, now + 0.06);
    osc.connect(gain).connect(ctx.destination);
    osc.start(now);
    osc.stop(now + 0.065);
  }

  /** 钻入芯片时的清脆铜盖掀开 + 聚焦音。 */
  public playChipOpen(): void {
    const ctx = this.ensureContext();
    if (!ctx) return;
    const now = ctx.currentTime;
    const notes = [330, 495, 660];
    notes.forEach((freq, idx) => {
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      osc.type = 'triangle';
      const t0 = now + idx * 0.038;
      osc.frequency.setValueAtTime(freq, t0);
      osc.frequency.exponentialRampToValueAtTime(freq * 1.04, t0 + 0.14);
      gain.gain.setValueAtTime(0.001, t0);
      gain.gain.linearRampToValueAtTime(0.065, t0 + 0.012);
      gain.gain.exponentialRampToValueAtTime(0.001, t0 + 0.18);
      osc.connect(gain).connect(ctx.destination);
      osc.start(t0);
      osc.stop(t0 + 0.2);
    });
  }

  /** 退出芯片返回父世界时的平滑合盖回收音。 */
  public playChipClose(): void {
    const ctx = this.ensureContext();
    if (!ctx) return;
    const now = ctx.currentTime;
    const notes = [520, 348];
    notes.forEach((freq, idx) => {
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      osc.type = 'triangle';
      const t0 = now + idx * 0.04;
      osc.frequency.setValueAtTime(freq, t0);
      osc.frequency.exponentialRampToValueAtTime(freq * 0.92, t0 + 0.13);
      gain.gain.setValueAtTime(0.001, t0);
      gain.gain.linearRampToValueAtTime(0.055, t0 + 0.01);
      gain.gain.exponentialRampToValueAtTime(0.001, t0 + 0.15);
      osc.connect(gain).connect(ctx.destination);
      osc.start(t0);
      osc.stop(t0 + 0.16);
    });
  }

  public playFeedback(kind: FeedbackKind): void {
    const ctx = this.ensureContext();
    if (!ctx) return;
    const now = ctx.currentTime;
    if (now - this.lastSoundTime < 0.015) return;
    this.lastSoundTime = now;

    if (kind === 'TorchBurnedOut') {
      this.playNoise(ctx, 0.14, 0.06, 2200);
      return;
    }

    if ('SwitchToggled' in kind) {
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      osc.type = 'square';
      const freq = kind.SwitchToggled.on ? 620 : 480;
      osc.frequency.setValueAtTime(freq, now);
      osc.frequency.exponentialRampToValueAtTime(freq * 0.72, now + 0.032);
      gain.gain.setValueAtTime(0.045, now);
      gain.gain.exponentialRampToValueAtTime(0.001, now + 0.036);
      osc.connect(gain).connect(ctx.destination);
      osc.start(now);
      osc.stop(now + 0.04);
      return;
    }

    if ('PistonExtended' in kind || 'PistonRetracted' in kind) {
      const extending = 'PistonExtended' in kind;
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      osc.type = 'sawtooth';
      const f0 = extending ? 125 : 175;
      const f1 = extending ? 185 : 95;
      osc.frequency.setValueAtTime(f0, now);
      osc.frequency.exponentialRampToValueAtTime(f1, now + 0.09);
      const filter = ctx.createBiquadFilter();
      filter.type = 'lowpass';
      filter.frequency.value = 520;
      gain.gain.setValueAtTime(0.06, now);
      gain.gain.exponentialRampToValueAtTime(0.001, now + 0.1);
      osc.connect(filter).connect(gain).connect(ctx.destination);
      osc.start(now);
      osc.stop(now + 0.11);
      return;
    }

    if ('NotePlayed' in kind) {
      // 标准 MC 25 音阶（F#3 ~ F#5，note=12 为 F#4 ≈ 370Hz）
      const note = kind.NotePlayed.note;
      const freq = 369.994 * Math.pow(2, (note - 12) / 12);
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      osc.type = 'triangle';
      osc.frequency.setValueAtTime(freq, now);
      gain.gain.setValueAtTime(0.11, now);
      gain.gain.exponentialRampToValueAtTime(0.001, now + 0.28);
      osc.connect(gain).connect(ctx.destination);
      osc.start(now);
      osc.stop(now + 0.3);
      return;
    }

    if ('DropperFired' in kind) {
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      osc.type = 'triangle';
      osc.frequency.setValueAtTime(kind.DropperFired.empty ? 320 : 440, now);
      osc.frequency.exponentialRampToValueAtTime(210, now + 0.04);
      gain.gain.setValueAtTime(0.05, now);
      gain.gain.exponentialRampToValueAtTime(0.001, now + 0.045);
      osc.connect(gain).connect(ctx.destination);
      osc.start(now);
      osc.stop(now + 0.05);
    }
  }

  private playNoise(ctx: AudioContext, duration: number, volume: number, cutoff: number): void {
    const sampleCount = Math.floor(ctx.sampleRate * duration);
    const buffer = ctx.createBuffer(1, sampleCount, ctx.sampleRate);
    const data = buffer.getChannelData(0);
    for (let i = 0; i < sampleCount; i++) {
      data[i] = (Math.random() * 2 - 1) * (1 - i / sampleCount);
    }
    const src = ctx.createBufferSource();
    src.buffer = buffer;
    const filter = ctx.createBiquadFilter();
    filter.type = 'bandpass';
    filter.frequency.value = cutoff;
    const gain = ctx.createGain();
    gain.gain.value = volume;
    src.connect(filter).connect(gain).connect(ctx.destination);
    src.start();
  }
}

export const redstoneAudio = new RedstoneAudio();
