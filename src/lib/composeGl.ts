import type { Project, Scene } from "./types";
import { computeLayout, type StageLayout } from "./scene";
import { clamp, timelineDuration, timelineHits, visibleRect, zoomAt, type TimelineHit } from "./zoom";
import { animationAt, effectiveSourceRect, rotationCoverScale } from "./timeline";
import {
  activeSpotlight,
  paintBackgroundRaw,
  paintFrameFrontLayer,
  paintFrameShellRaw,
  sourceSize,
  type FrameSource,
  type RenderOptions,
} from "./compose";

/* ------------------------------ 调色矩阵（和 CSS filter 顺序一致） ------------------------------ */

export interface ColorMatrix {
  /** 列主序 mat3，可直接传给 gl.uniformMatrix3fv */
  mat: number[];
  offset: [number, number, number];
}

interface AffineColor {
  m: number[];
  o: number[];
}

const IDENTITY_AFFINE: AffineColor = { m: [1, 0, 0, 0, 1, 0, 0, 0, 1], o: [0, 0, 0] };

function mulAffine(a: AffineColor, b: AffineColor): AffineColor {
  const m = new Array<number>(9);
  for (let r = 0; r < 3; r++) {
    for (let c = 0; c < 3; c++) {
      m[r * 3 + c] = a.m[r * 3] * b.m[c] + a.m[r * 3 + 1] * b.m[3 + c] + a.m[r * 3 + 2] * b.m[6 + c];
    }
  }
  const o = [
    a.m[0] * b.o[0] + a.m[1] * b.o[1] + a.m[2] * b.o[2] + a.o[0],
    a.m[3] * b.o[0] + a.m[4] * b.o[1] + a.m[5] * b.o[2] + a.o[1],
    a.m[6] * b.o[0] + a.m[7] * b.o[1] + a.m[8] * b.o[2] + a.o[2],
  ];
  return { m, o };
}

function brightnessAffine(k: number): AffineColor {
  return { m: [k, 0, 0, 0, k, 0, 0, 0, k], o: [0, 0, 0] };
}

function contrastAffine(k: number): AffineColor {
  const t = 0.5 * (1 - k);
  return { m: [k, 0, 0, 0, k, 0, 0, 0, k], o: [t, t, t] };
}

function saturateAffine(s: number): AffineColor {
  return {
    m: [
      0.213 + 0.787 * s, 0.715 - 0.715 * s, 0.072 - 0.072 * s,
      0.213 - 0.213 * s, 0.715 + 0.285 * s, 0.072 - 0.072 * s,
      0.213 - 0.213 * s, 0.715 - 0.715 * s, 0.072 + 0.928 * s,
    ],
    o: [0, 0, 0],
  };
}

function hueRotateAffine(deg: number): AffineColor {
  const rad = (deg * Math.PI) / 180;
  const c = Math.cos(rad);
  const s = Math.sin(rad);
  return {
    m: [
      0.213 + c * 0.787 - s * 0.213, 0.715 - c * 0.715 - s * 0.715, 0.072 - c * 0.072 + s * 0.928,
      0.213 - c * 0.213 + s * 0.143, 0.715 + c * 0.285 + s * 0.14, 0.072 - c * 0.072 - s * 0.283,
      0.213 - c * 0.213 - s * 0.787, 0.715 - c * 0.715 + s * 0.715, 0.072 + c * 0.928 + s * 0.072,
    ],
    o: [0, 0, 0],
  };
}

/**
 * 把场景的 brightness / contrast / saturation / hue 复刻成 GPU 端 4×4 颜色仿射矩阵。
 * 顺序与 colorGrade.filterCss 输出的 CSS filter 完全一致：brightness → contrast → saturate → hue-rotate。
 */
