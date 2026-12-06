import { SLAB_H, SLAB_W } from './coords';

export const floorVert = /* glsl */ `
varying vec3 vWorldPos;
void main() {
  vec4 wp = modelMatrix * vec4(position, 1.0);
  vWorldPos = wp.xyz;
  gl_Position = projectionMatrix * viewMatrix * wp;
}
`;

export const floorFrag = /* glsl */ `
precision highp float;
varying vec3 vWorldPos;
uniform vec2 uSlabSize;
uniform vec3 uKeyPos;
uniform float uShowGrid;

float sdBox(vec2 p, vec2 b) {
  vec2 d = abs(p) - b;
  return length(max(d, 0.0)) + min(max(d.x, d.y), 0.0);
}

void main() {
  vec2 p = vWorldPos.xz;

  // Base dark matte studio surface
  vec3 col = vec3(0.018, 0.020, 0.026);

  // Soft Gaussian pool key light overhead
  float keyDist = length(p - uKeyPos.xz * 0.45);
  float keyPool = exp(-keyDist * keyDist / 110.0) * 0.075;
  col += vec3(0.76, 0.84, 1.0) * keyPool;

  // Analytical soft drop shadow beneath the 16x9 screen slab
  float dSlab = sdBox(p, uSlabSize * 0.5);
  float contact = exp(-max(dSlab, 0.0) * 1.45) * 0.88;
  col *= 1.0 - contact;

  // Technical studio grid (visible only in Stage View)
  if (uShowGrid > 0.01) {
    vec2 g1 = abs(fract(p - 0.5) - 0.5) / fwidth(p);
    float line1 = 1.0 - min(min(g1.x, g1.y), 1.0);
    vec2 p4 = p * 0.25;
    vec2 g4 = abs(fract(p4 - 0.5) - 0.5) / fwidth(p4);
    float line4 = 1.0 - min(min(g4.x, g4.y), 1.0);
    float fade = exp(-dot(p, p) / 480.0);
    col += vec3(0.14, 0.16, 0.20) * (line1 * 0.18 + line4 * 0.32) * fade * uShowGrid;
  }

  gl_FragColor = vec4(col, 1.0);
}
`;

export const screenVert = /* glsl */ `
varying vec2 vUv;
varying vec3 vWorldPos;
void main() {
  vUv = uv;
  vec4 wp = modelMatrix * vec4(position, 1.0);
  vWorldPos = wp.xyz;
  gl_Position = projectionMatrix * viewMatrix * wp;
}
`;

export const screenFrag = /* glsl */ `
precision highp float;
varying vec2 vUv;
varying vec3 vWorldPos;
uniform sampler2D uTex;
uniform float uSubpixel;
uniform vec3 uKeyPos;
uniform vec3 uCameraPos;

void main() {
  vec2 res = vec2(1920.0, 1080.0);
  vec2 px = vUv * res;
  vec2 f = fract(px);

  // Base crisp texture sample with subtle chromatic aberration in macro
  float ca = uSubpixel * 0.00018;
  float r = texture2D(uTex, vUv + vec2(ca, 0.0)).r;
  float g = texture2D(uTex, vUv).g;
  float b = texture2D(uTex, vUv - vec2(ca, 0.0)).b;
  vec3 texCol = vec3(r, g, b);

  // Macro LCD/OLED RGB subpixel triad mask
  float subMaskR = smoothstep(0.02, 0.12, f.x) * (1.0 - smoothstep(0.28, 0.36, f.x));
  float subMaskG = smoothstep(0.34, 0.42, f.x) * (1.0 - smoothstep(0.60, 0.68, f.x));
  float subMaskB = smoothstep(0.66, 0.74, f.x) * (1.0 - smoothstep(0.92, 0.98, f.x));
  float rowGap = smoothstep(0.03, 0.14, f.y) * (1.0 - smoothstep(0.86, 0.97, f.y));

  // Keep subpixel luminance balanced so macro shots stay rich and bright
  vec3 triad = vec3(subMaskR, subMaskG, subMaskB) * rowGap * 2.55;
  vec3 subCol = texCol * triad;
  vec3 col = mix(texCol, subCol, clamp(uSubpixel, 0.0, 1.0));

  // Subtle glass surface reflection from overhead key light
  vec3 N = vec3(0.0, 1.0, 0.0);
  vec3 L = normalize(uKeyPos - vWorldPos);
  vec3 V = normalize(uCameraPos - vWorldPos);
  vec3 H = normalize(L + V);
  float spec = pow(max(dot(N, H), 0.0), 48.0) * 0.06;
  col += vec3(0.82, 0.88, 1.0) * spec;

  // Thin dark anti-aliased edge bezel around slab perimeter
  vec2 edgeDist = min(vUv, 1.0 - vUv) * vec2(${SLAB_W.toFixed(1)}, ${SLAB_H.toFixed(1)});
  float bezel = smoothstep(0.0, 0.03, min(edgeDist.x, edgeDist.y));
  col *= mix(0.25, 1.0, bezel);

  gl_FragColor = vec4(col, 1.0);
}
`;

export const quadVert = /* glsl */ `
varying vec2 vUv;
void main() {
  vUv = uv;
  gl_Position = vec4(position.xy, 0.0, 1.0);
}
`;

