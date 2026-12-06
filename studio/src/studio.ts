import './style.css';
import { TWIN_FRAMES } from './coords';
import { StudioEngine, ViewportMode } from './scene';
import { BEATS, MODE_DURATION, ShotParams, StudioMode, focalToFov, shotAt } from './timeline';

const MARBLES_MARK =
  'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAACAAAAAgCAYAAABzenr0AAADOElEQVR4nLWXS4iNYRjHf99lKON+KVIjmhIWFkRDMnZikoUFodjIUqOwt5AUO5QsJLeFBRmyQcqCKYyVrF0a11zimHHm6J3+z/Scz3fmfMec+dfbd3nf97k/7/O8Uak0QEFEQKznkEZ2PgEqmgvPukgLMg+EyxqGFmCy3n8Cv4E/mT11BUnrMI5FoKz3dcBGoANoA6Zr3TfgDdAL3AXuAyVHI2utEUSjuMC0DtgDHACWUwyvgLPAaVnG0yokQCpztgPngE79D5oMyt+pnshKNmKNgD5gH/DE0awrQKqFgel1YKa+Kxmmo8GCNJUFggWv5gkRZzYmWrAe6HHMYwVdYP5Igo2GWMyC2ScCV4DtopXUEiCW1AuBG8AkF3xh3AE2yDLbgDPa949ZMwqZNS4Bq0UzqWWBgIvANEc4rDkEbAIeuP9T9YwKZlJ4XgZa9R15AVJJuQtYKyZ2sBwFTmhdsM5x4DGwU4SqTFoD5tpFQLd4JRaEpkEQ5gWwRItblNerNL9MOT5f3yNaFMSQ1n9Sdn0N3+bfQGwNsDSj1RFtmgPcFvMBR6wRWIzNBrrMMrFzQ5eYD+rfPeCh5g7r5AtzE2rEThHYWbHFfqTuhOqQVqZZyQVcl/fbGGDFbIXFReoOjDYnVEVRf0sFZ/F/+DwPtn+uXNFvxWiKUs8W2cLNejaDuUerCll/msPUw9wzVtPnoeoc+AF817uv38k4Mf+lEo4FRUit1zkCNBtG+z3wwQQwN/S6NBkvWIfUp5ROfLfS4/q+8UQkXsPvkTuKwwHzEljgikczUXHx1i43RHYMJ2ocTrmut9koi/Z5MR/uoCN1RJaGIR6eqvBU1e0xwmrHR9WbzxZvceagCdLsdn1fMyxh94RAb6+EiMwlsVtoGj+TEJaiud1sQfjesFvBV9Uhx5kNZS2+BuxwQllT2ojW1kuG/QcVX7745QqANqbqYjuVGdYN2+3I8tmPIc1ZNxX2vAW2AicbacsNZqpWabAfmEcxfAEuAMdcxDd0MTH4jTNUHUOZXilh/N2wH3iutu0m8C6HRsMC4E5HTyQQneXuhqGQhV7PEyt0OS0igBfErt+1NArzta7vufgLDNX7+0CjwW4AAAAASUVORK5CYII=';

const params = new URLSearchParams(location.search);
const isRender = params.get('render') === '1';
const finalQuality = params.get('quality') === 'final';
const noGrainParam = params.get('nograin') === '1';
const modeParam = params.get('mode');
const initMode: StudioMode =
  modeParam === 'loop' ? 'loop' : modeParam === 'expand' ? 'expand' : 'launch';
const fpsParam = Number(params.get('fps') || '30');

if (isRender) {
  document.body.classList.add('render-mode');
}

const viewportEl = document.getElementById('viewport')!;
const engine = new StudioEngine(viewportEl, { finalQuality });

let mode: StudioMode = initMode;
let viewMode: ViewportMode = 'camera';
let currentTime = 0;
let playing = false;
let lastRaf = 0;

// Manual parameter overrides from studio sliders
const overrides: Partial<ShotParams> = {};