export function colorMatrixForScene(scene: Pick<Scene, "brightness" | "contrast" | "saturation" | "hue">): ColorMatrix {
  const b = Math.max(-100, Math.min(100, scene.brightness || 0));
  const c = Math.max(-100, Math.min(100, scene.contrast || 0));
  const s = Math.max(-100, Math.min(100, scene.saturation || 0));
  const h = Math.max(-180, Math.min(180, scene.hue || 0));
  if (b === 0 && c === 0 && s === 0 && h === 0) {
    return { mat: [1, 0, 0, 0, 1, 0, 0, 0, 1], offset: [0, 0, 0] };
  }
  let acc: AffineColor = IDENTITY_AFFINE;
  // CSS filter 从左到右依次生效：后写的滤镜乘在已有结果之上。
  acc = mulAffine(brightnessAffine(1 + b / 100), acc);
  acc = mulAffine(contrastAffine(1 + c / 100), acc);
  acc = mulAffine(saturateAffine(1 + s / 100), acc);
  acc = mulAffine(hueRotateAffine(h), acc);
  const m = acc.m;
  return {
    mat: [m[0], m[3], m[6], m[1], m[4], m[7], m[2], m[5], m[8]],
    offset: [acc.o[0], acc.o[1], acc.o[2]],
  };
}

/* ------------------------------------ WebGL2 合成器 ------------------------------------ */

const VERT_SRC = `#version 300 es
layout(location = 0) in vec2 aPos;
layout(location = 1) in vec2 aUv;
uniform vec2 uRes;
out vec2 vUv;
out vec2 vPx;
void main() {
  vec2 p = aPos / uRes * 2.0 - 1.0;
  gl_Position = vec4(p.x, -p.y, 0.0, 1.0);
  vUv = aUv;
  vPx = aPos;
}
`;

const TEX_FRAG_SRC = `#version 300 es
precision highp float;
in vec2 vUv;
uniform sampler2D uTex;
uniform float uAlpha;
out vec4 outColor;
void main() {
  vec4 c = texture(uTex, vUv);
  outColor = vec4(c.rgb, c.a * uAlpha);
}
`;

const COLOR_FRAG_SRC = `#version 300 es
precision highp float;
in vec2 vPx;
uniform vec4 uColor;
uniform vec4 uContent;
uniform float uRadius;
uniform float uClip;
out vec4 outColor;

float roundedBoxSdf(vec2 p, vec2 b, float r) {
  vec2 q = abs(p) - b + r;
  return min(max(q.x, q.y), 0.0) + length(max(q, 0.0)) - r;
}

void main() {
  float mask = 1.0;
  if (uClip > 0.5) {
    vec2 c = uContent.xy + uContent.zw * 0.5;
    vec2 b = uContent.zw * 0.5;
    float d = roundedBoxSdf(vPx - c, b, min(uRadius, min(b.x, b.y)));
    mask = 1.0 - smoothstep(-0.75, 0.75, d);
  }
  outColor = vec4(uColor.rgb, uColor.a * mask);
}
`;

const CLIP_FRAG_SRC = `#version 300 es
precision highp float;
in vec2 vUv;
in vec2 vPx;
uniform sampler2D uTex;
uniform sampler2D uNoise;
uniform vec4 uContent;
uniform float uRadius;
uniform float uAlpha;
uniform mat3 uColorMat;
uniform vec3 uColorOffset;
uniform float uVignette;
uniform float uGrain;
uniform float uGrainX;
uniform vec4 uSpot;
out vec4 outColor;

float roundedBoxSdf(vec2 p, vec2 b, float r) {
  vec2 q = abs(p) - b + r;
  return min(max(q.x, q.y), 0.0) + length(max(q, 0.0)) - r;
}

float vignetteAlpha(float r, float maxA) {
  r = clamp(r, 0.0, 1.0);
  if (r < 0.247) return 0.0;
  if (r < 0.5) return maxA * 0.347 * ((r - 0.247) / 0.253);
  if (r < 0.7) return maxA * mix(0.347, 0.8, (r - 0.5) / 0.2);
  if (r < 0.885) return maxA * mix(0.8, 1.0, (r - 0.7) / 0.185);
  return maxA;
}

float spotlightAlpha(float r, float strength) {
  r = clamp(r, 0.0, 1.0);
  if (r < 0.488) return 0.0;
  if (r < 0.732) return strength * 0.5 * ((r - 0.488) / 0.244);
  if (r < 0.976) return strength * mix(0.5, 1.0, (r - 0.732) / 0.244);
  return strength;
}

void main() {
  vec2 center = uContent.xy + uContent.zw * 0.5;
  vec2 halfSize = uContent.zw * 0.5;
  float d = roundedBoxSdf(vPx - center, halfSize, min(uRadius, min(halfSize.x, halfSize.y)));
  float mask = 1.0 - smoothstep(-0.75, 0.75, d);
  if (mask <= 0.001) discard;

  vec3 col = texture(uTex, vUv).rgb;
  col = clamp(uColorMat * col + uColorOffset, 0.0, 1.0);

  if (uVignette > 0.0001) {
    float rMax = 0.5 * length(uContent.zw);
    float r = length(vPx - center) / rMax;
    col *= (1.0 - vignetteAlpha(r, uVignette));
  }
  if (uSpot.w > 0.0001) {
    float r = length(vPx - uSpot.xy) / max(1.0, uSpot.z);
    col *= (1.0 - spotlightAlpha(r, uSpot.w));
  }
  if (uGrain > 0.0001) {
    vec2 gUv = (vPx - vec2(uGrainX, 0.0)) / 128.0;
    float g = texture(uNoise, gUv).r;
    vec3 blended = mix(2.0 * col * g, 1.0 - 2.0 * (1.0 - col) * (1.0 - g), step(vec3(0.5), col));
    col = mix(col, blended, uGrain);
  }
  outColor = vec4(col, mask * uAlpha);
}
`;

