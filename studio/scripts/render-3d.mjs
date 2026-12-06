import fs from 'node:fs';
import path from 'node:path';
import { FRAMES_DIR, OUT_DIR, launchWebGLBrowser, startStaticServer } from './server.mjs';

const args = new Set(process.argv.slice(2));
const onlyStage = args.has('--stage-only');
const onlySamples = args.has('--samples');

const outLaunch = path.join(FRAMES_DIR, '3d-launch');
const outLoopTail = path.join(FRAMES_DIR, '3d-loop-tail');
const outExpandEdge = path.join(FRAMES_DIR, '3d-expand-edge');
const outGifLoop = path.join(FRAMES_DIR, '3d-gif-loop');
const outGifExpand = path.join(FRAMES_DIR, '3d-gif-expand');
const outSamples = path.join(FRAMES_DIR, '3d-samples');

for (const dir of [outLaunch, outLoopTail, outExpandEdge, outGifLoop, outGifExpand, outSamples, OUT_DIR]) {
  fs.mkdirSync(dir, { recursive: true });
}

const srv = await startStaticServer();
let browser;

async function openRenderPage(width, height, query) {
  const ctx = await browser.newContext({ viewport: { width, height }, deviceScaleFactor: 1 });
  const page = await ctx.newPage();
  page.on('pageerror', (e) => console.error('Page error:', e));
  await page.goto(`${srv.url}/?${query}`, { waitUntil: 'networkidle' });
  return { ctx, page };
}

try {
  let backend = 'd3d11';
  browser = await launchWebGLBrowser(backend);
  const probe = await openRenderPage(640, 360, 'render=1&mode=launch');
  const glOk = await probe.page.evaluate(() => {
    const c = document.querySelector('canvas');
    return Boolean(c && (c.getContext('webgl2') || c.getContext('webgl')));
  });
  await probe.ctx.close();
  if (!glOk) {
    await browser.close();
    backend = 'swiftshader';
    console.log('Falling back to SwiftShader for 3D render...');
    browser = await launchWebGLBrowser(backend);
  }
  console.log(`3D renderer initialized using ANGLE (${backend}).`);

  // 1. Stage View behind-the-scenes screenshot at t = 16.50s (expanded Website sales card)
  {
    const { ctx, page } = await openRenderPage(1600, 900, 'mode=launch&t=16.50');
    await page.evaluate(async () => {
      await window.__renderFrame(495, { mode: 'launch', fps: 30, stage: true, t: 16.5 });
      await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
    });
    await page.screenshot({ path: path.join(OUT_DIR, 'studio-stage.png') });
    await ctx.close();
    console.log('Saved studio/out/studio-stage.png');
  }

  if (onlySamples) {
    const { ctx, page } = await openRenderPage(1920, 1080, 'render=1&quality=final&mode=launch&fps=30');
    for (const idx of [30, 126, 202, 330, 398, 465, 535, 650]) {
      await page.evaluate(async (f) => {
        await window.__renderFrame(f, { mode: 'launch', fps: 30, nograin: false });
      }, idx);
      await page.screenshot({ path: path.join(outSamples, `sample_${String(idx).padStart(4, '0')}.png`) });
      console.log(`Saved sample_${String(idx).padStart(4, '0')}.png`);
    }
    await ctx.close();
  } else if (!onlyStage) {
    // 2. Pass A: 1920x1080 @ 30fps 2-Act Launch Cut (735 frames = 24.5s)
    {
      const { ctx, page } = await openRenderPage(1920, 1080, 'render=1&quality=final&mode=launch&fps=30');
      const t0 = Date.now();
      for (let i = 0; i < 735; i++) {
        await page.evaluate(async (idx) => {
          await window.__renderFrame(idx, { mode: 'launch', fps: 30, nograin: false });
        }, i);
        await page.screenshot({ path: path.join(outLaunch, `frame_${String(i).padStart(4, '0')}.png`) });
        if ((i + 1) % 100 === 0 || i === 734) {
          console.log(`3D Launch (1080p): ${i + 1}/735 (${((Date.now() - t0) / 1000).toFixed(1)}s)`);
        }
      }
      await ctx.close();
    }

    // 3. Act 1 Loop fade-out tail (frames 283..293 of mode=loop)
    {
      const { ctx, page } = await openRenderPage(1920, 1080, 'render=1&quality=final&mode=loop&fps=30');
      for (let i = 283; i < 294; i++) {
        await page.evaluate(async (idx) => {
          await window.__renderFrame(idx, { mode: 'loop', fps: 30, nograin: false });
        }, i);
        await page.screenshot({ path: path.join(outLoopTail, `frame_${String(i).padStart(4, '0')}.png`) });
      }
      await ctx.close();
      console.log('3D Act 1 Loop tail complete.');
    }

    // 4. Act 2 Expand fade-in/fade-out edges (frames 0..9 and 325..335 of mode=expand)
    {
      const { ctx, page } = await openRenderPage(1920, 1080, 'render=1&quality=final&mode=expand&fps=30');
      const edgeIndices = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 325, 326, 327, 328, 329, 330, 331, 332, 333, 334, 335];
      for (const i of edgeIndices) {
        await page.evaluate(async (idx) => {
          await window.__renderFrame(idx, { mode: 'expand', fps: 30, nograin: false });
        }, i);
        await page.screenshot({ path: path.join(outExpandEdge, `frame_${String(i).padStart(4, '0')}.png`) });
      }
      await ctx.close();
      console.log('3D Act 2 Expand edges complete.');
    }

    // 5. Grain-free GIF pass: Act 2 Expand (11.2s @ 24fps = 269 frames, 880x495)
    {
      const { ctx, page } = await openRenderPage(880, 495, 'render=1&quality=final&mode=expand&fps=24&nograin=1');
      const t0 = Date.now();
      for (let i = 0; i < 269; i++) {
        await page.evaluate(async (idx) => {
          await window.__renderFrame(idx, { mode: 'expand', fps: 24, nograin: true });
        }, i);
        await page.screenshot({ path: path.join(outGifExpand, `frame_${String(i).padStart(4, '0')}.png`) });
        if ((i + 1) % 90 === 0 || i === 268) {
          console.log(`3D Expand GIF pass: ${i + 1}/269 (${((Date.now() - t0) / 1000).toFixed(1)}s)`);
        }
      }
      await ctx.close();
    }

    // 6. Grain-free GIF pass: Act 1 Loop (9.8s @ 24fps = 235 frames, 880x495)
    {
      const { ctx, page } = await openRenderPage(880, 495, 'render=1&quality=final&mode=loop&fps=24&nograin=1');
      const t0 = Date.now();
      for (let i = 0; i < 235; i++) {
        await page.evaluate(async (idx) => {
          await window.__renderFrame(idx, { mode: 'loop', fps: 24, nograin: true });
        }, i);
        await page.screenshot({ path: path.join(outGifLoop, `frame_${String(i).padStart(4, '0')}.png`) });
        if ((i + 1) % 80 === 0 || i === 234) {
          console.log(`3D Act 1 GIF pass: ${i + 1}/235 (${((Date.now() - t0) / 1000).toFixed(1)}s)`);
        }
      }
      await ctx.close();
    }
  }
} finally {
  if (browser) await browser.close();
  await srv.close();
}