const titleOverlay = document.getElementById('title-overlay')!;
const stageLabelsEl = document.getElementById('stage-labels')!;
const lblCam = document.getElementById('lbl-cam')!;
const lblCamSub = document.getElementById('lbl-cam-sub')!;
const lblKey = document.getElementById('lbl-key')!;
const lblFocus = document.getElementById('lbl-focus')!;
const lblWin = document.getElementById('lbl-win')!;

function updateTitleOverlay(shot: ShotParams) {
  if (shot.titlePhase === 'none' || shot.titleOpacity <= 0.005) {
    titleOverlay.style.opacity = '0';
    return;
  }
  titleOverlay.style.opacity = shot.titleOpacity.toFixed(3);
  if (shot.titlePhase === 'tagline') {
    if (titleOverlay.dataset.phase !== 'tagline') {
      titleOverlay.dataset.phase = 'tagline';
      titleOverlay.innerHTML = `<div class="title-stack"><div class="title-text">Everything that needs you, in the taskbar.</div><div class="title-sub">Ask your AI for any marble you need.</div></div>`;
    }
  } else if (shot.titlePhase === 'url') {
    if (titleOverlay.dataset.phase !== 'url') {
      titleOverlay.dataset.phase = 'url';
      titleOverlay.innerHTML = `<div class="title-url"><img src="${MARBLES_MARK}" alt=""><span>marbles.bar</span></div>`;
    }
  }
}

function frameUrlForTwinTime(twinT: number, hiRes: boolean): string {
  const idx = Math.max(0, Math.min(TWIN_FRAMES - 1, Math.round(twinT * 30)));
  const pad = String(idx).padStart(4, '0');
  return hiRes ? `/frames/2d/frame_${pad}.png` : `/frames/2d-preview/frame_${pad}.jpg`;
}

function effectiveShot(t: number, activeMode: StudioMode, nograin: boolean): ShotParams {
  const base = shotAt(t, activeMode);
  const merged: ShotParams = { ...base, ...overrides };
  if (overrides.focalLength !== undefined) {
    merged.fov = focalToFov(overrides.focalLength);
  }
  if (nograin) {
    merged.grain = 0;
  }
  return merged;
}

function syncUI(shot: ShotParams) {
  if (isRender) return;
  const fIdx = Math.round(shot.t * 30);
  const fPad = String(fIdx).padStart(3, '0');
  document.getElementById('hud-frame')!.textContent = fPad;
  document.getElementById('insp-frame')!.textContent = `FRAME ${fPad}`;
  document.getElementById('shot-tag')!.textContent = shot.shotName;

  const dur = MODE_DURATION[mode];
  document.getElementById('tl-time')!.textContent = `${shot.t.toFixed(2).padStart(5, '0')}s / ${dur.toFixed(2)}s`;
  document.getElementById('tl-playhead')!.style.left = `${(shot.t / dur) * 100}%`;

  const setSlider = (id: string, valId: string, v: number, fmt: string) => {
    (document.getElementById(id) as HTMLInputElement).value = String(v);
    document.getElementById(valId)!.textContent = fmt;
  };
  setSlider('s-focal', 'v-focal', shot.focalLength, `${shot.focalLength.toFixed(1)} mm`);
  setSlider('s-dist', 'v-dist', shot.distance, shot.distance.toFixed(2));
  setSlider('s-elev', 'v-elev', shot.elevation, `${shot.elevation.toFixed(1)}°`);
  setSlider('s-azim', 'v-azim', shot.azimuth, `${shot.azimuth.toFixed(1)}°`);
  setSlider('s-roll', 'v-roll', shot.roll, `${shot.roll.toFixed(1)}°`);
  setSlider('s-foff', 'v-foff', shot.focusOffset, `${shot.focusOffset >= 0 ? '+' : ''}${shot.focusOffset.toFixed(2)}`);
  setSlider('s-blur', 'v-blur', shot.blur, shot.blur.toFixed(3));
  setSlider('s-maxblur', 'v-maxblur', shot.maxBlur, shot.maxBlur.toFixed(3));
  setSlider('s-exp', 'v-exp', shot.exposure, shot.exposure.toFixed(2));
  setSlider('s-bloom', 'v-bloom', shot.bloom, shot.bloom.toFixed(2));
  setSlider('s-vig', 'v-vig', shot.vignette, shot.vignette.toFixed(2));
  setSlider('s-grain', 'v-grain', shot.grain, shot.grain.toFixed(3));
  setSlider('s-sub', 'v-sub', shot.subpixel, shot.subpixel.toFixed(2));

  if (viewMode === 'stage') {
    const a = engine.getStageAnchors();
    const place = (el: HTMLElement, pt: { x: number; y: number; visible: boolean }) => {
      el.style.display = pt.visible ? 'block' : 'none';
      el.style.left = `${pt.x.toFixed(1)}px`;
      el.style.top = `${pt.y.toFixed(1)}px`;
    };
    lblCamSub.textContent = `${shot.focalLength.toFixed(0)}mm · ${shot.distance.toFixed(2)} out`;
    place(lblCam, a.camera);
    place(lblKey, a.keyLight);
    place(lblFocus, a.focus);
    place(lblWin, a.window);
  }
}