type GlUniformMap = Record<string, WebGLUniformLocation | null>;
interface GlProgram {
  program: WebGLProgram;
  u: GlUniformMap;
}

interface ShellEntry {
  back: WebGLTexture;
  front: WebGLTexture;
}

interface VideoSlot {
  tex: WebGLTexture;
  src: FrameSource;
  key: string;
  width: number;
  height: number;
}

function compileShader(gl: WebGL2RenderingContext, type: number, source: string): WebGLShader {
  const shader = gl.createShader(type);
  if (!shader) throw new Error("无法创建 WebGL 着色器");
  gl.shaderSource(shader, source);
  gl.compileShader(shader);
  if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
    const log = gl.getShaderInfoLog(shader) ?? "";
    gl.deleteShader(shader);
    throw new Error(`WebGL 着色器编译失败: ${log}`);
  }
  return shader;
}

function buildProgram(gl: WebGL2RenderingContext, fragSrc: string, uniformNames: string[]): GlProgram {
  const vs = compileShader(gl, gl.VERTEX_SHADER, VERT_SRC);
  const fs = compileShader(gl, gl.FRAGMENT_SHADER, fragSrc);
  const program = gl.createProgram();
  if (!program) {
    gl.deleteShader(vs);
    gl.deleteShader(fs);
    throw new Error("无法创建 WebGL 程序");
  }
  gl.attachShader(program, vs);
  gl.attachShader(program, fs);
  gl.linkProgram(program);
  gl.deleteShader(vs);
  gl.deleteShader(fs);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
    const log = gl.getProgramInfoLog(program) ?? "";
    gl.deleteProgram(program);
    throw new Error(`WebGL 程序链接失败: ${log}`);
  }
  const u: GlUniformMap = {};
  for (const name of uniformNames) u[name] = gl.getUniformLocation(program, name);
  return { program, u };
}

function makeFullQuad(x0: number, y0: number, x1: number, y1: number): Float32Array {
  return new Float32Array([
    x0, y0, 0, 0,
    x0, y1, 0, 1,
    x1, y1, 1, 1,
    x0, y0, 0, 0,
    x1, y1, 1, 1,
    x1, y0, 1, 0,
  ]);
}

function makeQuadFromCorners(
  tl: [number, number],
  tr: [number, number],
  br: [number, number],
  bl: [number, number],
  uvTL: [number, number],
  uvTR: [number, number],
  uvBR: [number, number],
  uvBL: [number, number]
): Float32Array {
  return new Float32Array([
    tl[0], tl[1], uvTL[0], uvTL[1],
    bl[0], bl[1], uvBL[0], uvBL[1],
    br[0], br[1], uvBR[0], uvBR[1],
    tl[0], tl[1], uvTL[0], uvTL[1],
    br[0], br[1], uvBR[0], uvBR[1],
    tr[0], tr[1], uvTR[0], uvTR[1],
  ]);
}

