import fs from 'node:fs';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { FRAMES_DIR, OUT_DIR } from './server.mjs';

fs.mkdirSync(OUT_DIR, { recursive: true });

const launchFrames = path.join(FRAMES_DIR, '3d-launch');
const loopTailFrames = path.join(FRAMES_DIR, '3d-loop-tail');
const expandEdgeFrames = path.join(FRAMES_DIR, '3d-expand-edge');
const gifLoopFrames = path.join(FRAMES_DIR, '3d-gif-loop');
const gifExpandFrames = path.join(FRAMES_DIR, '3d-gif-expand');
const audioWav = path.join(OUT_DIR, 'score-raw.wav');

// 1. Full 2-Act Launch MP4 (24.5s, 1920x1080 @ 30fps, -16 LUFS audio)
const launchMp4 = path.join(OUT_DIR, 'marbles-launch.mp4');
console.log('Encoding marbles-launch.mp4...');
execFileSync(
  'ffmpeg',
  [
    '-y',
    '-loglevel', 'warning',
    '-framerate', '30',
    '-start_number', '0',
    '-i', path.join(launchFrames, 'frame_%04d.png'),
    '-i', audioWav,
    '-c:v', 'libx264',
    '-preset', 'slow',
    '-crf', '22',
    '-maxrate', '8M',
    '-bufsize', '16M',
    '-pix_fmt', 'yuv420p',
    '-af', 'loudnorm=I=-16:TP=-1.5:LRA=11',
    '-c:a', 'aac',
    '-b:a', '192k',
    '-movflags', '+faststart',
    '-shortest',
    launchMp4,
  ],
  { stdio: 'inherit' }
);

// 2. Act 1 Loop MP4 (9.8s, 294 frames: 0..282 from launch + 283..293 from loopTail)
const loopStaging = path.join(FRAMES_DIR, '3d-loop-merged');
fs.rmSync(loopStaging, { recursive: true, force: true });
fs.mkdirSync(loopStaging, { recursive: true });
for (let i = 0; i < 294; i++) {
  const name = `frame_${String(i).padStart(4, '0')}.png`;
  const src = i >= 283 ? path.join(loopTailFrames, name) : path.join(launchFrames, name);
  fs.copyFileSync(src, path.join(loopStaging, name));
}
const loopMp4 = path.join(OUT_DIR, 'marbles-loop.mp4');
console.log('Encoding marbles-loop.mp4...');
execFileSync(
  'ffmpeg',
  [
    '-y',
    '-loglevel', 'warning',
    '-framerate', '30',
    '-start_number', '0',
    '-i', path.join(loopStaging, 'frame_%04d.png'),
    '-c:v', 'libx264',
    '-preset', 'slow',
    '-crf', '22',
    '-maxrate', '7M',
    '-bufsize', '14M',
    '-pix_fmt', 'yuv420p',
    '-an',
    '-movflags', '+faststart',
    loopMp4,
  ],
  { stdio: 'inherit' }
);
fs.rmSync(loopStaging, { recursive: true, force: true });

// 3. Act 2 Expandability MP4 (11.2s, 336 frames: edges from expandEdge + middle 10..324 from launch 292..606)
const expandStaging = path.join(FRAMES_DIR, '3d-expand-merged');
fs.rmSync(expandStaging, { recursive: true, force: true });
fs.mkdirSync(expandStaging, { recursive: true });
for (let i = 0; i < 336; i++) {
  const dst = path.join(expandStaging, `frame_${String(i).padStart(4, '0')}.png`);
  if (i < 10 || i >= 325) {
    fs.copyFileSync(path.join(expandEdgeFrames, `frame_${String(i).padStart(4, '0')}.png`), dst);
  } else {
    fs.copyFileSync(path.join(launchFrames, `frame_${String(282 + i).padStart(4, '0')}.png`), dst);
  }
}
const expandMp4 = path.join(OUT_DIR, 'marbles-expand.mp4');
console.log('Encoding marbles-expand.mp4...');
execFileSync(
  'ffmpeg',
  [
    '-y',
    '-loglevel', 'warning',
    '-framerate', '30',
    '-start_number', '0',
    '-i', path.join(expandStaging, 'frame_%04d.png'),
    '-c:v', 'libx264',
    '-preset', 'slow',
    '-crf', '22',
    '-maxrate', '7M',
    '-bufsize', '14M',
    '-pix_fmt', 'yuv420p',
    '-an',
    '-movflags', '+faststart',
    expandMp4,
  ],
  { stdio: 'inherit' }
);
fs.rmSync(expandStaging, { recursive: true, force: true });

// 4. Compact grain-free GIF helper
const palettePng = path.join(OUT_DIR, 'palette.png');
function buildCompactGif(srcDir, outGifPath, label) {
  const encodeOnce = (w, fps, colors) => {
    execFileSync(
      'ffmpeg',
      [
        '-y',
        '-loglevel', 'warning',
        '-framerate', '24',
        '-start_number', '0',
        '-i', path.join(srcDir, 'frame_%04d.png'),
        '-vf', `fps=${fps},scale=${w}:-1:flags=lanczos,palettegen=stats_mode=diff:max_colors=${colors}`,
        '-update', '1',
        palettePng,
      ],
      { stdio: 'inherit' }
    );
    execFileSync(
      'ffmpeg',
      [
        '-y',
        '-loglevel', 'warning',
        '-framerate', '24',
        '-start_number', '0',
        '-i', path.join(srcDir, 'frame_%04d.png'),
        '-i', palettePng,
        '-lavfi', `fps=${fps},scale=${w}:-1:flags=lanczos[x];[x][1:v]paletteuse=dither=bayer:bayer_scale=2:diff_mode=rectangle`,
        '-loop', '0',
        outGifPath,
      ],
      { stdio: 'inherit' }
    );
  };

  console.log(`Encoding ${label} (680px @ 15fps)...`);
  encodeOnce(680, 15, 128);
  const mb = fs.statSync(outGifPath).size / (1024 * 1024);
  if (mb > 8.5) {
    console.log(`${label} was ${mb.toFixed(2)} MB; re-encoding at 600px / 14fps / 96 colors...`);
    encodeOnce(600, 14, 96);
  }
}

const loopGif = path.join(OUT_DIR, 'marbles-loop.gif');
const expandGif = path.join(OUT_DIR, 'marbles-expand.gif');
buildCompactGif(gifLoopFrames, loopGif, 'marbles-loop.gif');
buildCompactGif(gifExpandFrames, expandGif, 'marbles-expand.gif');
fs.rmSync(palettePng, { force: true });

for (const f of [launchMp4, loopMp4, expandMp4, loopGif, expandGif]) {
  const mb = (fs.statSync(f).size / (1024 * 1024)).toFixed(2);
  console.log(`Output: ${f} (${mb} MB)`);
}
