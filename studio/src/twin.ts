import './twin.css';
import { SCREEN_W, SCREEN_H } from './coords';

const CLAUDE_D =
  'M52.4285 162.873L98.7844 136.879L99.5485 134.602L98.7844 133.334H96.4921L88.7237 132.862L62.2346 132.153L39.3113 131.207L17.0249 130.026L11.4214 128.844L6.2 121.873L6.7094 118.447L11.4214 115.257L18.171 115.847L33.0711 116.911L55.485 118.447L71.6586 119.392L95.728 121.873H99.5485L100.058 120.337L98.7844 119.392L97.7656 118.447L74.5877 102.732L49.4995 86.1905L36.3823 76.62L29.3779 71.7757L25.8121 67.2858L24.2839 57.3608L30.6515 50.2716L39.3113 50.8623L41.4763 51.4531L50.2636 58.1879L68.9842 72.7209L93.4357 90.6804L97.0015 93.6343L98.4374 92.6652L98.6571 91.9801L97.0015 89.2625L83.757 65.2772L69.621 40.8192L63.2534 30.6579L61.5978 24.632C60.9565 22.1032 60.579 20.0111 60.579 17.4246L67.8381 7.49965L71.9133 6.19995L81.7193 7.49965L85.7946 11.0443L91.9074 24.9865L101.714 46.8451L116.996 76.62L121.453 85.4816L123.873 93.6343L124.764 96.1155H126.292V94.6976L127.566 77.9197L129.858 57.3608L132.15 30.8942L132.915 23.4505L136.608 14.4708L143.994 9.62643L149.725 12.344L154.437 19.0788L153.8 23.4505L150.998 41.6463L145.522 70.1215L141.957 89.2625H143.994L146.414 86.7813L156.093 74.0206L172.266 53.698L179.398 45.6635L187.803 36.802L193.152 32.5484H203.34L210.726 43.6549L207.415 55.1159L196.972 68.3492L188.312 79.5739L175.896 96.2095L168.191 109.585L168.882 110.689L170.738 110.53L198.755 104.504L213.91 101.787L231.994 98.7149L240.144 102.496L241.036 106.395L237.852 114.311L218.495 119.037L195.826 123.645L162.07 131.592L161.696 131.893L162.137 132.547L177.36 133.925L183.855 134.279H199.774L229.447 136.524L237.215 141.605L241.8 147.867L241.036 152.711L229.065 158.737L213.019 154.956L175.45 145.977L162.587 142.787H160.805V143.85L171.502 154.366L191.242 172.089L215.82 195.011L217.094 200.682L213.91 205.172L210.599 204.699L188.949 188.394L180.544 181.069L161.696 165.118H160.422V166.772L164.752 173.152L187.803 207.771L188.949 218.405L187.294 221.832L181.308 223.959L174.813 222.777L161.187 203.754L147.305 182.486L136.098 163.345L134.745 164.2L128.075 235.42L125.019 239.082L117.887 241.8L111.902 237.31L108.718 229.984L111.902 215.452L115.722 196.547L118.779 181.541L121.58 162.873L123.291 156.636L123.14 156.219L121.773 156.449L107.699 175.752L86.304 204.699L69.3663 222.777L65.291 224.431L58.2867 220.768L58.9235 214.27L62.8713 208.48L86.304 178.705L100.44 160.155L109.551 149.507L109.462 147.967L108.959 147.924L46.6977 188.512L35.6182 189.93L30.7788 185.44L31.4156 178.115L33.7079 175.752L52.4285 162.873Z';

const MARBLES_TRAY_DATA =
  'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAACAAAAAgCAYAAABzenr0AAADOElEQVR4nLWXS4iNYRjHf99lKON+KVIjmhIWFkRDMnZikoUFodjIUqOwt5AUO5QsJLeFBRmyQcqCKYyVrF0a11zimHHm6J3+z/Scz3fmfMec+dfbd3nf97k/7/O8Uak0QEFEQKznkEZ2PgEqmgvPukgLMg+EyxqGFmCy3n8Cv4E/mT11BUnrMI5FoKz3dcBGoANoA6Zr3TfgDdAL3AXuAyVHI2utEUSjuMC0DtgDHACWUwyvgLPAaVnG0yokQCpztgPngE79D5oMyt+pnshKNmKNgD5gH/DE0awrQKqFgel1YKa+Kxmmo8GCNJUFggWv5gkRZzYmWrAe6HHMYwVdYP5Igo2GWMyC2ScCV4DtopXUEiCW1AuBG8AkF3xh3AE2yDLbgDPa949ZMwqZNS4Bq0UzqWWBgIvANEc4rDkEbAIeuP9T9YwKZlJ4XgZa9R15AVJJuQtYKyZ2sBwFTmhdsM5x4DGwU4SqTFoD5tpFQLd4JRaEpkEQ5gWwRItblNerNL9MOT5f3yNaFMSQ1n9Sdn0N3+bfQGwNsDSj1RFtmgPcFvMBR6wRWIzNBrrMMrFzQ5eYD+rfPeCh5g7r5AtzE2rEThHYWbHFfqTuhOqQVqZZyQVcl/fbGGDFbIXFReoOjDYnVEVRf0sFZ/F/+DwPtn+uXNFvxWiKUs8W2cLNejaDuUerCll/msPUw9wzVtPnoeoc+AF817uv38k4Mf+lEo4FRUit1zkCNBtG+z3wwQQwN/S6NBkvWIfUp5ROfLfS4/q+8UQkXsPvkTuKwwHzEljgikczUXHx1i43RHYMJ2ocTrmut9koi/Z5MR/uoCN1RJaGIR6eqvBU1e0xwmrHR9WbzxZvceagCdLsdn1fMyxh94RAb6+EiMwlsVtoGj+TEJaiud1sQfjesFvBV9Uhx5kNZS2+BuxwQllT2ojW1kuG/QcVX7745QqANqbqYjuVGdYN2+3I8tmPIc1ZNxX2vAW2AicbacsNZqpWabAfmEcxfAEuAMdcxDd0MTH4jTNUHUOZXilh/N2wH3iutu0m8C6HRsMC4E5HTyQQneXuhqGQhV7PEyt0OS0igBfErt+1NArzta7vufgLDNX7+0CjwW4AAAAASUVORK5CYII=';