function shellCacheKey(W: number, H: number, layout: StageLayout, scene: Scene): string {
  const o = layout.outer;
  const c = layout.content;
  return [
    W, H, layout.frame, scene.frame ?? "none", scene.shadow ?? 0,
    o.x.toFixed(2), o.y.toFixed(2), o.w.toFixed(2), o.h.toFixed(2),
    c.x.toFixed(2), c.y.toFixed(2), c.w.toFixed(2), c.h.toFixed(2),
    layout.radius.toFixed(2), layout.outerRadius.toFixed(2),
    layout.barHeight.toFixed(2), layout.bezel.toFixed(2), layout.minSide.toFixed(2),
    layout.shadowAlpha.toFixed(3), layout.shadowBlur.toFixed(2), layout.shadowOffsetY.toFixed(2),
  ].join("|");
}

export interface StageGlHooks {
  onContextLost?: () => void;
}

/**
 * 大屏预览的 WebGL2 合成器：背景、外框、视频裁切/旋转/缩放/转场与调色、暗角、聚光、胶片颗粒都在 GPU 完成；
 * 字幕/标题/点击涟漪留给叠加的 2D 画布（只在存在或变化时重绘）。不支持 WebGL2 的环境由调用方回退到 Canvas 2D。
 */
export class StageGlRenderer {
  readonly gl: WebGL2RenderingContext;
  private canvas: HTMLCanvasElement;
  private width = 0;
  private height = 0;

  private vao: WebGLVertexArrayObject;
  private vbo: WebGLBuffer;
  private progTex: GlProgram;
  private progColor: GlProgram;
  private progClip: GlProgram;

  private noiseTex: WebGLTexture;
  private bgTex: WebGLTexture;
  private bgCanvas: HTMLCanvasElement | null = null;
  private bgKey = "";
  private lastBgImage: HTMLImageElement | null = null;
  private shellCache = new Map<string, ShellEntry>();
  private videoSlots: [VideoSlot, VideoSlot];
  private lostHandler: (e: Event) => void;

  constructor(canvas: HTMLCanvasElement, hooks: StageGlHooks = {}) {
    this.canvas = canvas;
    const gl = canvas.getContext("webgl2", {
      alpha: false,
      // 圆角、遮罩都在片元着色器里按像素算好了，不需要 MSAA；关闭抗锯齿能明显降低合成开销。
      antialias: false,
      depth: false,
      stencil: false,
      premultipliedAlpha: true,
      powerPreference: "high-performance",
      preserveDrawingBuffer: false,
    });
    if (!gl) throw new Error("WebGL2 不可用");
    this.gl = gl;

    this.progTex = buildProgram(gl, TEX_FRAG_SRC, ["uRes", "uTex", "uAlpha"]);
    this.progColor = buildProgram(gl, COLOR_FRAG_SRC, ["uRes", "uColor", "uContent", "uRadius", "uClip"]);
    this.progClip = buildProgram(gl, CLIP_FRAG_SRC, [
      "uRes", "uTex", "uNoise", "uContent", "uRadius", "uAlpha",
      "uColorMat", "uColorOffset", "uVignette", "uGrain", "uGrainX", "uSpot",
    ]);

    const vao = gl.createVertexArray();
    const vbo = gl.createBuffer();
    if (!vao || !vbo) throw new Error("无法创建 WebGL 顶点缓冲");
    this.vao = vao;
    this.vbo = vbo;
    gl.bindVertexArray(vao);
    gl.bindBuffer(gl.ARRAY_BUFFER, vbo);
    gl.bufferData(gl.ARRAY_BUFFER, 24 * 4, gl.DYNAMIC_DRAW);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 16, 0);
    gl.enableVertexAttribArray(1);
    gl.vertexAttribPointer(1, 2, gl.FLOAT, false, 16, 8);
    gl.bindVertexArray(null);

    this.noiseTex = this.makeTexture(gl.TEXTURE0, gl.REPEAT);
    this.initNoise();
    this.bgTex = this.makeTexture(gl.TEXTURE0, gl.CLAMP_TO_EDGE);
    this.videoSlots = [
      { tex: this.makeTexture(gl.TEXTURE0, gl.CLAMP_TO_EDGE), src: null, key: "", width: 0, height: 0 },
      { tex: this.makeTexture(gl.TEXTURE1, gl.CLAMP_TO_EDGE), src: null, key: "", width: 0, height: 0 },
    ];

