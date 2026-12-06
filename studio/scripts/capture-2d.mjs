import fs from 'node:fs';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { FRAMES_DIR, launchWebGLBrowser, startStaticServer } from './server.mjs';

const FPS = 30;
const DURATION = 20.6;
const TOTAL_FRAMES = Math.round(FPS * DURATION); // 618

const out2d = path.join(FRAMES_DIR, '2d');
const outPreview = path.join(FRAMES_DIR, '2d-preview');
fs.mkdirSync(out2d, { recursive: true });
fs.mkdirSync(outPreview, { recursive: true });

const srv = await startStaticServer();
let browser;

try {
  let backend = 'd3d11';
  browser = await launchWebGLBrowser(backend);
  let ctx = await browser.newContext({ viewport: { width: 1920, height: 1080 }, deviceScaleFactor: 1.5 });
  let page = await ctx.newPage();
  await page.goto(`${srv.url}/twin.html`, { waitUntil: 'networkidle' });

  let hasGL = await page.evaluate(() => window.__hasWebGL2);
  if (!hasGL) {
    await browser.close();
    backend = 'swiftshader';
    console.log('D3D11 WebGL2 unavailable, falling back to SwiftShader...');
    browser = await launchWebGLBrowser(backend);
    ctx = await browser.newContext({ viewport: { width: 1920, height: 1080 }, deviceScaleFactor: 1.5 });
    page = await ctx.newPage();
    await page.goto(`${srv.url}/twin.html`, { waitUntil: 'networkidle' });
    hasGL = await page.evaluate(() => window.__hasWebGL2);
    if (!hasGL) throw new Error('WebGL2 SDF shader failed to initialize in headless Chrome.');
  }

  const meta = await page.evaluate(() => window.__meta);
  console.log(`Captured 2-Act twin metadata (${backend}):`, JSON.stringify(meta));

  const t0 = Date.now();
  for (let i = 0; i < TOTAL_FRAMES; i++) {
    const t = i / FPS;
    await page.evaluate((time) => {
      window.__seek(time);
      return new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
    }, t);

    const file = path.join(out2d, `frame_${String(i).padStart(4, '0')}.png`);
    await page.screenshot({ path: file, type: 'png' });

    if ((i + 1) % 100 === 0 || i === TOTAL_FRAMES - 1) {
      const elapsed = ((Date.now() - t0) / 1000).toFixed(1);
      console.log(`2D capture: ${i + 1}/${TOTAL_FRAMES} (${elapsed}s)`);
    }
  }

  console.log('Generating 1280x720 preview frames...');
  execFileSync(
    'ffmpeg',
    [
      '-y',
      '-loglevel', 'error',
      '-framerate', String(FPS),
      '-start_number', '0',
      '-i', path.join(out2d, 'frame_%04d.png'),
      '-vf', 'scale=1280:720:flags=lanczos',
      '-q:v', '4',
      '-start_number', '0',
      path.join(outPreview, 'frame_%04d.jpg'),
    ],
    { stdio: 'inherit' }
  );
  console.log('2D twin capture complete.');
} finally {
  if (browser) await browser.close();
  await srv.close();
}