let CVB = '0 0 24 24';
{
  const s = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  s.setAttribute('width', '10');
  s.setAttribute('height', '10');
  s.style.cssText = 'position:absolute;left:-99px;top:0';
  s.innerHTML = `<path d="${CLAUDE_D}"/>`;
  document.body.appendChild(s);
  const b = (s.firstChild as SVGPathElement).getBBox();
  const m = Math.max(b.width, b.height);
  CVB = `${b.x - (m - b.width) / 2} ${b.y - (m - b.height) / 2} ${m} ${m}`;
  s.remove();
}

const logo = (fill: string, cls = 'g') =>
  `<svg class="${cls}" viewBox="${CVB}"><path d="${CLAUDE_D}" fill="${fill}"/></svg>`;

const G = {
  cal: '<svg class="g" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4"><rect x="2.5" y="3.5" width="11" height="10" rx="2.6"/><path d="M2.5 6.9h11M5.6 2v3M10.4 2v3"/></svg>',
  note: '<svg class="g" viewBox="0 0 16 16"><path d="M6 11.7V4l7-1.7v7.6" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round"/><circle cx="4.4" cy="11.8" r="1.9" fill="currentColor"/><circle cx="11.4" cy="9.9" r="1.9" fill="currentColor"/></svg>',
  chart:
    '<svg class="g" viewBox="0 0 16 16" fill="currentColor"><rect x="2" y="9" width="3" height="5" rx="1"/><rect x="6.5" y="6" width="3" height="8" rx="1"/><rect x="11" y="3" width="3" height="11" rx="1"/></svg>',
};

const ICON: Record<string, string> = {
  start:
    '<svg viewBox="0 0 24 24"><defs><linearGradient id="wg" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#6ad8ff"/><stop offset="1" stop-color="#0f6fdc"/></linearGradient></defs><path fill="url(#wg)" d="M3 3h8.5v8.5H3zM12.5 3H21v8.5h-8.5zM3 12.5h8.5V21H3zM12.5 12.5H21V21h-8.5z"/></svg>',
  search:
    '<svg viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.8" stroke-linecap="round"><circle cx="10.5" cy="10.5" r="5.8"/><path d="M15 15l4.5 4.5"/></svg>',
  claude: logo('#D97757', ''),
  web: '<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="9.5" fill="#1d7fe0"/><path d="M12 2.5c3.2 3.2 3.2 15.8 0 19M12 2.5c-3.2 3.2-3.2 15.8 0 19M2.5 12h19M4.3 7h15.4M4.3 17h15.4" stroke="#bfe6ff" stroke-width="1.1" fill="none"/></svg>',
  files:
    '<svg viewBox="0 0 24 24"><path d="M2.5 6.5a2 2 0 0 1 2-2h4.6l2 2h8.4a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2h-15a2 2 0 0 1-2-2z" fill="#e3a234"/><path d="M2.5 9.6h19v7.9a2 2 0 0 1-2 2h-15a2 2 0 0 1-2-2z" fill="#ffd25e"/></svg>',
  term: '<svg viewBox="0 0 24 24"><rect x="2.5" y="4" width="19" height="16" rx="3" fill="#2a2d35" stroke="#5c6474"/><path d="M6.5 9.5l3 2.5-3 2.5M11.5 15h6" stroke="#fff" stroke-width="1.7" fill="none" stroke-linecap="round" stroke-linejoin="round"/></svg>',
};

const tbApps = document.getElementById('tb-apps')!;
tbApps.innerHTML = [
  ['start', ''],
  ['search', ''],
  ['claude', 'act'],
  ['web', 'run'],
  ['files', ''],
  ['term', 'run'],
]
  .map(([id, cls]) => `<div class="ic ${cls}">${ICON[id]}</div>`)
  .join('');

const tbTray = document.getElementById('tb-tray')!;
tbTray.innerHTML = `
  <span class="tg">
    <svg viewBox="0 0 16 16"><path d="M4 10l4-4 4 4" fill="none" stroke="#fff" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/></svg>
    <img src="${MARBLES_TRAY_DATA}" alt="">
  </span>
  <span class="tg">
    <svg viewBox="0 0 16 16"><path d="M1.8 6.2a9 9 0 0 1 12.4 0M4 8.6a6 6 0 0 1 8 0M6.2 11a3 3 0 0 1 3.6 0" stroke="#fff" stroke-width="1.3" fill="none" stroke-linecap="round"/><circle cx="8" cy="13.2" r="1" fill="#fff"/></svg>
    <svg viewBox="0 0 16 16"><path d="M2.5 6h2.5l3.5-3v10l-3.5-3H2.5z" fill="none" stroke="#fff" stroke-width="1.2" stroke-linejoin="round"/><path d="M11 5.5a3.5 3.5 0 0 1 0 5M12.8 3.8a6 6 0 0 1 0 8.4" stroke="#fff" stroke-width="1.2" fill="none" stroke-linecap="round"/></svg>
    <svg viewBox="0 0 16 16"><rect x="1.5" y="4.5" width="11.5" height="7" rx="1.6" stroke="#fff" fill="none" stroke-width="1.1"/><rect x="3" y="6" width="7" height="4" rx=".6" fill="#fff"/><path d="M14.3 6.6v2.8" stroke="#fff" stroke-width="1.2" stroke-linecap="round"/></svg>
  </span>
  <span class="clk"><span>14:32</span><span>05/12/2026</span></span>
`;

document.getElementById('card-logo')!.innerHTML = logo('var(--claude)');
document.getElementById('sales-card-icon')!.innerHTML = G.chart;
document.getElementById('tl-think-spin')!.innerHTML = logo('var(--claude)', '');

// Layout constants (1920x1080 space)
const BAR_TOP = 1032;
const BAR_MID = 1056;
const STEM_H = 32;
const PAD = 14;
const K = 16;
const HEAD_R = 22;
const SINK_B = BAR_MID + 8;
const RISE_B = BAR_TOP - 8;