export const dofFrag = /* glsl */ `
precision highp float;
varying vec2 vUv;
uniform sampler2D uColorTex;
uniform sampler2D uDepthTex;
uniform vec2 uResolution;
uniform float uNear;
uniform float uFar;
uniform float uFocusDist;
uniform float uBlur;
uniform float uMaxBlur;
uniform int uSamples;

float linearDepth(vec2 uv) {
  float z = texture2D(uDepthTex, uv).x;
  float ndc = z * 2.0 - 1.0;
  return (2.0 * uNear * uFar) / max(0.0001, (uFar + uNear - ndc * (uFar - uNear)));
}

void main() {
  vec4 center = texture2D(uColorTex, vUv);
  float d0 = linearDepth(vUv);
  float deadzone = uFocusDist * 0.045;
  float coc0 = clamp(max(0.0, abs(d0 - uFocusDist) - deadzone) * uBlur * 0.11, 0.0, uMaxBlur);

  if (coc0 < 0.0008 || uSamples <= 1) {
    gl_FragColor = center;
    return;
  }

  vec3 acc = center.rgb;
  float wSum = 1.0;
  float aspect = uResolution.x / uResolution.y;
  float golden = 2.39996323;
  float maxN = float(uSamples);
  float jitter = fract(sin(dot(vUv * uResolution, vec2(12.9898, 78.233))) * 43758.5453) * 6.2831853;

  for (int i = 1; i < 256; i++) {
    if (i >= uSamples) break;
    float fi = float(i);
    float r = sqrt((fi + 0.5) / maxN) * coc0;
    float ang = fi * golden + jitter;
    vec2 offset = vec2(cos(ang) / aspect, sin(ang)) * r;
    vec2 suv = clamp(vUv + offset, vec2(0.001), vec2(0.999));

    float ds = linearDepth(suv);
    float cocs = clamp(max(0.0, abs(ds - uFocusDist) - deadzone) * uBlur * 0.11, 0.0, uMaxBlur);
    float w = smoothstep(0.0, 0.0025, cocs + 0.0015);
    if (ds < d0 + 0.08) {
      w = max(w, 0.65);
    }
    acc += texture2D(uColorTex, suv).rgb * w;
    wSum += w;
  }

  gl_FragColor = vec4(acc / wSum, 1.0);
}
`;

export const bloomExtractFrag = /* glsl */ `
precision highp float;
varying vec2 vUv;
uniform sampler2D uTex;
void main() {
  vec3 c = texture2D(uTex, vUv).rgb;
  float lum = dot(c, vec3(0.2126, 0.7152, 0.0722));
  float mask = smoothstep(0.62, 0.98, lum);
  gl_FragColor = vec4(c * mask, 1.0);
}
`;

export const blurFrag = /* glsl */ `
precision highp float;
varying vec2 vUv;
uniform sampler2D uTex;
uniform vec2 uDir;
void main() {
  // Smooth 9-tap separable Gaussian kernel
  vec3 sum = texture2D(uTex, vUv).rgb * 0.227027;
  sum += texture2D(uTex, clamp(vUv + uDir * 1.3846, 0.001, 0.999)).rgb * 0.316216;
  sum += texture2D(uTex, clamp(vUv - uDir * 1.3846, 0.001, 0.999)).rgb * 0.316216;
  sum += texture2D(uTex, clamp(vUv + uDir * 3.2308, 0.001, 0.999)).rgb * 0.070270;
  sum += texture2D(uTex, clamp(vUv - uDir * 3.2308, 0.001, 0.999)).rgb * 0.070270;
  gl_FragColor = vec4(sum, 1.0);
}
`;

export const filmFrag = /* glsl */ `
precision highp float;
varying vec2 vUv;
uniform sampler2D uTex;
uniform sampler2D uBloomTex;
uniform vec2 uResolution;
uniform float uExposure;
uniform float uBloom;
uniform float uVignette;
uniform float uGrain;
uniform float uBlackout;
uniform float uTime;

float hash12(vec2 p) {
  vec3 p3 = fract(vec3(p.xyx) * 0.1031);
  p3 += dot(p3, p3.yzx + 33.33);
  return fract((p3.x + p3.y) * p3.z);
}

vec3 aces(vec3 x) {
  const float a = 2.51;
  const float b = 0.03;
  const float c = 2.43;
  const float d = 0.59;
  const float e = 0.14;
  return clamp((x * (a * x + b)) / (x * (c * x + d) + e), 0.0, 1.0);
}

void main() {
  vec3 col = texture2D(uTex, vUv).rgb;
  vec3 glow = texture2D(uBloomTex, vUv).rgb;
  col += glow * uBloom * 0.55;

  col *= uExposure;
  col = aces(col);

  // Subtle filmic vignette
  vec2 dv = vUv - 0.5;
  float vig = 1.0 - dot(dv, dv) * (uVignette * 1.45);
  col *= clamp(vig, 0.0, 1.0);

  // Procedural film grain (disabled during GIF render)
  if (uGrain > 0.0001) {
    float n = hash12(vUv * uResolution + fract(uTime * 17.3) * 131.0) - 0.5;
    col += n * uGrain;
  }

  col *= (1.0 - clamp(uBlackout, 0.0, 1.0));
  gl_FragColor = vec4(clamp(col, 0.0, 1.0), 1.0);
}
`;