async function renderAt(t: number, hiRes = false) {
  const shot = effectiveShot(t, mode, noGrainParam);
  await engine.setFrameTexture(frameUrlForTwinTime(shot.twinT, hiRes));
  engine.applyShot(shot);
  engine.render();
  updateTitleOverlay(shot);
  syncUI(shot);
}

// Timeline beat markers
function rebuildBeats() {
  const beatsEl = document.getElementById('tl-beats')!;
  const dur = MODE_DURATION[mode];
  beatsEl.innerHTML = BEATS.filter((b) => !b.mode || b.mode === mode)
    .map((b) => `<div class="beat" style="left:${(b.t / dur) * 100}%"><i></i>${b.label}</div>`)
    .join('');
}

if (!isRender) {
  rebuildBeats();

  const btnCam = document.getElementById('btn-cam')!;
  const btnStage = document.getElementById('btn-stage')!;
  const btnLoop = document.getElementById('btn-loop')!;
  const btnExpand = document.getElementById('btn-expand')!;
  const btnLaunch = document.getElementById('btn-launch')!;
  const btnPlay = document.getElementById('btn-play')!;

  const setView = (v: ViewportMode) => {
    viewMode = v;
    btnCam.classList.toggle('active', v === 'camera');
    btnStage.classList.toggle('active', v === 'stage');
    stageLabelsEl.classList.toggle('on', v === 'stage');
    engine.setViewportMode(v);
    renderAt(currentTime);
  };

  btnCam.onclick = () => setView('camera');
  btnStage.onclick = () => setView('stage');

  const setMode = (m: StudioMode) => {
    mode = m;
    btnLoop.classList.toggle('active', m === 'loop');
    btnExpand.classList.toggle('active', m === 'expand');
    btnLaunch.classList.toggle('active', m === 'launch');
    currentTime = Math.min(currentTime, MODE_DURATION[m]);
    rebuildBeats();
    renderAt(currentTime);
  };
  btnLoop.onclick = () => setMode('loop');
  btnExpand.onclick = () => setMode('expand');
  btnLaunch.onclick = () => setMode('launch');

  const togglePlay = () => {
    playing = !playing;
    btnPlay.textContent = playing ? 'Pause' : 'Play';
    if (playing) {
      lastRaf = performance.now();
      requestAnimationFrame(tick);
    }
  };
  btnPlay.onclick = togglePlay;

  document.getElementById('btn-prev')!.onclick = () => {
    playing = false;
    btnPlay.textContent = 'Play';
    currentTime = Math.max(0, currentTime - 1 / 30);
    renderAt(currentTime);
  };
  document.getElementById('btn-next')!.onclick = () => {
    playing = false;
    btnPlay.textContent = 'Play';
    currentTime = Math.min(MODE_DURATION[mode], currentTime + 1 / 30);
    renderAt(currentTime);
  };

  const tlTrack = document.getElementById('tl-track')!;
  let scrubbing = false;
  const scrubTo = (clientX: number) => {
    const r = tlTrack.getBoundingClientRect();
    const p = Math.min(1, Math.max(0, (clientX - r.left) / r.width));
    currentTime = p * MODE_DURATION[mode];
    renderAt(currentTime);
  };
  tlTrack.addEventListener('pointerdown', (e) => {
    scrubbing = true;
    playing = false;
    btnPlay.textContent = 'Play';
    tlTrack.setPointerCapture(e.pointerId);
    scrubTo(e.clientX);
  });
  tlTrack.addEventListener('pointermove', (e) => {
    if (scrubbing) scrubTo(e.clientX);
  });
  tlTrack.addEventListener('pointerup', () => {
    scrubbing = false;
  });

  // Bind inspector sliders
  const bind = (id: string, key: keyof ShotParams) => {
    document.getElementById(id)!.addEventListener('input', (e) => {
      (overrides as Record<string, number>)[key] = parseFloat((e.target as HTMLInputElement).value);
      renderAt(currentTime);
    });
  };
  bind('s-focal', 'focalLength');
  bind('s-dist', 'distance');
  bind('s-elev', 'elevation');
  bind('s-azim', 'azimuth');
  bind('s-roll', 'roll');
  bind('s-foff', 'focusOffset');
  bind('s-blur', 'blur');
  bind('s-maxblur', 'maxBlur');
  bind('s-exp', 'exposure');
  bind('s-bloom', 'bloom');
  bind('s-vig', 'vignette');
  bind('s-grain', 'grain');
  bind('s-sub', 'subpixel');

  document.getElementById('btn-reset')!.onclick = () => {
    for (const k of Object.keys(overrides)) delete (overrides as Record<string, unknown>)[k];
    renderAt(currentTime);
  };

  document.getElementById('btn-copy')!.onclick = async () => {
    const s = effectiveShot(currentTime, mode, false);
    await navigator.clipboard?.writeText(JSON.stringify(s, null, 2));
  };

  window.addEventListener('keydown', (e) => {
    if (e.code === 'Space') {
      e.preventDefault();
      togglePlay();
    } else if (e.code === 'ArrowLeft') {
      playing = false;
      btnPlay.textContent = 'Play';
      currentTime = Math.max(0, currentTime - 1 / 30);
      renderAt(currentTime);
    } else if (e.code === 'ArrowRight') {
      playing = false;
      btnPlay.textContent = 'Play';
      currentTime = Math.min(MODE_DURATION[mode], currentTime + 1 / 30);
      renderAt(currentTime);
    }
  });

  // Render stage orbit smoothly even when paused
  const loopStage = () => {
    if (viewMode === 'stage' && !playing) {
      engine.render();
      syncUI(effectiveShot(currentTime, mode, false));
    }
    requestAnimationFrame(loopStage);
  };
  requestAnimationFrame(loopStage);
}