    this.lostHandler = (e: Event) => {
      e.preventDefault();
      hooks.onContextLost?.();
    };
    canvas.addEventListener("webglcontextlost", this.lostHandler, false);
  }

  private makeTexture(unit: number, wrap: number): WebGLTexture {
    const gl = this.gl;
    gl.activeTexture(unit);
    const tex = gl.createTexture();
    if (!tex) throw new Error("无法创建 WebGL 纹理");
    gl.bindTexture(gl.TEXTURE_2D, tex);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, wrap);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, wrap);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    return tex;
  }

  private initNoise() {
    const gl = this.gl;
    const size = 128;
    const data = new Uint8Array(size * size * 4);
    for (let i = 0; i < data.length; i += 4) {
      const v = Math.round(128 + (Math.random() * 2 - 1) * 48);
      data[i] = v;
      data[i + 1] = v;
      data[i + 2] = v;
      data[i + 3] = 255;
    }
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, this.noiseTex);
    gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, false);
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, false);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, size, size, 0, gl.RGBA, gl.UNSIGNED_BYTE, data);
  }

  resize(w: number, h: number) {
    if (w < 2 || h < 2) return;
    if (this.canvas.width !== w || this.canvas.height !== h) {
      this.canvas.width = w;
      this.canvas.height = h;
    }
    this.width = w;
    this.height = h;
  }

  clear() {
    const gl = this.gl;
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.viewport(0, 0, this.canvas.width, this.canvas.height);
    gl.clearColor(0, 0, 0, 1);
    gl.clear(gl.COLOR_BUFFER_BIT);
  }

  private uploadCanvas(tex: WebGLTexture, canvas: HTMLCanvasElement) {
    const gl = this.gl;
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, tex);
    gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, false);
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, false);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, canvas);
  }

  private drawQuad(prog: GlProgram, verts: Float32Array) {
    const gl = this.gl;
    gl.useProgram(prog.program);
    gl.bindVertexArray(this.vao);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.vbo);
    gl.bufferSubData(gl.ARRAY_BUFFER, 0, verts);
    gl.drawArrays(gl.TRIANGLES, 0, 6);
  }

  private drawTexture(
    prog: GlProgram,
    tex: WebGLTexture,
    x0: number,
    y0: number,
    x1: number,
    y1: number,
    alpha: number
  ) {
    const gl = this.gl;
    gl.useProgram(prog.program);
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, tex);
    gl.uniform1i(prog.u.uTex, 0);
    gl.uniform1f(prog.u.uAlpha, alpha);
    gl.uniform2f(prog.u.uRes, this.width, this.height);
    gl.bindVertexArray(this.vao);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.vbo);
    gl.bufferSubData(gl.ARRAY_BUFFER, 0, makeFullQuad(x0, y0, x1, y1));
    gl.drawArrays(gl.TRIANGLES, 0, 6);
  }

  private drawBackground(project: Project, bgImage?: HTMLImageElement | null) {
    const gl = this.gl;
    const scene = project.scene;
    const hasImage = !!(bgImage && bgImage.naturalWidth > 0 && bgImage.naturalHeight > 0);
    const img = hasImage ? bgImage! : null;
    const key = `${this.width}x${this.height}|${scene.bgFrom}|${scene.bgTo}|${scene.bgAngle}`;
    if (key !== this.bgKey || img !== this.lastBgImage) {
      if (!this.bgCanvas) this.bgCanvas = document.createElement("canvas");
      const cv = this.bgCanvas;
      if (cv.width !== this.width) cv.width = this.width;
      if (cv.height !== this.height) cv.height = this.height;
      const ctx = cv.getContext("2d");
      if (ctx) {
        ctx.setTransform(1, 0, 0, 1, 0, 0);
        ctx.clearRect(0, 0, this.width, this.height);
        paintBackgroundRaw(ctx, this.width, this.height, project, bgImage);
        this.uploadCanvas(this.bgTex, cv);
      }
      this.bgKey = key;
      this.lastBgImage = img;
    }
    this.drawTexture(this.progTex, this.bgTex, 0, 0, this.width, this.height, 1);
  }

  private getShellLayers(layout: StageLayout, scene: Scene): ShellEntry {
    const key = shellCacheKey(this.width, this.height, layout, scene);
    const hit = this.shellCache.get(key);
    if (hit) return hit;
    const gl = this.gl;
    const makeLayer = (paint: (ctx: CanvasRenderingContext2D) => void) => {
      const cv = document.createElement("canvas");
      cv.width = this.width;
      cv.height = this.height;
      const ctx = cv.getContext("2d");
      if (ctx) {
        ctx.setTransform(1, 0, 0, 1, 0, 0);
        ctx.clearRect(0, 0, this.width, this.height);
        paint(ctx);
      }
      return cv;
    };
    const backCanvas = makeLayer((ctx) => paintFrameShellRaw(ctx, layout, scene));
    const frontCanvas = makeLayer((ctx) => paintFrameFrontLayer(ctx, this.width, this.height, layout));
    const back = this.makeTexture(gl.TEXTURE0, gl.CLAMP_TO_EDGE);
    const front = this.makeTexture(gl.TEXTURE0, gl.CLAMP_TO_EDGE);
    this.uploadCanvas(back, backCanvas);
    this.uploadCanvas(front, frontCanvas);
    const entry = { back, front };
    if (this.shellCache.size >= 6) {
      const first = this.shellCache.keys().next().value as string | undefined;
      if (first !== undefined) {
        const old = this.shellCache.get(first);
        if (old) {
          gl.deleteTexture(old.back);
          gl.deleteTexture(old.front);
        }
        this.shellCache.delete(first);
      }
    }
    this.shellCache.set(key, entry);
    return entry;
  }

  private uploadVideoSource(slot: 0 | 1, src: FrameSource) {
    if (!src) return;
    const gl = this.gl;
    const w = "videoWidth" in src ? src.videoWidth : "naturalWidth" in src ? src.naturalWidth : src.width;
    const h = "videoHeight" in src ? src.videoHeight : "naturalHeight" in src ? src.naturalHeight : src.height;
    if (!w || !h) return;
    const isVideo = typeof HTMLVideoElement !== "undefined" && src instanceof HTMLVideoElement;
    const time = isVideo ? src.currentTime : -1;
    const srcKey = isVideo ? src.currentSrc || src.getAttribute("src") || "" : "";
    const key = `${srcKey}|${time}|${w}x${h}`;
    const rec = this.videoSlots[slot];
    if (rec.src === src && rec.key === key) return;
    gl.activeTexture(gl.TEXTURE0 + slot);
    gl.bindTexture(gl.TEXTURE_2D, rec.tex);
    gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, false);
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, false);
    if (rec.width === w && rec.height === h) {
      // 尺寸不变时只更新像素，避免每帧 texImage2D 重新分配纹理存储。
      gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, gl.RGBA, gl.UNSIGNED_BYTE, src as TexImageSource);
    } else {
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, src as TexImageSource);
      rec.width = w;
      rec.height = h;
    }
    rec.src = src;
    rec.key = key;
  }

  private drawSolidRect(
    x: number,
    y: number,
    w: number,
    h: number,
    color: [number, number, number, number],
    clipRadius: number | null,
    content?: [number, number, number, number]
  ) {
    const gl = this.gl;
    const prog = this.progColor;
    gl.useProgram(prog.program);
    gl.uniform2f(prog.u.uRes, this.width, this.height);
    gl.uniform4f(prog.u.uColor, color[0], color[1], color[2], color[3]);
    const c = content ?? [x, y, w, h];
    gl.uniform4f(prog.u.uContent, c[0], c[1], c[2], c[3]);
    gl.uniform1f(prog.u.uRadius, clipRadius ?? 0);
    gl.uniform1f(prog.u.uClip, clipRadius === null ? 0 : 1);
    this.drawQuad(prog, makeFullQuad(x, y, x + w, y + h));
  }

  private drawClipLayer(
    source: FrameSource,
    project: Project,
    hit: TimelineHit,
    timelineT: number,
    opts: RenderOptions,
    layerAlpha: number,
    tx: number,
    slot: 0 | 1
  ) {
    const seg = project.segments[hit.index];
    if (!seg) return;
    const gl = this.gl;
    const W = this.width;
    const H = this.height;
    const scene = project.scene;
    const src = sourceSize(source, project);
    const srcW = Math.max(1, src.w);
    const srcH = Math.max(1, src.h);
    const layout = computeLayout(W, H, scene, srcW / srcH);
    const { x, y, w, h } = layout.content;
    const anim = animationAt(seg, hit.localOut, W, H);
    const animAlpha = clamp(anim.alpha, 0, 1);
    const baseAlpha = clamp(layerAlpha * animAlpha, 0, 1);
    if (baseAlpha <= 0.001) return;

    // 1) 外框 + 阴影（静态纹理）
    const shells = this.getShellLayers(layout, scene);
    this.drawTexture(this.progTex, shells.back, tx, 0, W + tx, H, baseAlpha);

    // 2) 画面内容底色（无画面时也保持深色卡片）
    const contentX = x + tx;
    this.drawSolidRect(contentX, y, w, h, [11 / 255, 9 / 255, 19 / 255, baseAlpha], layout.radius, [contentX, y, w, h]);

    // 3) 视频帧 + 调色 + 暗角 / 聚光 / 颗粒
    if (source) {
      this.uploadVideoSource(slot, source);
      const sample = zoomAt(
        hit.sourceT,
        project.clicks,
        project.zoom,
        timelineT,
        timelineDuration(project),
        hit.assetIndex ?? seg.assetIndex ?? 0
      );
      const vis = visibleRect(sample);
      const eff = effectiveSourceRect(seg.crop, vis);
      const cropPxW = Math.max(1, seg.crop.w * srcW);
      const cropPxH = Math.max(1, seg.crop.h * srcH);
      const cropAspect = cropPxW / cropPxH;
      let vw = w;
      let vh = w / cropAspect;
      if (vh > h) {
        vh = h;
        vw = h * cropAspect;
      }
      const vx = x + (w - vw) / 2;
      const vy = y + (h - vh) / 2;
      const cx = x + w / 2;
      const cy = y + h / 2;
      const rad = (seg.rotation * Math.PI) / 180;
      const rotScale = seg.rotation ? rotationCoverScale(seg.rotation, cropAspect) : 1;
      const cos = Math.cos(rad);
      const sin = Math.sin(rad);
      const mapPoint = (px: number, py: number): [number, number] => {
        const dx = (px - cx) * rotScale;
        const dy = (py - cy) * rotScale;
        let rx = dx * cos - dy * sin;
        let ry = dx * sin + dy * cos;
        if (scene.flipH) rx = -rx;
        if (scene.flipV) ry = -ry;
        rx *= anim.scale;
        ry *= anim.scale;
        return [cx + anim.dx + rx + tx, cy + anim.dy + ry];
      };
      const tlPos = mapPoint(vx, vy);
      const trPos = mapPoint(vx + vw, vy);
      const brPos = mapPoint(vx + vw, vy + vh);
      const blPos = mapPoint(vx, vy + vh);
      const u0 = eff.x;
      const v0 = eff.y;
      const u1 = eff.x + eff.w;
      const v1 = eff.y + eff.h;

      const prog = this.progClip;
      gl.useProgram(prog.program);
      gl.uniform2f(prog.u.uRes, W, H);
      gl.uniform4f(prog.u.uContent, contentX, y, w, h);
      gl.uniform1f(prog.u.uRadius, layout.radius);
      gl.uniform1f(prog.u.uAlpha, baseAlpha);

      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, this.videoSlots[slot].tex);
      gl.uniform1i(prog.u.uTex, 0);
      gl.activeTexture(gl.TEXTURE1);
      gl.bindTexture(gl.TEXTURE_2D, this.noiseTex);
      gl.uniform1i(prog.u.uNoise, 1);

      const cm = colorMatrixForScene(scene);
      gl.uniformMatrix3fv(prog.u.uColorMat, false, new Float32Array(cm.mat));
      gl.uniform3f(prog.u.uColorOffset, cm.offset[0], cm.offset[1], cm.offset[2]);

      const vignette = (scene.vignette ?? 0) > 0.5 ? (scene.vignette / 100) * 0.72 : 0;
      gl.uniform1f(prog.u.uVignette, vignette);
      const grain = (scene.grain ?? 0) > 0.5 ? clamp((scene.grain / 100) * 0.5, 0, 1) : 0;
      gl.uniform1f(prog.u.uGrain, grain);
      gl.uniform1f(prog.u.uGrainX, Math.floor(hit.sourceT * 1000) % 128);

      const spot =
        (scene.spotlight ?? 0) > 0.5
          ? activeSpotlight(hit.sourceT, project.clicks, eff, hit.assetIndex ?? seg.assetIndex ?? 0)
          : null;
      if (spot) {
        const strength = (scene.spotlight / 100) * 0.68 * spot.fade;
        gl.uniform4f(
          prog.u.uSpot,
          contentX + spot.x * w,
          y + spot.y * h,
          Math.min(w, h) * 0.34 * 2.05,
          strength
        );
      } else {
        gl.uniform4f(prog.u.uSpot, 0, 0, 1, 0);
      }

      this.drawQuad(
        prog,
        makeQuadFromCorners(
          tlPos, trPos, brPos, blPos,
          [u0, v0], [u1, v0], [u1, v1], [u0, v1]
        )
      );
    }

    // 4) 细描边 + 手机样机前景（灵动岛 / Home 条）
    this.drawTexture(this.progTex, shells.front, tx, 0, W + tx, H, baseAlpha);
    void opts;
  }

  render(source: FrameSource, project: Project, timelineT: number, opts: RenderOptions = {}) {
    const gl = this.gl;
    if (this.width < 2 || this.height < 2) return;
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.viewport(0, 0, this.width, this.height);
    gl.disable(gl.DEPTH_TEST);
    gl.disable(gl.CULL_FACE);
    gl.disable(gl.SCISSOR_TEST);
    gl.enable(gl.BLEND);
    gl.blendFuncSeparate(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA, gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    gl.colorMask(true, true, true, true);
    gl.clearColor(0, 0, 0, 1);
    gl.clear(gl.COLOR_BUFFER_BIT);

    this.drawBackground(project, opts.bgImage);
    const info = timelineHits(project.segments, timelineT);

    if (info.transition && opts.altSource) {
      const tr = info.transition;
      const p = clamp(tr.progress, 0, 1);
      if (tr.type === "dissolve") {
        this.drawClipLayer(opts.altSource, project, tr.prev, timelineT, opts, 1, 0, 0);
        this.drawClipLayer(source, project, tr.next, timelineT, opts, p, 0, 1);
      } else if (tr.type === "black" || tr.type === "white") {
        const col: [number, number, number] = tr.type === "black" ? [0, 0, 0] : [1, 1, 1];
        if (p < 0.5) {
          this.drawClipLayer(opts.altSource, project, tr.prev, timelineT, opts, 1, 0, 0);
          this.drawSolidRect(0, 0, this.width, this.height, [col[0], col[1], col[2], p * 2], null);
        } else {
          this.drawClipLayer(source, project, tr.next, timelineT, opts, 1, 0, 1);
          this.drawSolidRect(0, 0, this.width, this.height, [col[0], col[1], col[2], (1 - p) * 2], null);
        }
      } else if (tr.type === "push-left" || tr.type === "push-right") {
        const dir = tr.type === "push-left" ? 1 : -1;
        this.drawClipLayer(opts.altSource, project, tr.prev, timelineT, opts, 1, -dir * p * this.width, 0);
        this.drawClipLayer(source, project, tr.next, timelineT, opts, 1, dir * (1 - p) * this.width, 1);
      } else {
        this.drawClipLayer(source, project, tr.next, timelineT, opts, 1, 0, 1);
      }
    } else {
      const hit = info.hits.length ? info.hits[info.hits.length - 1] : null;
      if (hit) this.drawClipLayer(source, project, hit, timelineT, opts, 1, 0, 0);
    }
    // 还原到默认纹理单元，避免影响下一次上传
    gl.activeTexture(gl.TEXTURE0);
    gl.bindVertexArray(null);
  }

  dispose() {
    const gl = this.gl;
    this.canvas.removeEventListener("webglcontextlost", this.lostHandler, false);
    for (const entry of this.shellCache.values()) {
      gl.deleteTexture(entry.back);
      gl.deleteTexture(entry.front);
    }
    this.shellCache.clear();
    gl.deleteTexture(this.bgTex);
    gl.deleteTexture(this.noiseTex);
    gl.deleteTexture(this.videoSlots[0].tex);
    gl.deleteTexture(this.videoSlots[1].tex);
    gl.deleteProgram(this.progTex.program);
    gl.deleteProgram(this.progColor.program);
    gl.deleteProgram(this.progClip.program);
    gl.deleteBuffer(this.vbo);
    gl.deleteVertexArray(this.vao);
  }
}
