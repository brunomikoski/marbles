export const SCREEN_W = 1920;
export const SCREEN_H = 1080;

export const TWIN_DURATION = 20.6;
export const TWIN_FPS = 30;
export const TWIN_FRAMES = Math.round(TWIN_DURATION * TWIN_FPS); // 618

// World dimensions of the 3D screen slab resting at y = 0 on the studio floor.
export const SLAB_W = 16.0;
export const SLAB_H = 9.0; // 16:9 exact aspect

export interface UVPoint {
  u: number;
  v: number;
}

/** Convert normalized screen UV (u: 0..1 left->right, v: 0..1 top->bottom) to 3D world coords. */
export function uvToWorld(u: number, v: number, y = 0.01): [number, number, number] {
  const x = (u - 0.5) * SLAB_W;
  const z = (v - 0.5) * SLAB_H;
  return [x, y, z];
}

// Act 1 hero anchors in normalized screen UV (matched to twin.ts layout).
export const MARBLE_UV: UVPoint = { u: 1616 / SCREEN_W, v: 1056 / SCREEN_H };
export const CARD_UV: UVPoint = { u: 1616 / SCREEN_W, v: 946 / SCREEN_H };
export const ALLOW_UV: UVPoint = { u: 1754 / SCREEN_W, v: 993 / SCREEN_H };

// Act 2 hero anchors: Claude terminal pane -> Sales marble -> Website sales card.
export const TERM_UV: UVPoint = { u: 445 / SCREEN_W, v: 660 / SCREEN_H };
export const SALES_UV: UVPoint = { u: 1420 / SCREEN_W, v: 1056 / SCREEN_H };
export const SALES_CARD_UV: UVPoint = { u: 1420 / SCREEN_W, v: 917 / SCREEN_H };

// Wide hero framing keeps the full taskbar + active editor comfortably in frame.
export const HERO_UV: UVPoint = { u: 0.58, v: 0.65 };
