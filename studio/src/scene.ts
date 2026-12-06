import * as THREE from 'three';
import { OrbitControls } from 'three/examples/jsm/controls/OrbitControls.js';
import { SLAB_H, SLAB_W } from './coords';
import { bloomExtractFrag, blurFrag, dofFrag, filmFrag, floorFrag, floorVert, quadVert, screenFrag, screenVert } from './shaders';
import { ShotParams } from './timeline';

export type ViewportMode = 'camera' | 'stage';

export interface StageAnchors {
  camera: { x: number; y: number; visible: boolean };
  keyLight: { x: number; y: number; visible: boolean };
  focus: { x: number; y: number; visible: boolean };
  window: { x: number; y: number; visible: boolean };
}

export class StudioEngine {
  readonly renderer: THREE.WebGLRenderer;
  readonly scene: THREE.Scene;
  readonly filmCam: THREE.PerspectiveCamera;
  readonly stageCam: THREE.PerspectiveCamera;
  readonly controls: OrbitControls;

  private container: HTMLElement;
  private texLoader = new THREE.TextureLoader();
  private screenTex: THREE.Texture;
  private screenMat: THREE.ShaderMaterial;
  private floorMat: THREE.ShaderMaterial;
  private dofMat: THREE.ShaderMaterial;
  private bloomExtractMat: THREE.ShaderMaterial;
  private blurMat: THREE.ShaderMaterial;
  private filmMat: THREE.ShaderMaterial;

  private sceneRT: THREE.WebGLRenderTarget;
  private dofRT: THREE.WebGLRenderTarget;
  private bloomRT1: THREE.WebGLRenderTarget;
  private bloomRT2: THREE.WebGLRenderTarget;
  private postScene: THREE.Scene;
  private postCam: THREE.OrthographicCamera;
  private postQuad: THREE.Mesh;

  private stageGroup: THREE.Group;
  private frustumLine: THREE.LineSegments;
  private focusRing: THREE.LineLoop;
  private focusCross: THREE.LineSegments;
  private camRayLine: THREE.Line;
  private keyDropLine: THREE.Line;

  private keyPos = new THREE.Vector3(3.2, 6.4, 2.2);
  private width = 1280;
  private height = 720;
  private dpr = 1;
  private dofSamples: number;
  private frameCache = new Map<string, THREE.Texture>();
  private currentFrameUrl = '';
  private viewportMode: ViewportMode = 'camera';