const clamp = (v: number, a: number, b: number) => Math.min(b, Math.max(a, v));
const lerp = (a: number, b: number, t: number) => a + (b - a) * t;
const smoothstep = (e0: number, e1: number, x: number) => {
  const t = clamp((x - e0) / (e1 - e0), 0, 1);
  return t * t * (3 - 2 * t);
};
const cubicEaseInOut = (p: number) => (p < 0.5 ? 4 * p * p * p : 1 - Math.pow(-2 * p + 2, 3) / 2);

class Spring {
  x: number;
  v = 0;
  t: number;
  r: number;
  d: number;
  constructor(x: number, r = 0.42, d = 0.82) {
    this.x = x;
    this.t = x;
    this.r = r;
    this.d = d;
  }
  to(t: number, r?: number, d?: number) {
    this.t = t;
    if (r !== undefined) this.r = r;
    if (d !== undefined) this.d = d;
  }
  step(dt: number) {
    const r = Math.max(0.05, this.r * 0.72);
    const k = ((2 * Math.PI) / r) ** 2;
    const c = (4 * Math.PI * this.d) / r;
    const a = -k * (this.x - this.t) - c * this.v;
    this.v += a * dt;
    this.x += this.v * dt;
  }
}

const dayStem = document.getElementById('day-stem')!;
const btcStem = document.getElementById('btc-stem')!;
const musicStem = document.getElementById('music-stem')!;
const salesStem = document.getElementById('sales-stem')!;
const claudeStem = document.getElementById('claude-stem')!;

const claudeHead = document.getElementById('claude-head')!;
const mainCard = document.querySelector('#claude-head .main') as HTMLElement;
const resultCard = document.getElementById('card-result')!;
const resPath = document.getElementById('res-path') as unknown as SVGPathElement;
const waitEl = document.getElementById('wait-el')!;
const btnAllow = document.getElementById('btn-allow')!;

const salesHead = document.getElementById('sales-head')!;
const salesCardEl = document.querySelector('#sales-head .sales-card') as HTMLElement;
const salesTotalEl = document.getElementById('sales-total')!;
const salesPctEl = document.getElementById('sales-pct')!;
const salesOrdersEl = document.getElementById('sales-orders')!;
const sparkLiveEl = document.getElementById('spark-live')!;
const s1QtyEl = document.getElementById('s1-qty')!;
const s1RevEl = document.getElementById('s1-rev')!;
const s1BarEl = document.getElementById('s1-bar')!;
const s2QtyEl = document.getElementById('s2-qty')!;
const s2RevEl = document.getElementById('s2-rev')!;

const cursorEl = document.getElementById('cursor')!;

// Terminal Act 2 DOM refs
const tlBuild = document.getElementById('tl-build')!;
const tlPromptRow = document.getElementById('tl-prompt-row')!;
const tlPromptTxt = document.getElementById('tl-prompt-txt')!;
const tlCaret = document.getElementById('tl-caret')!;
const tlThinkRow = document.getElementById('tl-think-row')!;
const tlThinkSpin = document.getElementById('tl-think-spin')!;
const tlThinkTxt = document.getElementById('tl-think-txt')!;
const tlCliRow = document.getElementById('tl-cli-row')!;
const tlCliTxt = document.getElementById('tl-cli-txt')!;
const tlDoneRow = document.getElementById('tl-done-row')!;

const USER_PROMPT = 'Build a marble showing my website sales';
const CLI_CMD = 'marbles-cli send island/sales @sales.json';

dayStem.innerHTML = `<div class="stem-inner">${G.cal}<b>Standup</b><span class="lab">12m</span><i class="sep"></i><span class="lab">London</span><b>17:32</b></div>`;
btcStem.innerHTML = `<div class="stem-inner"><span class="lab">BTC</span><b id="btc-val">$52,874 &#x25BC;</b></div>`;
musicStem.innerHTML = `<div class="stem-inner">${G.note}</div>`;
salesStem.innerHTML = `<div class="stem-inner"><span style="color:var(--done);display:inline-flex">${G.chart}</span><span class="lab">Sales</span><b id="sales-stem-val">$4,210</b></div>`;

const measureStemWidth = (el: HTMLElement) => {
  const inner = el.firstElementChild as HTMLElement;
  return Math.ceil(inner.getBoundingClientRect().width) + PAD * 2;
};

const dayW = measureStemWidth(dayStem);
const btcW = measureStemWidth(btcStem);
const salesTargetW = measureStemWidth(salesStem);
const musicW = 32;

const dayCx = 28 + dayW / 2;
const btcCx = 28 + dayW + 12 + btcW / 2;
dayStem.style.width = `${dayW}px`;
dayStem.style.transform = `translateX(${dayCx - dayW / 2}px)`;
btcStem.style.width = `${btcW}px`;
btcStem.style.transform = `translateX(${btcCx - btcW / 2}px)`;

claudeStem.innerHTML = `
  <div class="c-view" id="cv-work">${logo('var(--claude)')}<b>billing-api</b><span class="lab">working 3m</span></div>
  <div class="c-view" id="cv-needs">${logo('var(--claude)')}<b>Needs you</b><i class="pulse" id="c-pulse"></i></div>
`;
const cvWork = document.getElementById('cv-work')!;
const cvNeeds = document.getElementById('cv-needs')!;
const cPulse = document.getElementById('c-pulse')!;

const workW = Math.ceil(cvWork.getBoundingClientRect().width) + PAD * 2;
const needsW = Math.ceil(cvNeeds.getBoundingClientRect().width) + PAD * 2;

const CLAUDE_RIGHT = 1680;
const MUSIC_GAP = 12;

// WebGL2 SDF renderer (supports 3 groups: 0 = static pills, 1 = Claude, 2 = Sales)
const sdfCanvas = document.getElementById('sdf') as HTMLCanvasElement;
const SDF_Y0 = 720;
const SDF_W = 1920;
const SDF_H = 360;
const MAXS = 10;

const gl = sdfCanvas.getContext('webgl2', { premultipliedAlpha: true, antialias: false, alpha: true });
let sdfUni: Record<string, WebGLUniformLocation | null> | null = null;
const boxBuf = new Float32Array(MAXS * 4);
const rgBuf = new Float32Array(MAXS * 2);

