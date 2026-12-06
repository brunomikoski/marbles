import fs from 'node:fs';
import path from 'node:path';
import { OUT_DIR } from './server.mjs';

fs.mkdirSync(OUT_DIR, { recursive: true });

const SR = 48000;
const DURATION = 24.5;
const TOTAL = Math.round(SR * DURATION);

const L = new Float32Array(TOTAL);
const R = new Float32Array(TOTAL);

const clamp = (v, a, b) => Math.min(b, Math.max(a, v));
const smoothstep = (e0, e1, x) => {
  const t = clamp((x - e0) / (e1 - e0), 0, 1);
  return t * t * (3 - 2 * t);
};

// 1. Warm subtle sub-bass studio pad (0.2s -> 20.6s)
for (let i = 0; i < TOTAL; i++) {
  const t = i / SR;
  const env = smoothstep(0.15, 1.4, t) * (1 - smoothstep(19.6, 20.65, t));
  if (env <= 0) continue;
  const f1 = 55.0; // A1
  const f2 = 82.41; // E2
  const f3 = 110.0; // A2
  const s =
    Math.sin(2 * Math.PI * f1 * t) * 0.15 +
    Math.sin(2 * Math.PI * f2 * t + 0.3) * 0.08 +
    Math.sin(2 * Math.PI * f3 * t + 0.9) * 0.05;
  const pan = 0.08 * Math.sin(t * 0.6);
  L[i] += s * env * (1 - pan);
  R[i] += s * env * (1 + pan);
}

function addTone({ t0, dur, freqStart, freqEnd, amp, attack = 0.004, decay = 6.0, pan = 0 }) {
  const i0 = Math.max(0, Math.floor(t0 * SR));
  const i1 = Math.min(TOTAL - 1, Math.floor((t0 + dur) * SR));
  let phase = 0;
  for (let i = i0; i <= i1; i++) {
    const dt = (i - i0) / SR;
    const f = freqStart + (freqEnd - freqStart) * Math.min(1, dt / dur);
    phase += (2 * Math.PI * f) / SR;
    const env = Math.min(1, dt / attack) * Math.exp(-dt * decay);
    const val = Math.sin(phase) * amp * env;
    L[i] += val * (1 - pan);
    R[i] += val * (1 + pan);
  }
}

// --- ACT 1 ---
// Amber pulse ticks
for (const tickT of [0.55, 1.35, 2.15]) {
  addTone({ t0: tickT, dur: 0.14, freqStart: 780, freqEnd: 520, amp: 0.14, decay: 26.0, pan: 0.12 });
  addTone({ t0: tickT, dur: 0.06, freqStart: 1560, freqEnd: 1120, amp: 0.05, decay: 45.0, pan: 0.12 });
}
// Card rise breath
addTone({ t0: 2.20, dur: 0.85, freqStart: 165, freqEnd: 247, amp: 0.11, attack: 0.08, decay: 3.4, pan: 0.05 });
// Cursor click on Allow + warm resolution chime
addTone({ t0: 6.72, dur: 0.05, freqStart: 1200, freqEnd: 420, amp: 0.22, attack: 0.002, decay: 65.0, pan: 0.15 });
addTone({ t0: 6.84, dur: 1.4, freqStart: 440, freqEnd: 440, amp: 0.11, attack: 0.015, decay: 2.8, pan: 0.08 });
addTone({ t0: 6.89, dur: 1.5, freqStart: 659.25, freqEnd: 659.25, amp: 0.09, attack: 0.02, decay: 2.5, pan: -0.08 });
// Card melt settle
addTone({ t0: 8.65, dur: 0.75, freqStart: 220, freqEnd: 110, amp: 0.10, attack: 0.04, decay: 3.8, pan: 0 });