  constructor(container: HTMLElement, opts: { finalQuality?: boolean } = {}) {
    this.container = container;
    this.dofSamples = opts.finalQuality ? 256 : 64;

    this.renderer = new THREE.WebGLRenderer({
      antialias: true,
      powerPreference: 'high-performance',
      preserveDrawingBuffer: true,
    });
    this.renderer.setClearColor(0x050608, 1);
    container.appendChild(this.renderer.domElement);

    this.scene = new THREE.Scene();
    this.scene.background = new THREE.Color(0x050608);

    this.filmCam = new THREE.PerspectiveCamera(34, 16 / 9, 0.1, 120);
    this.stageCam = new THREE.PerspectiveCamera(36, 16 / 9, 0.1, 150);
    this.stageCam.position.set(-9.2, 8.6, 13.2);

    this.controls = new OrbitControls(this.stageCam, this.renderer.domElement);
    this.controls.enableDamping = true;
    this.controls.target.set(2.2, 0.9, 1.4);
    this.controls.enabled = false;
    this.controls.update();

    // Fallback placeholder texture until frames load
    this.screenTex = this.createPlaceholderTexture();

    // Matte studio floor + Gaussian pool key light + slab shadow
    this.floorMat = new THREE.ShaderMaterial({
      vertexShader: floorVert,
      fragmentShader: floorFrag,
      uniforms: {
        uSlabSize: { value: new THREE.Vector2(SLAB_W, SLAB_H) },
        uKeyPos: { value: this.keyPos },
        uShowGrid: { value: 0 },
      },
    });
    const floor = new THREE.Mesh(new THREE.PlaneGeometry(80, 80), this.floorMat);
    floor.rotation.x = -Math.PI / 2;
    this.scene.add(floor);

    // 16:9 UI Screen slab
    this.screenMat = new THREE.ShaderMaterial({
      vertexShader: screenVert,
      fragmentShader: screenFrag,
      uniforms: {
        uTex: { value: this.screenTex },
        uSubpixel: { value: 0.9 },
        uKeyPos: { value: this.keyPos },
        uCameraPos: { value: new THREE.Vector3() },
      },
    });
    const slab = new THREE.Mesh(new THREE.PlaneGeometry(SLAB_W, SLAB_H), this.screenMat);
    slab.rotation.x = -Math.PI / 2;
    slab.position.y = 0.01;
    this.scene.add(slab);

    // Stage View 3D gizmos
    this.stageGroup = new THREE.Group();
    this.stageGroup.visible = false;
    this.scene.add(this.stageGroup);

    const frustumGeo = new THREE.BufferGeometry();
    frustumGeo.setAttribute('position', new THREE.BufferAttribute(new Float32Array(24 * 3), 3));
    this.frustumLine = new THREE.LineSegments(
      frustumGeo,
      new THREE.LineBasicMaterial({ color: 0xe65c30, transparent: true, opacity: 0.9 })
    );
    this.stageGroup.add(this.frustumLine);

    // Focus dashed ring
    const ringPts: THREE.Vector3[] = [];
    const segs = 64;
    for (let i = 0; i < segs; i++) {
      const a = (i / segs) * Math.PI * 2;
      ringPts.push(new THREE.Vector3(Math.cos(a) * 1.45, 0, Math.sin(a) * 1.45));
    }
    this.focusRing = new THREE.LineLoop(
      new THREE.BufferGeometry().setFromPoints(ringPts),
      new THREE.LineDashedMaterial({ color: 0xd8dce4, dashSize: 0.16, gapSize: 0.1, transparent: true, opacity: 0.72 })
    );
    this.focusRing.computeLineDistances();
    this.stageGroup.add(this.focusRing);

    const crossGeo = new THREE.BufferGeometry().setFromPoints([
      new THREE.Vector3(-0.22, 0, 0),
      new THREE.Vector3(0.22, 0, 0),
      new THREE.Vector3(0, 0, -0.22),
      new THREE.Vector3(0, 0, 0.22),
    ]);
    this.focusCross = new THREE.LineSegments(
      crossGeo,
      new THREE.LineBasicMaterial({ color: 0xffffff, transparent: true, opacity: 0.9 })
    );
    this.stageGroup.add(this.focusCross);

    this.camRayLine = new THREE.Line(
      new THREE.BufferGeometry().setFromPoints([new THREE.Vector3(), new THREE.Vector3()]),
      new THREE.LineBasicMaterial({ color: 0xe8ebf2, transparent: true, opacity: 0.75 })
    );
    this.stageGroup.add(this.camRayLine);

    // Overhead key light gizmo
    const keyRing = new THREE.Mesh(
      new THREE.RingGeometry(0.26, 0.34, 32),
      new THREE.MeshBasicMaterial({ color: 0xffd45c, side: THREE.DoubleSide })
    );
    keyRing.rotation.x = -Math.PI / 2;
    keyRing.position.copy(this.keyPos);
    this.stageGroup.add(keyRing);

    this.keyDropLine = new THREE.Line(
      new THREE.BufferGeometry().setFromPoints([
        this.keyPos.clone(),
        new THREE.Vector3(this.keyPos.x, 0.015, this.keyPos.z),
      ]),
      new THREE.LineDashedMaterial({ color: 0xffd45c, dashSize: 0.14, gapSize: 0.1, transparent: true, opacity: 0.55 })
    );
    this.keyDropLine.computeLineDistances();
    this.stageGroup.add(this.keyDropLine);

    // Post-processing targets & materials
    this.sceneRT = this.makeRT(this.width, this.height, true);
    this.dofRT = this.makeRT(this.width, this.height, false);
    this.bloomRT1 = this.makeRT(Math.max(2, Math.round(this.width / 4)), Math.max(2, Math.round(this.height / 4)), false);
    this.bloomRT2 = this.makeRT(Math.max(2, Math.round(this.width / 4)), Math.max(2, Math.round(this.height / 4)), false);

    this.dofMat = new THREE.ShaderMaterial({
      vertexShader: quadVert,
      fragmentShader: dofFrag,
      depthWrite: false,
      depthTest: false,
      uniforms: {
        uColorTex: { value: this.sceneRT.texture },
        uDepthTex: { value: this.sceneRT.depthTexture },
        uResolution: { value: new THREE.Vector2(this.width, this.height) },
        uNear: { value: this.filmCam.near },
        uFar: { value: this.filmCam.far },
        uFocusDist: { value: 2.0 },
        uBlur: { value: 0.05 },
        uMaxBlur: { value: 0.045 },
        uSamples: { value: this.dofSamples },
      },
    });

    this.bloomExtractMat = new THREE.ShaderMaterial({
      vertexShader: quadVert,
      fragmentShader: bloomExtractFrag,
      depthWrite: false,
      depthTest: false,
      uniforms: { uTex: { value: this.dofRT.texture } },
    });

    this.blurMat = new THREE.ShaderMaterial({
      vertexShader: quadVert,
      fragmentShader: blurFrag,
      depthWrite: false,
      depthTest: false,
      uniforms: {
        uTex: { value: this.bloomRT1.texture },
        uDir: { value: new THREE.Vector2(1 / 320, 0) },
      },
    });

    this.filmMat = new THREE.ShaderMaterial({
      vertexShader: quadVert,
      fragmentShader: filmFrag,
      depthWrite: false,
      depthTest: false,
      uniforms: {
        uTex: { value: this.dofRT.texture },
        uBloomTex: { value: this.bloomRT1.texture },
        uResolution: { value: new THREE.Vector2(this.width, this.height) },
        uExposure: { value: 1.38 },
        uBloom: { value: 0.42 },
        uVignette: { value: 0.56 },
        uGrain: { value: 0.04 },
        uBlackout: { value: 0.0 },
        uTime: { value: 0.0 },
      },
    });

    this.postScene = new THREE.Scene();
    this.postCam = new THREE.OrthographicCamera(-1, 1, 1, -1, 0, 1);
    this.postQuad = new THREE.Mesh(new THREE.PlaneGeometry(2, 2), this.dofMat);
    this.postScene.add(this.postQuad);

    this.resize();
  }