if (gl) {
  const vs = `#version 300 es
  in vec2 p;
  void main() { gl_Position = vec4(p, 0.0, 1.0); }`;

  const fs = `#version 300 es
  precision highp float;
  uniform vec2 uSize;
  uniform vec2 uOrigin;
  uniform float uBarTop;
  uniform float uK;
  uniform vec4 uBox[${MAXS}];
  uniform vec2 uRG[${MAXS}];
  uniform int uN;
  uniform vec4 uTint;
  uniform float uTintX;
  out vec4 o;

  float rbox(vec2 p, vec2 b, float r) {
    vec2 q = abs(p) - b + r;
    return min(max(q.x, q.y), 0.0) + length(max(q, 0.0)) - r;
  }

  float smin(float a, float b, float k) {
    float h = max(k - abs(a - b), 0.0) / k;
    return min(a, b) - h * h * k * 0.25;
  }

  float field(vec2 p, out float grp) {
    float g0 = 1e4;
    float g1 = 1e4;
    float g2 = 1e4;
    for (int i = 0; i < ${MAXS}; i++) {
      if (i >= uN) break;
      float d = rbox(p - uBox[i].xy, uBox[i].zw, uRG[i].x);
      if (uRG[i].y < 0.5) g0 = min(g0, d);
      else if (uRG[i].y < 1.5) g1 = smin(g1, d, uK);
      else g2 = smin(g2, d, uK);
    }
    grp = g1 < min(g0, g2) ? 1.0 : 0.0;
    return min(g0, min(g1, g2));
  }

  float fieldOnly(vec2 p) {
    float g;
    return field(p, g);
  }

  void main() {
    vec2 p = vec2(gl_FragCoord.x, uSize.y - gl_FragCoord.y) + uOrigin;
    float grp;
    float d = field(p, grp);
    float fill = clamp(0.5 - d, 0.0, 1.0);

    float sd = fieldOnly(p - vec2(0.0, 7.0));
    float sh = exp(-max(sd, 0.0) / 11.0) * mix(0.20, 0.42, smoothstep(uBarTop + 2.0, uBarTop - 10.0, p.y));

    if (fill <= 0.0) {
      o = vec4(0.0, 0.0, 0.0, sh);
      return;
    }

    vec2 n = normalize(vec2(
      fieldOnly(p + vec2(0.75, 0.0)) - fieldOnly(p - vec2(0.75, 0.0)),
      fieldOnly(p + vec2(0.0, 0.75)) - fieldOnly(p - vec2(0.0, 0.75))
    ) + 1e-6);

    float depth = max(-d, 0.0);
    float rim = 1.0 - clamp(depth / 10.0, 0.0, 1.0);

    vec3 base = vec3(0.196, 0.196, 0.204);
    base *= 1.0 - 0.14 * clamp(n.y, 0.0, 1.0) * rim;
    base += vec3(0.045) * clamp(-n.y, 0.0, 1.0) * rim;

    float nearX = exp(-pow(max(abs(p.x - uTintX) - 20.0, 0.0) / 42.0, 2.0));
    float tw = mix(smoothstep(uBarTop - 22.0, uBarTop + 4.0, p.y) * nearX, 1.0, smoothstep(uBarTop + 2.0, uBarTop + 8.0, p.y));
    vec3 col = mix(base, uTint.rgb, grp * uTint.a * tw);

    float edge = 1.0 - smoothstep(0.0, 1.5, depth);
    vec2 ld = normalize(vec2(-0.35, -1.0));
    float spec = edge * (0.14 + 0.45 * pow(max(dot(n, ld), 0.0), 1.6));
    col = clamp(col + spec * mix(0.32, 0.18, grp * uTint.a * tw), 0.0, 1.0);

    o = vec4(col * fill, fill + sh * (1.0 - fill));
  }`;

  const sh = (type: number, src: string) => {
    const s = gl.createShader(type)!;
    gl.shaderSource(s, src);
    gl.compileShader(s);
    if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) {
      throw new Error(gl.getShaderInfoLog(s) || 'SDF shader compile failed');
    }
    return s;
  };

  const prog = gl.createProgram()!;
  gl.attachShader(prog, sh(gl.VERTEX_SHADER, vs));
  gl.attachShader(prog, sh(gl.FRAGMENT_SHADER, fs));
  gl.linkProgram(prog);
  if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) {
    throw new Error(gl.getProgramInfoLog(prog) || 'SDF link failed');
  }
  gl.useProgram(prog);

  const buf = gl.createBuffer();
  gl.bindBuffer(gl.ARRAY_BUFFER, buf);
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
  const loc = gl.getAttribLocation(prog, 'p');
  gl.enableVertexAttribArray(loc);
  gl.vertexAttribPointer(loc, 2, gl.FLOAT, false, 0, 0);

  sdfUni = {};
  for (const name of ['uSize', 'uOrigin', 'uBarTop', 'uK', 'uBox', 'uRG', 'uN', 'uTint', 'uTintX']) {
    sdfUni[name] = gl.getUniformLocation(prog, name);
  }
  gl.enable(gl.BLEND);
  gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
}

interface SimState {
  // Act 1 Claude marble + card
  w: Spring;
  bulge: Spring;
  waitTint: Spring;
  workFade: Spring;
  needsFade: Spring;
  hdW: Spring;
  hdH: Spring;
  hdB: Spring;
  cardFade: Spring;
  mainFade: Spring;
  resFade: Spring;
  resCheck: Spring;
  btnPress: Spring;
  hdOn: boolean;
  hdMode: 'perm' | 'res';

  // Act 2 Sales marble + expanded card
  salesPresent: boolean;
  salesW: Spring;
  salesScale: Spring;
  salesFade: Spring;
  salesBulge: Spring;
  salesHdOn: boolean;
  salesHdW: Spring;
  salesHdH: Spring;
  salesHdB: Spring;
  salesHdFade: Spring;
}