// --- ACT 2: Ask Claude -> Sales marble springs in -> Live sales updates ---
// Quiet tactile keystrokes while typing prompt (9.85s -> 11.20s)
for (let k = 0; k < 14; k++) {
  const kt = 9.85 + k * 0.095 + ((k * 37) % 10) * 0.002;
  const f = 520 + (k % 5) * 45;
  addTone({ t0: kt, dur: 0.028, freqStart: f, freqEnd: f * 0.6, amp: 0.045, attack: 0.001, decay: 95.0, pan: -0.15 });
}
// Soft thinking pulses
addTone({ t0: 11.55, dur: 0.35, freqStart: 330, freqEnd: 330, amp: 0.06, attack: 0.03, decay: 6.0, pan: -0.1 });
addTone({ t0: 12.25, dur: 0.35, freqStart: 392, freqEnd: 392, amp: 0.06, attack: 0.03, decay: 6.0, pan: -0.1 });
// Sales marble springs onto taskbar (13.25s)
addTone({ t0: 13.25, dur: 0.9, freqStart: 293.66, freqEnd: 440, amp: 0.12, attack: 0.01, decay: 4.5, pan: 0.1 });
addTone({ t0: 13.30, dur: 1.1, freqStart: 587.33, freqEnd: 587.33, amp: 0.07, attack: 0.015, decay: 3.5, pan: 0.1 });
// Card expand breath (14.85s)
addTone({ t0: 14.85, dur: 0.85, freqStart: 196, freqEnd: 293.66, amp: 0.10, attack: 0.08, decay: 3.4, pan: 0.06 });
// Three gentle upward revenue ticks (15.5s, 16.45s, 17.4s)
addTone({ t0: 15.50, dur: 0.28, freqStart: 523.25, freqEnd: 523.25, amp: 0.07, attack: 0.006, decay: 12.0, pan: 0.08 });
addTone({ t0: 16.45, dur: 0.28, freqStart: 587.33, freqEnd: 587.33, amp: 0.075, attack: 0.006, decay: 12.0, pan: 0.08 });
addTone({ t0: 17.40, dur: 0.34, freqStart: 659.25, freqEnd: 659.25, amp: 0.085, attack: 0.006, decay: 10.0, pan: 0.08 });
// Sales card melt settle (18.65s)
addTone({ t0: 18.65, dur: 0.75, freqStart: 247, freqEnd: 110, amp: 0.10, attack: 0.04, decay: 3.8, pan: 0 });

// --- TITLE CARDS (20.90s, 22.95s) ---
addTone({ t0: 20.90, dur: 1.7, freqStart: 110, freqEnd: 110, amp: 0.18, attack: 0.02, decay: 2.0 });
addTone({ t0: 22.95, dur: 1.5, freqStart: 164.81, freqEnd: 164.81, amp: 0.14, attack: 0.02, decay: 2.0 });

// Write 16-bit stereo WAV
const dataBytes = TOTAL * 4;
const buf = Buffer.alloc(44 + dataBytes);
buf.write('RIFF', 0);
buf.writeUInt32LE(36 + dataBytes, 4);
buf.write('WAVE', 8);
buf.write('fmt ', 12);
buf.writeUInt32LE(16, 16);
buf.writeUInt16LE(1, 20);
buf.writeUInt16LE(2, 22);
buf.writeUInt32LE(SR, 24);
buf.writeUInt32LE(SR * 4, 28);
buf.writeUInt16LE(4, 32);
buf.writeUInt16LE(16, 34);
buf.write('data', 36);
buf.writeUInt32LE(dataBytes, 40);

for (let i = 0; i < TOTAL; i++) {
  const sl = clamp(Math.tanh(L[i]), -0.99, 0.99);
  const sr = clamp(Math.tanh(R[i]), -0.99, 0.99);
  buf.writeInt16LE(Math.round(sl * 32767), 44 + i * 4);
  buf.writeInt16LE(Math.round(sr * 32767), 44 + i * 4 + 2);
}

const wavPath = path.join(OUT_DIR, 'score-raw.wav');
fs.writeFileSync(wavPath, buf);
console.log(`Wrote synthesized 24.5s audio: ${wavPath} (${(buf.length / 1024).toFixed(0)} KB)`);