  private makeRT(w: number, h: number, withDepth: boolean): THREE.WebGLRenderTarget {
    const rt = new THREE.WebGLRenderTarget(w, h, {
      minFilter: THREE.LinearFilter,
      magFilter: THREE.LinearFilter,
      format: THREE.RGBAFormat,
      type: THREE.HalfFloatType,
      depthBuffer: withDepth,
    });
    if (withDepth) {
      rt.depthTexture = new THREE.DepthTexture(w, h, THREE.UnsignedIntType);
    }
    return rt;
  }

  private createPlaceholderTexture(): THREE.CanvasTexture {
    const c = document.createElement('canvas');
    c.width = 1920;
    c.height = 1080;
    const ctx = c.getContext('2d')!;
    ctx.fillStyle = '#090d16';
    ctx.fillRect(0, 0, 1920, 1080);
    ctx.fillStyle = 'rgba(255,255,255,0.08)';
    ctx.fillRect(0, 1032, 1920, 48);
    ctx.fillStyle = '#FFD45C';
    ctx.beginPath();
    ctx.roundRect(1542, 1040, 138, 32, 16);
    ctx.fill();
    ctx.fillStyle = '#14120a';
    ctx.font = '600 13px "Segoe UI", sans-serif';
    ctx.fillText('Needs you', 1576, 1061);
    const tex = new THREE.CanvasTexture(c);
    tex.anisotropy = 8;
    tex.colorSpace = THREE.NoColorSpace;
    return tex;
  }

  resize(explicitW?: number, explicitH?: number, explicitDpr?: number) {
    const rect = this.container.getBoundingClientRect();
    this.width = Math.max(2, Math.round(explicitW ?? rect.width));
    this.height = Math.max(2, Math.round(explicitH ?? rect.height));
    this.dpr = explicitDpr ?? Math.min(window.devicePixelRatio || 1, 2);

    this.renderer.setPixelRatio(this.dpr);
    this.renderer.setSize(this.width, this.height, false);

    const pw = Math.max(2, Math.round(this.width * this.dpr));
    const ph = Math.max(2, Math.round(this.height * this.dpr));

    this.filmCam.aspect = this.width / this.height;
    this.filmCam.updateProjectionMatrix();
    this.stageCam.aspect = this.width / this.height;
    this.stageCam.updateProjectionMatrix();

    this.sceneRT.setSize(pw, ph);
    this.dofRT.setSize(pw, ph);
    const bw = Math.max(2, Math.round(pw / 4));
    const bh = Math.max(2, Math.round(ph / 4));
    this.bloomRT1.setSize(bw, bh);
    this.bloomRT2.setSize(bw, bh);
    this.dofMat.uniforms.uResolution.value.set(pw, ph);
    this.filmMat.uniforms.uResolution.value.set(pw, ph);
  }