function evalTimeline(targetT: number): SimState {
  const s: SimState = {
    w: new Spring(workW, 0.46, 0.78),
    bulge: new Spring(0, 0.30, 0.58),
    waitTint: new Spring(0, 0.36, 1.0),
    workFade: new Spring(1, 0.22, 1.0),
    needsFade: new Spring(0, 0.22, 1.0),
    hdW: new Spring(28, 0.52, 0.74),
    hdH: new Spring(20, 0.54, 0.76),
    hdB: new Spring(SINK_B, 0.36, 0.80),
    cardFade: new Spring(0, 0.28, 1.0),
    mainFade: new Spring(1, 0.16, 1.0),
    resFade: new Spring(0, 0.28, 1.0),
    resCheck: new Spring(0, 0.32, 0.92),
    btnPress: new Spring(1, 0.18, 0.85),
    hdOn: false,
    hdMode: 'perm',

    salesPresent: false,
    salesW: new Spring(0, 0.48, 0.74),
    salesScale: new Spring(0, 0.44, 0.72),
    salesFade: new Spring(0, 0.26, 1.0),
    salesBulge: new Spring(0, 0.30, 0.58),
    salesHdOn: false,
    salesHdW: new Spring(28, 0.52, 0.74),
    salesHdH: new Spring(20, 0.54, 0.76),
    salesHdB: new Spring(SINK_B, 0.36, 0.80),
    salesHdFade: new Spring(0, 0.28, 1.0),
  };

  const dt = 1 / 240;
  const steps = Math.max(0, Math.round(targetT / dt));
  let bulgeDownAt = -1;
  let salesBulgeDownAt = -1;

  for (let i = 0; i <= steps; i++) {
    const t = i * dt;

    // --- ACT 1: Claude permission ---
    if (i === Math.round(0.55 / dt)) {
      s.waitTint.to(1, 0.34, 1.0);
      s.workFade.to(0, 0.14, 1.0);
      s.needsFade.to(1, 0.24, 1.0);
      s.w.to(needsW, 0.46, 0.78);
    }
    if (i === Math.round(2.20 / dt)) {
      s.hdOn = true;
      s.hdMode = 'perm';
      s.bulge.to(4.2, 0.16, 0.8);
      bulgeDownAt = t + 0.085;
      s.hdB.to(RISE_B, 0.36, 0.80);
    }
    if (i === Math.round(2.26 / dt)) {
      s.hdW.to(376, 0.52, 0.74);
      s.hdH.to(156, 0.54, 0.76);
    }
    if (i === Math.round(2.38 / dt)) {
      s.cardFade.to(1, 0.30, 1.0);
    }
    if (i === Math.round(6.68 / dt)) {
      s.btnPress.to(0.92, 0.12, 0.9);
    }
    if (i === Math.round(6.82 / dt)) {
      s.btnPress.to(1, 0.22, 0.7);
    }
    if (i === Math.round(6.86 / dt)) {
      s.mainFade.to(0, 0.14, 1.0);
    }
    if (i === Math.round(6.98 / dt)) {
      s.hdMode = 'res';
      s.hdW.to(340, 0.48, 0.76);
      s.hdH.to(64, 0.48, 0.78);
    }
    if (i === Math.round(7.10 / dt)) {
      s.resFade.to(1, 0.26, 1.0);
      s.resCheck.to(1, 0.30, 0.95);
      s.waitTint.to(0, 0.42, 1.0);
      s.needsFade.to(0, 0.14, 1.0);
      s.workFade.to(1, 0.24, 1.0);
      s.w.to(workW, 0.46, 0.78);
    }
    if (i === Math.round(8.55 / dt)) {
      s.cardFade.to(0, 0.14, 1.0);
      s.resFade.to(0, 0.14, 1.0);
    }
    if (i === Math.round(8.62 / dt)) {
      s.hdW.to(28, 0.38, 0.88);
      s.hdH.to(20, 0.38, 0.88);
    }
    if (i === Math.round(8.75 / dt)) {
      s.hdB.to(SINK_B, 0.30, 0.92);
    }
    if (i === Math.round(8.98 / dt)) {
      s.bulge.to(3.2, 0.16, 0.8);
      bulgeDownAt = t + 0.085;
    }

    // --- ACT 2: Sales marble springs in & expands on mouseover ---
    if (i === Math.round(13.25 / dt)) {
      s.salesPresent = true;
      s.salesW.to(salesTargetW, 0.48, 0.72);
      s.salesScale.to(1, 0.44, 0.70);
      s.salesFade.to(1, 0.28, 1.0);
    }
    if (i === Math.round(14.85 / dt)) {
      s.salesHdOn = true;
      s.salesBulge.to(4.0, 0.16, 0.8);
      salesBulgeDownAt = t + 0.085;
      s.salesHdB.to(RISE_B, 0.36, 0.80);
    }
    if (i === Math.round(14.91 / dt)) {
      s.salesHdW.to(388, 0.52, 0.74);
      s.salesHdH.to(214, 0.54, 0.76);
    }
    if (i === Math.round(15.05 / dt)) {
      s.salesHdFade.to(1, 0.30, 1.0);
    }
    if (i === Math.round(18.55 / dt)) {
      s.salesHdFade.to(0, 0.14, 1.0);
    }
    if (i === Math.round(18.62 / dt)) {
      s.salesHdW.to(28, 0.38, 0.88);
      s.salesHdH.to(20, 0.38, 0.88);
    }
    if (i === Math.round(18.74 / dt)) {
      s.salesHdB.to(SINK_B, 0.30, 0.92);
    }
    if (i === Math.round(18.96 / dt)) {
      s.salesBulge.to(3.2, 0.16, 0.8);
      salesBulgeDownAt = t + 0.085;
    }

    if (bulgeDownAt > 0 && t >= bulgeDownAt) {
      s.bulge.to(0, 0.48, 0.44);
      bulgeDownAt = -1;
    }
    if (salesBulgeDownAt > 0 && t >= salesBulgeDownAt) {
      s.salesBulge.to(0, 0.48, 0.44);
      salesBulgeDownAt = -1;
    }

    s.w.step(dt);
    s.bulge.step(dt);
    s.waitTint.step(dt);
    s.workFade.step(dt);
    s.needsFade.step(dt);
    s.hdW.step(dt);
    s.hdH.step(dt);
    s.hdB.step(dt);
    s.cardFade.step(dt);
    s.mainFade.step(dt);
    s.resFade.step(dt);
    s.resCheck.step(dt);
    s.btnPress.step(dt);

    s.salesW.step(dt);
    s.salesScale.step(dt);
    s.salesFade.step(dt);
    s.salesBulge.step(dt);
    s.salesHdW.step(dt);
    s.salesHdH.step(dt);
    s.salesHdB.step(dt);
    s.salesHdFade.step(dt);
  }

  if (targetT > 9.35 && Math.abs(s.hdB.x - SINK_B) < 0.25) s.hdOn = false;
  if (targetT > 19.35 && Math.abs(s.salesHdB.x - SINK_B) < 0.25) s.salesHdOn = false;
  return s;
}

