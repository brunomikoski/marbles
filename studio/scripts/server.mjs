import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium } from 'playwright-core';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
export const STUDIO_ROOT = path.resolve(__dirname, '..');
export const DIST_DIR = path.join(STUDIO_ROOT, 'dist');
export const FRAMES_DIR = path.join(STUDIO_ROOT, 'frames');
export const OUT_DIR = path.join(STUDIO_ROOT, 'out');

const MIME = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'application/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.json': 'application/json; charset=utf-8',
  '.png': 'image/png',
  '.jpg': 'image/jpeg',
  '.svg': 'image/svg+xml',
};

export function startStaticServer() {
  return new Promise((resolve, reject) => {
    const server = http.createServer((req, res) => {
      const reqUrl = new URL(req.url || '/', 'http://127.0.0.1');
      let cleanPath = decodeURIComponent(reqUrl.pathname);
      if (cleanPath === '/') cleanPath = '/index.html';

      let fullPath;
      if (cleanPath.startsWith('/frames/')) {
        fullPath = path.join(FRAMES_DIR, cleanPath.slice('/frames/'.length));
      } else {
        fullPath = path.join(DIST_DIR, cleanPath.slice(1));
      }

      const normalized = path.normalize(fullPath);
      if (!normalized.startsWith(DIST_DIR) && !normalized.startsWith(FRAMES_DIR)) {
        res.writeHead(403);
        res.end('Forbidden');
        return;
      }

      fs.readFile(normalized, (err, data) => {
        if (err) {
          res.writeHead(404);
          res.end('Not found');
          return;
        }
        const ext = path.extname(normalized).toLowerCase();
        res.writeHead(200, { 'Content-Type': MIME[ext] || 'application/octet-stream' });
        res.end(data);
      });
    });

    server.on('error', reject);
    server.listen(0, '127.0.0.1', () => {
      const addr = server.address();
      resolve({
        server,
        url: `http://127.0.0.1:${addr.port}`,
        close: () => new Promise((r) => server.close(() => r())),
      });
    });
  });
}

export function findBrowserExecutable() {
  const candidates = [
    process.env.CHROME_PATH,
    'C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe',
    'C:\\Program Files (x86)\\Google\\Chrome\\Application\\chrome.exe',
    'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe',
    'C:\\Program Files\\Microsoft\\Edge\\Application\\msedge.exe',
  ].filter(Boolean);

  for (const p of candidates) {
    if (fs.existsSync(p)) return p;
  }
  throw new Error('Could not find Chrome or Edge executable on this machine.');
}

export async function launchWebGLBrowser(angleBackend = 'd3d11') {
  const executablePath = findBrowserExecutable();
  const args = [
    '--headless=new',
    '--enable-webgl',
    '--ignore-gpu-blocklist',
    '--use-gl=angle',
    `--use-angle=${angleBackend}`,
    '--disable-gpu-sandbox',
  ];
  if (angleBackend === 'swiftshader') {
    args.push('--enable-unsafe-swiftshader');
  }
  return chromium.launch({ executablePath, headless: true, args });
}