  setViewportMode(mode: ViewportMode) {
    this.viewportMode = mode;
    this.controls.enabled = mode === 'stage';
    this.stageGroup.visible = mode === 'stage';
    this.floorMat.uniforms.uShowGrid.value = mode === 'stage' ? 1.0 : 0.0;
  }

  async setFrameTexture(url: string): Promise<void> {
    if (!url || url === this.currentFrameUrl) return;
    const cached = this.frameCache.get(url);
    if (cached) {
      this.currentFrameUrl = url;
      this.screenMat.uniforms.uTex.value = cached;
      return;
    }
    try {
      const tex = await this.texLoader.loadAsync(url);
      tex.anisotropy = Math.min(8, this.renderer.capabilities.getMaxAnisotropy());
      tex.minFilter = THREE.LinearMipmapLinearFilter;
      tex.magFilter = THREE.LinearFilter;
      tex.generateMipmaps = true;
      tex.colorSpace = THREE.NoColorSpace;

      // Bound cache size in interactive preview mode
      if (this.frameCache.size > 650) {
        const firstKey = this.frameCache.keys().next().value;
        if (firstKey) {
          this.frameCache.get(firstKey)?.dispose();
          this.frameCache.delete(firstKey);
        }
      }
      this.frameCache.set(url, tex);
      this.currentFrameUrl = url;
      this.screenMat.uniforms.uTex.value = tex;
    } catch {
      // Keep fallback/previous texture when frames haven't been captured yet
    }
  }

  applyShot(shot: ShotParams) {
    const elRad = THREE.MathUtils.degToRad(shot.elevation);
    const azRad = THREE.MathUtils.degToRad(shot.azimuth);
    const dist = Math.max(0.4, shot.distance);

    const target = new THREE.Vector3(...shot.target);
    const horiz = Math.cos(elRad) * dist;
    const camPos = new THREE.Vector3(
      target.x + Math.sin(azRad) * horiz,
      target.y + Math.sin(elRad) * dist,
      target.z + Math.cos(azRad) * horiz
    );

    this.filmCam.fov = shot.fov;
    this.filmCam.position.copy(camPos);
    this.filmCam.up.set(0, 1, 0);
    this.filmCam.lookAt(target);
    if (Math.abs(shot.roll) > 0.001) {
      this.filmCam.rotateZ(THREE.MathUtils.degToRad(shot.roll));
    }
    this.filmCam.updateMatrixWorld();
    this.filmCam.updateProjectionMatrix();

    // Update shader uniforms
    this.screenMat.uniforms.uSubpixel.value = shot.subpixel;
    this.screenMat.uniforms.uCameraPos.value.copy(camPos);

    this.dofMat.uniforms.uFocusDist.value = Math.max(0.25, dist + shot.focusOffset);
    this.dofMat.uniforms.uBlur.value = shot.blur;
    this.dofMat.uniforms.uMaxBlur.value = shot.maxBlur;
    this.dofMat.uniforms.uSamples.value = this.dofSamples;

    this.filmMat.uniforms.uExposure.value = shot.exposure;
    this.filmMat.uniforms.uBloom.value = shot.bloom;
    this.filmMat.uniforms.uVignette.value = shot.vignette;
    this.filmMat.uniforms.uGrain.value = shot.grain;
    this.filmMat.uniforms.uBlackout.value = shot.blackout;
    this.filmMat.uniforms.uTime.value = shot.t;

    this.updateStageGizmos(camPos, target, dist);
  }