function seek(t: number) {
  const s = evalTimeline(t);

  // Subtle BTC price tick
  const btcVal = document.getElementById('btc-val')!;
  btcVal.textContent = t >= 4.2 && t < 16.5 ? '$52,911 \u25B2' : '$52,874 \u25BC';

  // --- Claude Terminal updates across Act 1 -> Act 2 ---
  if (t >= 7.1) {
    tlBuild.className = 'tl ok';
    tlBuild.innerHTML = '&#x2713; cargo build --release finished in 4.2s';
  } else {
    tlBuild.className = 'tl';
    tlBuild.innerHTML = '<span class="tp">&#x276F;</span> Running <span class="mono-hi">cargo build --release</span>...';
  }

  // Prompt typing: 9.75s -> 11.25s
  if (t < 9.7) {
    tlPromptRow.style.opacity = '0';
  } else {
    tlPromptRow.style.opacity = smoothstep(9.7, 9.88, t).toFixed(3);
    const pChars = Math.floor(clamp((t - 9.82) / 1.38, 0, 1) * USER_PROMPT.length);
    tlPromptTxt.textContent = USER_PROMPT.slice(0, pChars);
    const caretOn = t < 11.45 && Math.floor(t * 2.5) % 2 === 0;
    tlCaret.style.opacity = caretOn ? '1' : '0';
  }

  // Claude thinking: 11.40s -> 13.20s
  if (t < 11.4) {
    tlThinkRow.style.opacity = '0';
  } else {
    tlThinkRow.style.opacity = smoothstep(11.4, 11.62, t).toFixed(3);
    tlThinkSpin.style.transform = `rotate(${((t - 11.4) * 140).toFixed(1)}deg)`;
    tlThinkTxt.textContent =
      t < 12.25
        ? 'Reading GUIDELINES.md · connecting store metrics...'
        : 'Shaping Website sales marble & live top sellers...';
  }

  // CLI command typed: 12.35s -> 13.15s
  if (t < 12.35) {
    tlCliRow.style.opacity = '0';
  } else {
    tlCliRow.style.opacity = smoothstep(12.35, 12.52, t).toFixed(3);
    const cChars = Math.floor(clamp((t - 12.42) / 0.7, 0, 1) * CLI_CMD.length);
    tlCliTxt.textContent = CLI_CMD.slice(0, cChars);
  }

  // CLI ok confirmation: 13.22s+
  tlDoneRow.style.opacity = t >= 13.22 ? smoothstep(13.22, 13.42, t).toFixed(3) : '0';

  // --- Taskbar stems layout ---
  const cw = s.w.x;
  const claudeCx = CLAUDE_RIGHT - cw / 2;
  const claudeLeft = claudeCx - cw / 2;

  const sw = s.salesW.x;
  const salesSlot = s.salesPresent ? sw + MUSIC_GAP : 0;
  const salesCx = claudeLeft - MUSIC_GAP - sw / 2;
  const musicCx = claudeLeft - salesSlot - MUSIC_GAP - musicW / 2;

  musicStem.style.width = `${musicW}px`;
  musicStem.style.transform = `translateX(${musicCx - musicW / 2}px)`;

  if (!s.salesPresent || sw < 2) {
    salesStem.style.opacity = '0';
    salesStem.style.visibility = 'hidden';
  } else {
    salesStem.style.visibility = 'visible';
    salesStem.style.width = `${sw}px`;
    salesStem.style.transform = `translateX(${salesCx - sw / 2}px) scale(${clamp(s.salesScale.x, 0.3, 1.15).toFixed(3)})`;
    salesStem.style.opacity = clamp(s.salesFade.x, 0, 1).toFixed(3);
  }

  claudeStem.style.width = `${cw}px`;
  claudeStem.style.transform = `translateX(${claudeCx - cw / 2}px)`;
  claudeStem.dataset.tint = s.waitTint.x > 0.45 ? 'wait' : '';

  // Crossfade views inside Claude stem
  const wf = clamp(s.workFade.x, 0, 1);
  const nf = clamp(s.needsFade.x, 0, 1);
  cvWork.style.opacity = wf.toFixed(3);
  cvWork.style.filter = wf > 0.98 ? 'none' : `blur(${((1 - wf) * 4).toFixed(2)}px)`;
  cvWork.style.transform = `translate(-50%, -50%) scale(${(0.92 + 0.08 * wf).toFixed(3)})`;

  cvNeeds.style.opacity = nf.toFixed(3);
  cvNeeds.style.filter = nf > 0.98 ? 'none' : `blur(${((1 - nf) * 4).toFixed(2)}px)`;
  cvNeeds.style.transform = `translate(-50%, -50%) scale(${(0.92 + 0.08 * nf).toFixed(3)})`;

  const pulsePhase = Math.max(0, t - 0.55) * Math.PI * 2.5;
  cPulse.style.transform = `scale(${(0.74 + 0.26 * (0.5 + 0.5 * Math.cos(pulsePhase))).toFixed(3)})`;
  cPulse.style.opacity = (0.42 + 0.58 * (0.5 + 0.5 * Math.cos(pulsePhase))).toFixed(3);

  waitEl.textContent = `0:${String(Math.max(0, Math.floor(t - 2.2))).padStart(2, '0')}`;

  // --- Live animated sales data (15.4s -> 18.2s) ---
  const salesProg =
    0.34 * smoothstep(15.4, 15.95, t) +
    0.33 * smoothstep(16.35, 16.9, t) +
    0.33 * smoothstep(17.3, 17.85, t);

  const totalRev = Math.round(lerp(4210, 4486, salesProg));
  const revFmt = `$${totalRev.toLocaleString('en-US')}`;
  document.getElementById('sales-stem-val')!.textContent = revFmt;
  salesTotalEl.textContent = revFmt;
  salesPctEl.textContent = `+${lerp(18.4, 21.6, salesProg).toFixed(1)}%`;
  salesOrdersEl.textContent = `${Math.round(lerp(64, 68, salesProg))} orders today`;
  sparkLiveEl.style.height = `${lerp(52, 96, salesProg).toFixed(1)}%`;

  const s1Qty = Math.round(lerp(24, 27, salesProg));
  s1QtyEl.textContent = `${s1Qty} sold`;
  s1RevEl.textContent = `$${(s1Qty * 60).toLocaleString('en-US')}`;
  s1BarEl.style.width = `${lerp(72, 93, salesProg).toFixed(1)}%`;

  const s2Qty = t >= 16.6 ? 20 : 19;
  s2QtyEl.textContent = `${s2Qty} sold`;
  s2RevEl.textContent = `$${(s2Qty * 67).toLocaleString('en-US')}`;

  // --- Act 1 Claude head card ---
  const hw = s.hdW.x;
  const hh = s.hdH.x;
  const targetW = s.hdMode === 'perm' ? 376 : 340;
  const targetH = s.hdMode === 'perm' ? 156 : 64;
  const cardCx = clamp(claudeCx, targetW / 2 + 12, SCREEN_W - 12 - targetW / 2);
  const p = clamp((hw - 28) / Math.max(1, targetW - 28), 0, 1);
  const hdCx = claudeCx + (cardCx - claudeCx) * p;
  const hdCy = s.hdB.x - hh / 2;

  if (!s.hdOn) {
    claudeHead.style.visibility = 'hidden';
  } else {
    const f = clamp(s.cardFade.x, 0, 1);
    const sc = 0.94 + 0.06 * f;
    const ix = Math.max(0, (targetW - hw / sc) / 2);
    const iy = Math.max(0, (targetH - hh / sc) / 2);
    claudeHead.style.visibility = 'visible';
    claudeHead.style.width = `${targetW}px`;
    claudeHead.style.height = `${targetH}px`;
    claudeHead.style.transform = `translate(${(hdCx - targetW / 2).toFixed(2)}px, ${(hdCy - targetH / 2).toFixed(2)}px) scale(${sc.toFixed(4)})`;
    claudeHead.style.opacity = f.toFixed(3);
    claudeHead.style.filter = f > 0.985 ? 'none' : `blur(${((1 - f) * 6).toFixed(2)}px)`;
    claudeHead.style.clipPath = `inset(${iy.toFixed(2)}px ${ix.toFixed(2)}px round ${(Math.min(HEAD_R, hh / 2) / sc).toFixed(2)}px)`;

    const mf = clamp(s.mainFade.x, 0, 1);
    mainCard.style.opacity = mf.toFixed(3);
    mainCard.style.display = mf < 0.01 ? 'none' : 'flex';

    const rf = clamp(s.resFade.x, 0, 1);
    resultCard.style.opacity = rf.toFixed(3);
    resultCard.style.transform = `scale(${(0.95 + 0.05 * rf).toFixed(4)})`;
    resultCard.style.filter = rf > 0.98 ? 'none' : `blur(${((1 - rf) * 5).toFixed(2)}px)`;

    resPath.style.strokeDashoffset = (1 - clamp(s.resCheck.x, 0, 1)).toFixed(3);
    btnAllow.classList.toggle('hover', t >= 6.45 && t <= 7.05);
    btnAllow.style.transform = `scale(${s.btnPress.x.toFixed(4)})`;
  }

  // --- Act 2 Website sales head card ---
  const shw = s.salesHdW.x;
  const shh = s.salesHdH.x;
  const sTargetW = 388;
  const sTargetH = 214;
  const sCardCx = clamp(salesCx, sTargetW / 2 + 12, SCREEN_W - 12 - sTargetW / 2);
  const sp = clamp((shw - 28) / Math.max(1, sTargetW - 28), 0, 1);
  const shdCx = salesCx + (sCardCx - salesCx) * sp;
  const shdCy = s.salesHdB.x - shh / 2;

  if (!s.salesHdOn) {
    salesHead.style.visibility = 'hidden';
  } else {
    const sf = clamp(s.salesHdFade.x, 0, 1);
    const ssc = 0.94 + 0.06 * sf;
    const six = Math.max(0, (sTargetW - shw / ssc) / 2);
    const siy = Math.max(0, (sTargetH - shh / ssc) / 2);
    salesHead.style.visibility = 'visible';
    salesHead.style.width = `${sTargetW}px`;
    salesHead.style.height = `${sTargetH}px`;
    salesHead.style.transform = `translate(${(shdCx - sTargetW / 2).toFixed(2)}px, ${(shdCy - sTargetH / 2).toFixed(2)}px) scale(${ssc.toFixed(4)})`;
    salesHead.style.opacity = sf.toFixed(3);
    salesHead.style.filter = sf > 0.985 ? 'none' : `blur(${((1 - sf) * 6).toFixed(2)}px)`;
    salesHead.style.clipPath = `inset(${siy.toFixed(2)}px ${six.toFixed(2)}px round ${(Math.min(HEAD_R, shh / 2) / ssc).toFixed(2)}px)`;
    salesCardEl.style.opacity = '1';
  }

  // --- Unified pointer cursor across Act 1 (Allow click) and Act 2 (Sales hover) ---
  if (t >= 5.7 && t <= 8.1) {
    const allowX = 1754;
    const allowY = 993;
    const curStartX = 1865;
    const curStartY = 825;
    const enterOp = smoothstep(5.7, 5.95, t);
    const exitOp = 1 - smoothstep(7.55, 8.05, t);
    const moveP = cubicEaseInOut(clamp((t - 5.75) / 0.9, 0, 1));
    const exitP = smoothstep(7.25, 8.05, t);
    const cx = curStartX + (allowX - curStartX) * moveP + 38 * exitP;
    const cy = curStartY + (allowY - curStartY) * moveP - 24 * exitP;
    const tap = t >= 6.66 && t <= 6.94 ? 1 - 0.16 * Math.sin(((t - 6.66) / 0.28) * Math.PI) : 1;
    cursorEl.style.opacity = (enterOp * exitOp).toFixed(3);
    cursorEl.style.transform = `translate(${cx.toFixed(2)}px, ${cy.toFixed(2)}px) scale(${tap.toFixed(3)})`;
  } else if (t >= 14.05 && t <= 18.85) {
    const hoverX = salesCx + 8;
    const hoverY = 1056;
    const startX = salesCx + 150;
    const startY = 900;
    const enterOp = smoothstep(14.05, 14.3, t);
    const exitOp = 1 - smoothstep(18.2, 18.75, t);
    const moveP = cubicEaseInOut(clamp((t - 14.1) / 0.72, 0, 1));
    const exitP = smoothstep(18.1, 18.75, t);
    const cx = startX + (hoverX - startX) * moveP + 46 * exitP;
    const cy = startY + (hoverY - startY) * moveP - 34 * exitP;
    cursorEl.style.opacity = (enterOp * exitOp).toFixed(3);
    cursorEl.style.transform = `translate(${cx.toFixed(2)}px, ${cy.toFixed(2)}px) scale(1)`;
  } else {
    cursorEl.style.opacity = '0';
  }

  // --- Draw WebGL2 SDF shapes ---
  const shapes: Array<[number, number, number, number, number, number]> = [
    [dayCx, BAR_MID, dayW / 2, STEM_H / 2, STEM_H / 2, 0],
    [btcCx, BAR_MID, btcW / 2, STEM_H / 2, STEM_H / 2, 0],
    [musicCx, BAR_MID, musicW / 2, STEM_H / 2, STEM_H / 2, 0],
  ];

  // Group 1: Claude stem + rising head
  const g = s.bulge.x;
  const stemHalf = STEM_H / 2 + g * 0.72;
  shapes.push([claudeCx, BAR_MID, cw / 2 + g * 1.4, stemHalf, stemHalf, 1]);

  if (s.hdOn) {
    const r = Math.min(HEAD_R, hh / 2, hw / 2);
    shapes.push([hdCx, hdCy, hw / 2, hh / 2, r, 1]);
    const stemTop = BAR_MID - stemHalf;
    const gap = stemTop - s.hdB.x;
    const nw = Math.min(44, hw - 8, cw - 30);
    if (gap > 1 && nw > 4) {
      shapes.push([claudeCx, (stemTop + s.hdB.x) / 2, nw / 2, gap / 2 + 5, Math.min(nw / 2, 8), 1]);
    }
  }

  // Group 2: Sales stem + rising head
  if (s.salesPresent && sw > 4) {
    const sg = s.salesBulge.x;
    const scScale = clamp(s.salesScale.x, 0.25, 1.12);
    const sHalf = (STEM_H / 2) * scScale + sg * 0.72;
    shapes.push([salesCx, BAR_MID, (sw / 2) * scScale + sg * 1.4, sHalf, sHalf, 2]);

    if (s.salesHdOn) {
      const sr = Math.min(HEAD_R, shh / 2, shw / 2);
      shapes.push([shdCx, shdCy, shw / 2, shh / 2, sr, 2]);
      const sStemTop = BAR_MID - sHalf;
      const sGap = sStemTop - s.salesHdB.x;
      const snw = Math.min(44, shw - 8, sw - 30);
      if (sGap > 1 && snw > 4) {
        shapes.push([salesCx, (sStemTop + s.salesHdB.x) / 2, snw / 2, sGap / 2 + 5, Math.min(snw / 2, 8), 2]);
      }
    }
  }

  if (gl && sdfUni) {
    shapes.slice(0, MAXS).forEach((sh, idx) => {
      boxBuf.set([sh[0], sh[1], sh[2], sh[3]], idx * 4);
      rgBuf.set([sh[4], sh[5]], idx * 2);
    });
    gl.viewport(0, 0, SDF_W, SDF_H);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    gl.uniform2f(sdfUni.uSize, SDF_W, SDF_H);
    gl.uniform2f(sdfUni.uOrigin, 0, SDF_Y0);
    gl.uniform1f(sdfUni.uBarTop, BAR_TOP);
    gl.uniform1f(sdfUni.uK, K);
    gl.uniform4fv(sdfUni.uBox, boxBuf);
    gl.uniform2fv(sdfUni.uRG, rgBuf);
    gl.uniform1i(sdfUni.uN, Math.min(shapes.length, MAXS));
    gl.uniform4f(sdfUni.uTint, 1.0, 0.831, 0.361, clamp(s.waitTint.x, 0, 1) * 0.96);
    gl.uniform1f(sdfUni.uTintX, claudeCx);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  }
}

declare global {
  interface Window {
    __seek: (t: number) => void;
    __hasWebGL2: boolean;
    __meta: {
      width: number;
      height: number;
      workW: number;
      needsW: number;
      salesW: number;
      salesCx: number;
      claudeRight: number;
      allowBox: { x: number; y: number };
    };
  }
}

window.__hasWebGL2 = Boolean(gl && sdfUni);
window.__seek = seek;

// Measure exact runtime layout
seek(16.0);
const ab = btnAllow.getBoundingClientRect();
const claudeLeftFinal = CLAUDE_RIGHT - workW;
const salesCxFinal = Math.round(claudeLeftFinal - MUSIC_GAP - salesTargetW / 2);

window.__meta = {
  width: SCREEN_W,
  height: SCREEN_H,
  workW,
  needsW,
  salesW: salesTargetW,
  salesCx: salesCxFinal,
  claudeRight: CLAUDE_RIGHT,
  allowBox: {
    x: Math.round(ab.left + ab.width / 2),
    y: Math.round(ab.top + ab.height / 2),
  },
};

const params = new URLSearchParams(location.search);
const initT = parseFloat(params.get('t') ?? '0');
seek(Number.isFinite(initT) ? initT : 0);