function tick(now: number) {
  if (!playing) return;
  const dt = Math.min(0.05, (now - lastRaf) / 1000);
  lastRaf = now;
  const dur = MODE_DURATION[mode];
  currentTime += dt;
  if (currentTime > dur) currentTime = 0;
  renderAt(currentTime).then(() => {
    if (playing) requestAnimationFrame(tick);
  });
}

window.addEventListener('resize', () => {
  engine.resize();
  renderAt(currentTime);
});

// Expose offline render hook for Playwright render-3d.mjs
declare global {
  interface Window {
    __renderFrame: (
      frameIdx: number,
      opts?: { mode?: StudioMode; fps?: number; nograin?: boolean; stage?: boolean; t?: number }
    ) => Promise<void>;
  }
}

window.__renderFrame = async (frameIdx, opts = {}) => {
  const m = opts.mode ?? mode;
  const fps = opts.fps ?? fpsParam;
  const t = opts.t ?? frameIdx / fps;
  mode = m;
  currentTime = t;
  if (opts.stage) {
    viewMode = 'stage';
    engine.setViewportMode('stage');
    stageLabelsEl.classList.add('on');
    document.body.classList.remove('render-mode');
    engine.resize();
    rebuildBeats();
  }
  const shot = effectiveShot(t, m, Boolean(opts.nograin ?? noGrainParam));
  await engine.setFrameTexture(frameUrlForTwinTime(shot.twinT, true));
  engine.applyShot(shot);
  engine.render();
  updateTitleOverlay(shot);
  syncUI(shot);
};

// Initial render
renderAt(parseFloat(params.get('t') ?? '0'), isRender);
