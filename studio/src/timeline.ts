import {
  ALLOW_UV,
  CARD_UV,
  HERO_UV,
  MARBLE_UV,
  SALES_CARD_UV,
  SALES_UV,
  TERM_UV,
  TWIN_DURATION,
  UVPoint,
  uvToWorld,
} from './coords';

export type StudioMode = 'loop' | 'expand' | 'launch';

export interface ShotParams {
  t: number;
  twinT: number;
  shotName: string;
  target: [number, number, number];
  focalLength: number; // mm (35mm equivalent)
  fov: number; // vertical degrees
  distance: number; // world units
  elevation: number; // degrees
  azimuth: number; // degrees
  roll: number; // degrees
  focusOffset: number; // relative to distance
  blur: number; // DoF strength
  maxBlur: number; // fraction of frame height
  exposure: number;
  bloom: number;
  vignette: number;
  grain: number;
  subpixel: number;
  blackout: number; // 0 = scene visible, 1 = black title stage
  titlePhase: 'none' | 'tagline' | 'url';
  titleOpacity: number;
}

export interface BeatMarker {
  t: number;
  label: string;
  mode?: StudioMode;
}

export const BEATS: BeatMarker[] = [
  { t: 0.0, label: 'Macro' },
  { t: 0.55, label: 'Needs you' },
  { t: 2.2, label: 'Rise' },
  { t: 6.75, label: 'Allow' },
  { t: 9.5, label: 'Ask Claude' },
  { t: 12.4, label: 'CLI ok' },
  { t: 13.25, label: 'Sales' },
  { t: 14.85, label: 'Expand' },
  { t: 16.5, label: 'Live data' },
  { t: 18.8, label: 'Hero' },
  { t: 20.9, label: 'Title', mode: 'launch' },
  { t: 22.95, label: 'URL', mode: 'launch' },
];

export const MODE_DURATION: Record<StudioMode, number> = {
  loop: 9.8,
  expand: 11.2,
  launch: 24.5,
};

const clamp = (v: number, a: number, b: number) => Math.min(b, Math.max(a, v));
const lerp = (a: number, b: number, t: number) => a + (b - a) * t;
const smootherstep = (e0: number, e1: number, x: number) => {
  const t = clamp((x - e0) / (e1 - e0), 0, 1);
  return t * t * t * (t * (t * 6 - 15) + 10);
};

function lerpUV(a: UVPoint, b: UVPoint, t: number): UVPoint {
  return { u: lerp(a.u, b.u, t), v: lerp(a.v, b.v, t) };
}

export function focalToFov(focalLengthMm: number): number {
  return (2 * Math.atan(12 / Math.max(10, focalLengthMm)) * 180) / Math.PI;
}