  private updateStageGizmos(camPos: THREE.Vector3, target: THREE.Vector3, dist: number) {
    // Update camera frustum wireframe from filmCam
    const halfFov = THREE.MathUtils.degToRad(this.filmCam.fov * 0.5);
    const farD = Math.min(dist * 1.15, 7.5);
    const nearD = 0.28;
    const nh = Math.tan(halfFov) * nearD;
    const nw = nh * this.filmCam.aspect;
    const fh = Math.tan(halfFov) * farD;
    const fw = fh * this.filmCam.aspect;

    const toWorld = (x: number, y: number, z: number) =>
      new THREE.Vector3(x, y, z).applyMatrix4(this.filmCam.matrixWorld);

    const n0 = toWorld(-nw, nh, -nearD);
    const n1 = toWorld(nw, nh, -nearD);
    const n2 = toWorld(nw, -nh, -nearD);
    const n3 = toWorld(-nw, -nh, -nearD);
    const f0 = toWorld(-fw, fh, -farD);
    const f1 = toWorld(fw, fh, -farD);
    const f2 = toWorld(fw, -fh, -farD);
    const f3 = toWorld(-fw, -fh, -farD);

    const segs = [
      camPos, n0, camPos, n1, camPos, n2, camPos, n3,
      n0, n1, n1, n2, n2, n3, n3, n0,
      f0, f1, f1, f2, f2, f3, f3, f0,
      n0, f0, n1, f1, n2, f2, n3, f3,
    ];
    const attr = this.frustumLine.geometry.getAttribute('position') as THREE.BufferAttribute;
    segs.forEach((p, idx) => attr.setXYZ(idx, p.x, p.y, p.z));
    attr.needsUpdate = true;

    this.focusRing.position.set(target.x, 0.02, target.z);
    const rScale = clamp(dist * 0.22, 0.35, 1.45);
    this.focusRing.scale.setScalar(rScale);
    this.focusCross.position.set(target.x, 0.025, target.z);

    const rayPos = this.camRayLine.geometry.getAttribute('position') as THREE.BufferAttribute;
    rayPos.setXYZ(0, camPos.x, camPos.y, camPos.z);
    rayPos.setXYZ(1, target.x, 0.025, target.z);
    rayPos.needsUpdate = true;
  }

  render() {
    if (this.viewportMode === 'stage') {
      this.controls.update();
      this.screenMat.uniforms.uSubpixel.value = 0.0;
      this.renderer.setRenderTarget(null);
      this.renderer.render(this.scene, this.stageCam);
      return;
    }

    // Pass 1: 3D scene -> sceneRT (with depth texture)
    this.renderer.setRenderTarget(this.sceneRT);
    this.renderer.render(this.scene, this.filmCam);

    // Pass 2: Golden-angle spiral DoF -> dofRT
    this.postQuad.material = this.dofMat;
    this.renderer.setRenderTarget(this.dofRT);
    this.renderer.render(this.postScene, this.postCam);

    // Pass 3: Quarter-res separable Gaussian bloom (two iterations for silky lens halo)
    const bw = this.bloomRT1.width;
    const bh = this.bloomRT1.height;
    this.postQuad.material = this.bloomExtractMat;
    this.renderer.setRenderTarget(this.bloomRT1);
    this.renderer.render(this.postScene, this.postCam);

    this.postQuad.material = this.blurMat;
    for (let pass = 0; pass < 2; pass++) {
      this.blurMat.uniforms.uTex.value = this.bloomRT1.texture;
      this.blurMat.uniforms.uDir.value.set(1.6 / bw, 0);
      this.renderer.setRenderTarget(this.bloomRT2);
      this.renderer.render(this.postScene, this.postCam);

      this.blurMat.uniforms.uTex.value = this.bloomRT2.texture;
      this.blurMat.uniforms.uDir.value.set(0, 1.6 / bh);
      this.renderer.setRenderTarget(this.bloomRT1);
      this.renderer.render(this.postScene, this.postCam);
    }

    // Pass 4: Bloom composite + ACES + Vignette + Grain -> screen
    this.postQuad.material = this.filmMat;
    this.renderer.setRenderTarget(null);
    this.renderer.render(this.postScene, this.postCam);
  }

  getStageAnchors(): StageAnchors {
    const project = (pt: THREE.Vector3) => {
      const p = pt.clone().project(this.stageCam);
      return {
        x: (p.x * 0.5 + 0.5) * this.width,
        y: (-p.y * 0.5 + 0.5) * this.height,
        visible: p.z > -1 && p.z < 1,
      };
    };
    return {
      camera: project(this.filmCam.position),
      keyLight: project(this.keyPos),
      focus: project(this.focusCross.position),
      window: project(new THREE.Vector3(SLAB_W * 0.45, 0.02, -SLAB_H * 0.34)),
    };
  }
}

function clamp(v: number, a: number, b: number) {
  return Math.min(b, Math.max(a, v));
}