export function shotAt(tRaw: number, mode: StudioMode = 'launch'): ShotParams {
  const dur = MODE_DURATION[mode];
  const localT = clamp(tRaw, 0, dur);

  // Map sub-cut times onto the unified 24.5s master timeline
  const t = mode === 'expand' ? 9.4 + localT : localT;
  const twinT = clamp(t, 0, TWIN_DURATION);

  // Arc weights (C2 quintic eases)
  const wPull = smootherstep(1.9, 5.9, t);
  const wClick = smootherstep(5.6, 7.2, t);
  const wTerm = smootherstep(9.0, 10.45, t);
  const wToSales = smootherstep(13.05, 14.35, t);
  const wCardUp = smootherstep(14.75, 15.65, t);
  const wDrift = smootherstep(15.2, 18.4, t);
  const wHero = smootherstep(18.5, 20.45, t);

  // Target UV trajectory across both acts
  const allowFocusUV = lerpUV(CARD_UV, ALLOW_UV, 0.28);
  let uv = lerpUV(MARBLE_UV, CARD_UV, smootherstep(2.05, 4.4, t));
  uv = lerpUV(uv, allowFocusUV, wClick * (1 - smootherstep(7.2, 9.2, t)));
  uv = lerpUV(uv, TERM_UV, wTerm);
  uv = lerpUV(uv, SALES_UV, wToSales);
  uv = lerpUV(uv, SALES_CARD_UV, wCardUp);
  uv = lerpUV(uv, HERO_UV, wHero);
  const target = uvToWorld(uv.u, uv.v, 0.01);

  // Camera lens & dolly trajectory
  let distance = lerp(1.38, 5.65, wPull);
  distance = lerp(distance, 4.95, wClick * (1 - smootherstep(7.4, 9.2, t)));
  distance = lerp(distance, 6.45, wTerm);
  distance = lerp(distance, 4.85, wToSales);
  distance = lerp(distance, 4.65, wDrift);
  distance = lerp(distance, 11.4, wHero);

  let focalLength = lerp(66, 44, wPull);
  focalLength = lerp(focalLength, 41, wTerm);
  focalLength = lerp(focalLength, 45, wToSales);
  focalLength = lerp(focalLength, 33, wHero);

  let elevation = lerp(25.5, 37.5, wPull);
  elevation = lerp(elevation, 40.5, wTerm);
  elevation = lerp(elevation, 35.0, wToSales);
  elevation = lerp(elevation, 46.5, wHero);

  let azimuth = lerp(-29.0, -14.0, wPull);
  azimuth = lerp(azimuth, -9.0, wClick * (1 - smootherstep(7.4, 9.2, t)));
  azimuth = lerp(azimuth, -7.5, wTerm);
  azimuth = lerp(azimuth, -14.5, wToSales);
  azimuth = lerp(azimuth, -7.5, wDrift);
  azimuth = lerp(azimuth, -15.5, wHero);

  let roll = lerp(-4.2, -2.0, wPull);
  roll = lerp(roll, -1.3, wTerm);
  roll = lerp(roll, -2.0, wToSales);
  roll = lerp(roll, -2.4, wHero);

  // Subpixel texture fades cleanly as camera dollies out from Act 1 macro
  const subpixel = 0.92 * (1 - smootherstep(2.0, 3.8, distance));

  // DoF strength tuned per shot so focal plane stays crisp
  let blur = lerp(0.056, 0.036, wPull);
  blur = lerp(blur, 0.030, wTerm);
  blur = lerp(blur, 0.034, wToSales);
  blur = lerp(blur, 0.026, wHero);

  const maxBlur = lerp(0.044, 0.028, wHero);

  // Shot readout label
  let shotName = '01 · Macro Hook';
  if (t >= 22.8 && mode === 'launch') shotName = '10 · URL';
  else if (t >= 20.6 && mode === 'launch') shotName = '09 · Title';
  else if (t >= 18.5) shotName = '08 · Wide Hero';
  else if (t >= 14.8) shotName = '07 · Live Sales Card';
  else if (t >= 13.05) shotName = '06 · Sales Marble';
  else if (t >= 9.35) shotName = '05 · Ask Claude';
  else if (t >= 5.6) shotName = '04 · Allow';
  else if (t >= 2.0) shotName = '02 · Pull Back';

  // Exposure fade & Launch title cards
  const exposure = 1.38;
  let blackout = 0;
  let titlePhase: ShotParams['titlePhase'] = 'none';
  let titleOpacity = 0;

  if (mode === 'loop') {
    const fadeIn = smootherstep(0.0, 0.25, localT);
    const fadeOut = 1 - smootherstep(9.45, 9.8, localT);
    blackout = 1 - fadeIn * fadeOut;
  } else if (mode === 'expand') {
    const fadeIn = smootherstep(0.0, 0.28, localT);
    const fadeOut = 1 - smootherstep(10.85, 11.2, localT);
    blackout = 1 - fadeIn * fadeOut;
  } else {
    const fadeIn = smootherstep(0.0, 0.22, localT);
    if (localT < 20.6) {
      blackout = 1 - fadeIn;
    } else {
      blackout = 1;
      if (localT >= 20.85 && localT < 22.75) {
        titlePhase = 'tagline';
        titleOpacity = smootherstep(20.85, 21.15, localT) * (1 - smootherstep(22.45, 22.75, localT));
      } else if (localT >= 22.9) {
        titlePhase = 'url';
        titleOpacity = smootherstep(22.9, 23.2, localT) * (1 - smootherstep(24.15, 24.5, localT));
      }
    }
  }

  return {
    t: localT,
    twinT,
    shotName,
    target,
    focalLength,
    fov: focalToFov(focalLength),
    distance,
    elevation,
    azimuth,
    roll,
    focusOffset: 0,
    blur,
    maxBlur,
    exposure,
    bloom: 0.42,
    vignette: 0.56,
    grain: 0.04,
    subpixel,
    blackout,
    titlePhase,
    titleOpacity,
  };
}
