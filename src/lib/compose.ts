import type { Project, TitleLayer } from "./types";
import type { StageLayout } from "./scene";
import { computeLayout, hexToRgba } from "./scene";
import { filterCss } from "./colorGrade";
import { clamp, smoothstep, timelineDuration, timelineToSource, timelineHits, visibleRect, zoomAt } from "./zoom";
import { animationAt, effectiveSourceRect, rotationCoverScale } from "./timeline";
import { titleAnimState } from "./titles";

export type FrameSource = HTMLVideoElement | HTMLImageElement | HTMLCanvasElement | null;

export function sourceSize(src: FrameSource, project: Project) {
  if (src && "videoWidth" in src && src.videoWidth > 0) return { w: src.videoWidth, h: src.videoHeight };
  if (src && "naturalWidth" in src && src.naturalWidth > 0) return { w: src.naturalWidth, h: src.naturalHeight };
  return { w: project.asset.width, h: project.asset.height };
}

function roundRectPath(ctx: CanvasRenderingContext2D, x: number, y: number, w: number, h: number, r: number) {
  const rr = Math.max(0, Math.min(r, w / 2, h / 2));
  ctx.beginPath();
  ctx.moveTo(x + rr, y);
  ctx.arcTo(x + w, y, x + w, y + h, rr);
  ctx.arcTo(x + w, y + h, x, y + h, rr);
  ctx.arcTo(x, y + h, x, y, rr);
  ctx.arcTo(x, y, x + w, y, rr);
  ctx.closePath();
}

/* ------------------------------ 静态层缓存 ------------------------------ */
// 背景渐变、外框阴影和样机轮廓在播放过程中不会逐帧变化；缓存到离屏画布后，
// 每帧只做一次 drawImage，避免反复创建渐变、计算大半径 shadowBlur 拖慢预览。

interface OffscreenEntry {
  canvas: HTMLCanvasElement;
  ctx: CanvasRenderingContext2D;
  key: string;
}

function ensureOffscreen(entry: OffscreenEntry | null, key: string, W: number, H: number): OffscreenEntry | null {
  if (typeof document === "undefined") return null;
  if (entry && entry.key === key && entry.canvas.width === W && entry.canvas.height === H) return entry;
  const canvas = entry?.canvas ?? document.createElement("canvas");
  if (canvas.width !== W) canvas.width = W;
  if (canvas.height !== H) canvas.height = H;
  const ctx = entry?.ctx ?? canvas.getContext("2d");
  if (!ctx) return null;
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.clearRect(0, 0, W, H);
  ctx.globalAlpha = 1;
  ctx.filter = "none";
  ctx.shadowColor = "transparent";
  ctx.shadowBlur = 0;
  ctx.shadowOffsetX = 0;
  ctx.shadowOffsetY = 0;
  return { canvas, ctx, key };
}

let bgCache: OffscreenEntry | null = null;
let bgCacheImage: HTMLImageElement | null = null;

function drawBackground(
  ctx: CanvasRenderingContext2D,
  W: number,
  H: number,
  project: Project,
  bgImage?: HTMLImageElement | null
) {
  const scene = project.scene;
  const hasBgImage = !!(bgImage && bgImage.naturalWidth > 0 && bgImage.naturalHeight > 0);
  const key = `${W}x${H}|${scene.bgFrom}|${scene.bgTo}|${scene.bgAngle}`;
  const imageChanged = hasBgImage ? bgCacheImage !== bgImage : bgCacheImage !== null;
  if (!bgCache || bgCache.key !== key || bgCache.canvas.width !== W || bgCache.canvas.height !== H || imageChanged) {
    const next = ensureOffscreen(bgCache, key, W, H);
    if (!next) {
      paintBackgroundRaw(ctx, W, H, project, bgImage);
      return;
    }
    bgCache = next;
    bgCacheImage = hasBgImage ? (bgImage ?? null) : null;
    paintBackgroundRaw(next.ctx, W, H, project, bgImage);
  }
  ctx.drawImage(bgCache.canvas, 0, 0);
}

export function paintBackgroundRaw(
  ctx: CanvasRenderingContext2D,
  W: number,
  H: number,
  project: Project,
  bgImage?: HTMLImageElement | null
) {
  if (bgImage && bgImage.naturalWidth > 0 && bgImage.naturalHeight > 0) {
    // 自定义背景图：等比铺满画布（cover），居中裁切
    const iw = bgImage.naturalWidth;
    const ih = bgImage.naturalHeight;
    const scale = Math.max(W / iw, H / ih);
    const dw = iw * scale;
    const dh = ih * scale;
    ctx.fillStyle = "#0B0913";
    ctx.fillRect(0, 0, W, H);
    ctx.drawImage(bgImage, (W - dw) / 2, (H - dh) / 2, dw, dh);
    return;
  }
  const { bgFrom, bgTo, bgAngle } = project.scene;
  const rad = ((bgAngle - 90) * Math.PI) / 180;
  const dx = Math.cos(rad);
  const dy = Math.sin(rad);
  const cx = W / 2;
  const cy = H / 2;
  const half = Math.max(W, H) * 0.62;
  const grad = ctx.createLinearGradient(cx - dx * half, cy - dy * half, cx + dx * half, cy + dy * half);
  grad.addColorStop(0, bgFrom);
  grad.addColorStop(1, bgTo);
  ctx.fillStyle = grad;
  ctx.fillRect(0, 0, W, H);

  // 柔和的星幕光晕，让画面背景更有层次
  const glow = ctx.createRadialGradient(W * 0.78, H * 0.16, 0, W * 0.78, H * 0.16, Math.max(W, H) * 0.55);
  glow.addColorStop(0, "rgba(46, 107, 255, 0.16)");
  glow.addColorStop(0.5, "rgba(46, 107, 255, 0.045)");
  glow.addColorStop(1, "rgba(46, 107, 255, 0)");
  ctx.fillStyle = glow;
  ctx.fillRect(0, 0, W, H);

  const moon = ctx.createRadialGradient(W * 0.08, H * 0.96, 0, W * 0.08, H * 0.96, Math.max(W, H) * 0.42);
  moon.addColorStop(0, "rgba(207, 224, 255, 0.08)");
  moon.addColorStop(1, "rgba(207, 224, 255, 0)");
  ctx.fillStyle = moon;
  ctx.fillRect(0, 0, W, H);
}

/* ------------------------------ 场景外框与镜头质感 ------------------------------ */

function drawFrameBack(ctx: CanvasRenderingContext2D, layout: StageLayout, scene: Project["scene"]) {
  const f = layout.frame;
  if (f === "none") return;
  const o = layout.outer;
  const bar = layout.barHeight;
  const light = f.endsWith("-light");
  let body = "#111318";
  if (f === "window-light") body = "#F2F4F9";
  else if (f === "window-dark") body = "#1D202B";
  else if (f === "browser-light") body = "#E9EDF5";
  else if (f === "browser-dark") body = "#202431";
  roundRectPath(ctx, o.x, o.y, o.w, o.h, layout.outerRadius);
  ctx.fillStyle = body;
  ctx.fill();
  if (f === "phone" || f === "tablet") {
    ctx.save();
    roundRectPath(ctx, o.x + 0.5, o.y + 0.5, o.w - 1, o.h - 1, layout.outerRadius);
    ctx.strokeStyle = "rgba(255,255,255,0.14)";
    ctx.lineWidth = Math.max(1, layout.minSide * 0.002);
    ctx.stroke();
    ctx.restore();
  }
  if (bar > 0) {
    const cy = o.y + bar * 0.5;
    const dr = Math.max(2, layout.minSide * 0.0062);
    const gap = Math.max(dr * 2.6, layout.minSide * 0.018);
    const startX = o.x + bar * 0.62 + dr;
    const dots = ["#FF5F57", "#FEBC2E", "#28C840"];
    for (let i = 0; i < dots.length; i++) {
      ctx.beginPath();
      ctx.arc(startX + i * gap, cy, dr, 0, Math.PI * 2);
      ctx.fillStyle = dots[i];
      ctx.fill();
      ctx.beginPath();
      ctx.arc(startX + i * gap, cy, dr, 0, Math.PI * 2);
      ctx.strokeStyle = "rgba(0,0,0,0.16)";
      ctx.lineWidth = Math.max(0.6, layout.minSide * 0.0007);
      ctx.stroke();
    }
    if (f.startsWith("browser")) {
      const ax = o.x + o.w * 0.2;
      const aw = o.w * 0.6;
      const ah = bar * 0.56;
      const ay = o.y + bar * 0.22;
      roundRectPath(ctx, ax, ay, aw, ah, ah / 2);
      ctx.fillStyle = light ? "#FFFFFF" : "#141722";
      ctx.fill();
      ctx.strokeStyle = light ? "rgba(20,30,50,0.10)" : "rgba(255,255,255,0.08)";
      ctx.lineWidth = Math.max(1, layout.minSide * 0.001);
      ctx.stroke();
      ctx.beginPath();
      ctx.arc(ax + ah * 0.58, ay + ah / 2, ah * 0.13, 0, Math.PI * 2);
      ctx.fillStyle = light ? "#A6B2C6" : "#5B667A";
      ctx.fill();
    }
  }
  if (f === "tablet") {
    const c = layout.content;
    const portrait = c.w <= c.h;
    const cx = portrait ? c.x + c.w / 2 : c.x - layout.bezel / 2;
    const cy = portrait ? c.y - layout.bezel / 2 : c.y + c.h / 2;
    const cr = Math.max(1.5, layout.bezel * 0.3);
    ctx.beginPath();
    ctx.arc(cx, cy, cr, 0, Math.PI * 2);
    ctx.fillStyle = "#262B38";
    ctx.fill();
    ctx.beginPath();
    ctx.arc(cx, cy, cr * 0.45, 0, Math.PI * 2);
    ctx.fillStyle = "#0C1220";
    ctx.fill();
  }
  void scene;
}

function drawFrameFront(ctx: CanvasRenderingContext2D, layout: StageLayout) {
  if (layout.frame !== "phone") return;
  const c = layout.content;
  const portrait = c.w <= c.h;
  const margin = Math.min(c.w, c.h) * 0.02;
  // 灵动岛（横屏时竖置在左侧）
  let px: number, py: number, pw: number, ph: number;
  if (portrait) {
    pw = c.w * 0.25;
    ph = Math.max(6, Math.min(c.w * 0.07, c.h * 0.045));
    px = c.x + (c.w - pw) / 2;
    py = c.y + margin;
  } else {
    ph = c.h * 0.25;
    pw = Math.max(6, Math.min(c.h * 0.07, c.w * 0.045));
    px = c.x + margin;
    py = c.y + (c.h - ph) / 2;
  }
  roundRectPath(ctx, px, py, pw, ph, Math.min(pw, ph) / 2);
  ctx.fillStyle = "#050608";
  ctx.fill();
  ctx.beginPath();
  ctx.arc(px + pw - Math.min(pw, ph) * 0.62, py + ph / 2, Math.min(pw, ph) * 0.16, 0, Math.PI * 2);
  ctx.fillStyle = "rgba(54, 72, 110, 0.5)";
  ctx.fill();
  // 底部 Home 指示条
  const hh = Math.max(2, Math.min(c.w, c.h) * 0.005);
  const hw = Math.min(c.w * 0.34, c.w - margin * 2);
  const hx = c.x + (c.w - hw) / 2;
  const hy = c.y + c.h - margin - hh;
  roundRectPath(ctx, hx, hy, hw, hh, hh / 2);
  ctx.fillStyle = "rgba(255,255,255,0.62)";
  ctx.fill();
}

let shellCache: OffscreenEntry | null = null;

/** 只缓存外框+阴影的包围盒区域，手机样机等窄画框无需整屏透明 blit。 */
function frameShellBounds(W: number, H: number, layout: StageLayout, scene: Project["scene"]) {
  const o = layout.outer;
  const hasShadow = (scene.shadow ?? 0) > 0;
  const margin = hasShadow ? Math.ceil(layout.shadowBlur * 1.8 + Math.abs(layout.shadowOffsetY) + 8) : 2;
  // 只缓存画布范围内真正可见的区域，手机样机等窄画框无需整屏透明 blit
  const drawX = Math.max(0, Math.floor(o.x - margin));
  const drawY = Math.max(0, Math.floor(o.y - margin));
  const drawW = Math.max(1, Math.min(W, Math.ceil(o.x + o.w + margin)) - drawX);
  const drawH = Math.max(1, Math.min(H, Math.ceil(o.y + o.h + margin)) - drawY);
  const key = [
    drawX, drawY, drawW, drawH,
    layout.frame, scene.frame ?? "none", scene.shadow ?? 0,
    o.x.toFixed(2), o.y.toFixed(2), o.w.toFixed(2), o.h.toFixed(2),
    layout.outerRadius.toFixed(2), layout.barHeight.toFixed(2), layout.bezel.toFixed(2),
    layout.minSide.toFixed(2), layout.shadowAlpha.toFixed(3), layout.shadowBlur.toFixed(2), layout.shadowOffsetY.toFixed(2),
  ].join("|");
  return { drawX, drawY, drawW, drawH, key };
}

function drawFrameShell(ctx: CanvasRenderingContext2D, W: number, H: number, layout: StageLayout, scene: Project["scene"]) {
  const hasShadow = (scene.shadow ?? 0) > 0;
  const hasFrame = layout.frame !== "none";
  if (!hasShadow && !hasFrame) return;
  const b = frameShellBounds(W, H, layout, scene);
  if (!shellCache || shellCache.key !== b.key || shellCache.canvas.width !== b.drawW || shellCache.canvas.height !== b.drawH) {
    if (typeof document === "undefined") {
      paintFrameShellRaw(ctx, layout, scene);
      return;
    }
    const next = ensureOffscreen(shellCache, b.key, b.drawW, b.drawH);
    if (!next) {
      paintFrameShellRaw(ctx, layout, scene);
      return;
    }
    shellCache = next;
    next.ctx.save();
    next.ctx.translate(-b.drawX, -b.drawY);
    paintFrameShellRaw(next.ctx, layout, scene);
    next.ctx.restore();
  }
  ctx.drawImage(shellCache.canvas, b.drawX, b.drawY);
}

export function paintFrameShellRaw(ctx: CanvasRenderingContext2D, layout: StageLayout, scene: Project["scene"]) {
  if ((scene.shadow ?? 0) > 0) {
    const o = layout.outer;
    ctx.save();
    ctx.shadowColor = `rgba(2, 1, 8, ${layout.shadowAlpha})`;
    ctx.shadowBlur = layout.shadowBlur;
    ctx.shadowOffsetY = layout.shadowOffsetY;
    ctx.fillStyle = "#08060F";
    roundRectPath(ctx, o.x, o.y, o.w, o.h, layout.outerRadius);
    ctx.fill();
    ctx.restore();
  }
  drawFrameBack(ctx, layout, scene);
}

const GRAIN_TILE = 128;
let noiseTile: HTMLCanvasElement | null = null;
let grainPattern: CanvasPattern | null = null;
let grainPatternTile: HTMLCanvasElement | null = null;
let grainPatternCtx: CanvasRenderingContext2D | null = null;
function getNoiseTile(): HTMLCanvasElement | null {
  if (noiseTile) return noiseTile;
  if (typeof document === "undefined") return null;
  const tile = document.createElement("canvas");
  tile.width = GRAIN_TILE;
  tile.height = GRAIN_TILE;
  const nctx = tile.getContext("2d");
  if (!nctx) return null;
  const img = nctx.createImageData(GRAIN_TILE, GRAIN_TILE);
  for (let i = 0; i < img.data.length; i += 4) {
    const v = 128 + (Math.random() * 2 - 1) * 48;
    img.data[i] = v;
    img.data[i + 1] = v;
    img.data[i + 2] = v;
    img.data[i + 3] = 255;
  }
  nctx.putImageData(img, 0, 0);
  noiseTile = tile;
  return tile;
}
function getGrainPattern(ctx: CanvasRenderingContext2D): CanvasPattern | null {
  const tile = getNoiseTile();
  if (!tile) return null;
  if (grainPattern && grainPatternTile === tile && grainPatternCtx === ctx) return grainPattern;
  grainPattern = ctx.createPattern(tile, "repeat");
  grainPatternTile = tile;
  grainPatternCtx = ctx;
  return grainPattern;
}

export interface SpotInfo {
  x: number;
  y: number;
  fade: number;
}

export function activeSpotlight(srcT: number, clicks: Project["clicks"], vis: { x: number; y: number; w: number; h: number }, assetIndex = 0): SpotInfo | null {
  let best: { c: Project["clicks"][number]; dt: number } | null = null;
  for (const c of clicks) {
    if (!c.enabled || (c.assetIndex ?? 0) !== assetIndex) continue;
    const dt = srcT - c.t;
    if (dt < 0 || dt > 1.2) continue;
    if (!best || c.t > best.c.t) best = { c, dt };
  }
  if (!best) return null;
  const fade = smoothstep(0, 0.12, best.dt) * (1 - smoothstep(0.75, 1.2, best.dt));
  if (fade <= 0.002) return null;
  const nx = (best.c.x - vis.x) / Math.max(0.0001, vis.w);
  const ny = (best.c.y - vis.y) / Math.max(0.0001, vis.h);
  return { x: nx, y: ny, fade };
}

function drawContentEffects(
  ctx: CanvasRenderingContext2D,
  layout: StageLayout,
  scene: Project["scene"],
  clicks: Project["clicks"],
  srcT: number,
  vis: { x: number; y: number; w: number; h: number },
  assetIndex = 0
) {
  const { x, y, w, h } = layout.content;
  const spot =
    (scene.spotlight ?? 0) > 0.5
      ? activeSpotlight(srcT, clicks, vis, assetIndex)
      : null;
  // 暗角：按内容区尺寸缓存一张透明暗角图，每帧只 drawImage，避免重复创建径向渐变逐像素计算。
  if ((scene.vignette ?? 0) > 0.5) {
    const vw = Math.max(2, Math.round(w));
    const vh = Math.max(2, Math.round(h));
    const vKey = `${vw}x${vh}|${scene.vignette}`;
    if (!vignetteCache || vignetteCache.key !== vKey || vignetteCache.canvas.width !== vw || vignetteCache.canvas.height !== vh) {
      const canvas = vignetteCache?.canvas ?? (typeof document !== "undefined" ? document.createElement("canvas") : null);
      if (canvas) {
        if (canvas.width !== vw) canvas.width = vw;
        if (canvas.height !== vh) canvas.height = vh;
        const vctx = canvas.getContext("2d");
        if (vctx) {
          vctx.clearRect(0, 0, vw, vh);
          const maxA = (scene.vignette / 100) * 0.72;
          const rMax = 0.5 * Math.hypot(vw, vh);
          const grad = vctx.createRadialGradient(vw / 2, vh / 2, 0, vw / 2, vh / 2, rMax);
          grad.addColorStop(0, "rgba(0,0,0,0)");
          grad.addColorStop(0.247, "rgba(0,0,0,0)");
          grad.addColorStop(0.5, `rgba(0,0,0,${maxA * 0.347})`);
          grad.addColorStop(0.7, `rgba(0,0,0,${maxA * 0.8})`);
          grad.addColorStop(0.885, `rgba(0,0,0,${maxA})`);
          grad.addColorStop(1, `rgba(0,0,0,${maxA})`);
          vctx.fillStyle = grad;
          vctx.fillRect(0, 0, vw, vh);
          vignetteCache = { key: vKey, canvas };
        }
      }
    }
    if (vignetteCache && vignetteCache.key === vKey) ctx.drawImage(vignetteCache.canvas, x, y, w, h);
  }
  if (spot && (scene.spotlight ?? 0) > 0.5) {
    const strength = (scene.spotlight / 100) * 0.68 * spot.fade;
    const cx = x + spot.x * w;
    const cy = y + spot.y * h;
    const R = Math.min(w, h) * 0.34;
    const grad = ctx.createRadialGradient(cx, cy, 0, cx, cy, R * 2.05);
    grad.addColorStop(0, "rgba(0,0,0,0)");
    grad.addColorStop(0.488, "rgba(0,0,0,0)");
    grad.addColorStop(0.732, `rgba(0,0,0,${strength * 0.5})`);
    grad.addColorStop(0.976, `rgba(0,0,0,${strength})`);
    grad.addColorStop(1, `rgba(0,0,0,${strength})`);
    ctx.fillStyle = grad;
    ctx.fillRect(x, y, w, h);
  }
  // 胶片颗粒：叠一层细噪点，随播放头轻微移动（固定小瓦片 + 复用 pattern，避免每帧重建整屏噪点）
  if ((scene.grain ?? 0) > 0.5) {
    const pat = getGrainPattern(ctx);
    if (pat) {
      ctx.save();
      ctx.globalCompositeOperation = "overlay";
      ctx.globalAlpha = ctx.globalAlpha * clamp((scene.grain / 100) * 0.5, 0, 1);
      const ox = Math.floor(srcT * 1000) % GRAIN_TILE;
      ctx.translate(ox, 0);
      ctx.fillStyle = pat;
      ctx.fillRect(x - ox, y, w, h);
      ctx.restore();
    }
  }
}

export interface RenderOptions {
  selectedCaptionId?: string | null;
  selectedTitleId?: string | null;
  hideCaptions?: boolean;
  emptyLabel?: string;
  bgImage?: HTMLImageElement | null;
  /** 转场期间用上一片段的第二路视频源 */
  altSource?: FrameSource;
}

let vignetteCache: { key: string; canvas: HTMLCanvasElement } | null = null;
let layerCanvas: HTMLCanvasElement | null = null;
function getLayerCanvas(W: number, H: number): HTMLCanvasElement | null {
  if (typeof document === "undefined") return null;
  if (!layerCanvas) layerCanvas = document.createElement("canvas");
  if (layerCanvas.width !== W) layerCanvas.width = W;
  if (layerCanvas.height !== H) layerCanvas.height = H;
  return layerCanvas;
}

interface ClipHits {
  index: number;
  assetIndex: number;
  sourceT: number;
  localOut: number;
}

function drawRipples(
  ctx: CanvasRenderingContext2D,
  layout: StageLayout,
  project: Project,
  hit: ClipHits,
  eff: { x: number; y: number; w: number; h: number },
  vx: number,
  vy: number,
  vw: number,
  vh: number,
  rotation: number,
  rotScale: number
) {
  if (!project.scene.showClicks) return;
  const active = project.clicks.filter((c) => {
    if (!c.enabled || (c.assetIndex ?? 0) !== hit.assetIndex) return false;
    const dt = hit.sourceT - c.t;
    return dt >= 0 && dt <= 0.72;
  });
  if (!active.length) return;
  const { x, y, w, h } = layout.content;
  const cx = x + w / 2;
  const cy = y + h / 2;
  const rad = (rotation * Math.PI) / 180;
  const cos = Math.cos(rad);
  const sin = Math.sin(rad);
  ctx.save();
  roundRectPath(ctx, x, y, w, h, layout.radius);
  ctx.clip();
  for (const c of active) {
    const dt = hit.sourceT - c.t;
    const p = clamp(dt / 0.72, 0, 1);
    const eased = 1 - Math.pow(1 - p, 3);
    const alpha = Math.pow(1 - p, 1.4);
    const nx = (c.x - eff.x) / Math.max(0.0001, eff.w);
    const ny = (c.y - eff.y) / Math.max(0.0001, eff.h);
    if (nx < -0.04 || nx > 1.04 || ny < -0.04 || ny > 1.04) continue;
    let px = vx + clamp(nx, 0, 1) * vw;
    let py = vy + clamp(ny, 0, 1) * vh;
    const dx = (px - cx) * rotScale;
    const dy = (py - cy) * rotScale;
    px = cx + dx * cos - dy * sin;
    py = cy + dx * sin + dy * cos;
    const unit = Math.min(vw, vh);
    const ringR = (0.014 + 0.05 * eased) * unit;
    ctx.beginPath();
    ctx.arc(px, py, ringR, 0, Math.PI * 2);
    ctx.strokeStyle = `rgba(86, 136, 255, ${0.9 * alpha})`;
    ctx.lineWidth = Math.max(1.5, unit * 0.0075);
    ctx.stroke();
    ctx.beginPath();
    ctx.arc(px, py, unit * 0.011, 0, Math.PI * 2);
    ctx.fillStyle = `rgba(255, 255, 255, ${0.95 * alpha})`;
    ctx.fill();
    ctx.beginPath();
    ctx.arc(px, py, ringR * 0.55, 0, Math.PI * 2);
    ctx.fillStyle = `rgba(46, 107, 255, ${0.16 * alpha})`;
    ctx.fill();
  }
  ctx.restore();
}

/** 画单个片段图层：阴影、外框、裁剪 / 旋转 / 动画后的画面、镜头质感与点击涟漪（不含背景与字幕）。 */
function drawClipLayer(
  ctx: CanvasRenderingContext2D,
  W: number,
  H: number,
  source: FrameSource,
  project: Project,
  hit: ClipHits,
  timelineT: number,
  opts: RenderOptions
) {
  const seg = project.segments[hit.index];
  const src = sourceSize(source, project);
  const srcAspect = src.w / Math.max(1, src.h);
  const layout = computeLayout(W, H, project.scene, srcAspect);
  const { x, y, w, h } = layout.content;
  const anim = animationAt(seg, hit.localOut, W, H);
  const sample = zoomAt(hit.sourceT, project.clicks, project.zoom, timelineT, timelineDuration(project), hit.assetIndex ?? seg.assetIndex ?? 0);
  const vis = visibleRect(sample);
  const eff = effectiveSourceRect(seg.crop, vis);

  ctx.save();
  ctx.globalAlpha = clamp(anim.alpha, 0, 1);

  // 阴影 + 样机 / 窗口 / 浏览器外框（静态层，缓存后每帧只 blit 一次）
  drawFrameShell(ctx, W, H, layout, project.scene);

  // 画面内容区
  const cropPxW = Math.max(1, seg.crop.w * src.w);
  const cropPxH = Math.max(1, seg.crop.h * src.h);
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

  ctx.save();
  roundRectPath(ctx, x, y, w, h, layout.radius);
  ctx.clip();
  ctx.fillStyle = "#0B0913";
  ctx.fillRect(x, y, w, h);

  // 入场 / 出场动画：只在内容框内做缩放和位移
  ctx.save();
  ctx.translate(cx + anim.dx, cy + anim.dy);
  ctx.scale(anim.scale, anim.scale);
  ctx.translate(-cx, -cy);

  if (source) {
    try {
      const cssFilter = filterCss(project.scene);
      const flipped = project.scene.flipH || project.scene.flipV;
      ctx.save();
      ctx.translate(cx, cy);
      if (flipped) ctx.scale(project.scene.flipH ? -1 : 1, project.scene.flipV ? -1 : 1);
      if (seg.rotation) {
        ctx.rotate(rad);
        ctx.scale(rotScale, rotScale);
      }
      ctx.translate(-cx, -cy);
      const useFilter = cssFilter !== "none";
      if (useFilter) ctx.filter = cssFilter;
      ctx.drawImage(
        source,
        eff.x * src.w,
        eff.y * src.h,
        eff.w * src.w,
        eff.h * src.h,
        vx,
        vy,
        vw,
        vh
      );
      if (useFilter) ctx.filter = "none";
      ctx.restore();
    } catch {
      ctx.filter = "none";
      /* 视频帧尚未就绪 */
    }
    drawContentEffects(ctx, layout, project.scene, project.clicks, hit.sourceT, eff, hit.assetIndex ?? seg.assetIndex ?? 0);
    drawRipples(ctx, layout, project, hit, eff, vx, vy, vw, vh, seg.rotation, rotScale);
  } else {
    ctx.fillStyle = "rgba(255,255,255,0.04)";
    ctx.fillRect(x, y, w, h);
    ctx.fillStyle = "rgba(231,226,246,0.55)";
    ctx.font = `500 ${Math.round(H * 0.028)}px "Manrope", "Microsoft YaHei UI", sans-serif`;
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.fillText(opts.emptyLabel ?? "等待画面", W / 2, H / 2);
  }
  ctx.restore();
  ctx.restore();

  // 圆角描边，模拟玻璃边缘
  ctx.save();
  roundRectPath(ctx, x + 0.5, y + 0.5, w - 1, h - 1, layout.radius);
  ctx.strokeStyle = "rgba(255,255,255,0.10)";
  ctx.lineWidth = Math.max(1, W * 0.0012);
  ctx.stroke();
  ctx.restore();
  drawFrameFront(ctx, layout);
  ctx.restore();
}

/**
 * 把当前工程画面合成到 canvas 上。
 * 这里的布局、背景、圆角、自动运镜、裁剪旋转、转场、点击涟漪与字幕，和 Rust 导出器保持同一套几何公式。
 */
export function renderStage(
  ctx: CanvasRenderingContext2D,
  W: number,
  H: number,
  source: FrameSource,
  project: Project,
  timelineT: number,
  opts: RenderOptions = {}
) {
  ctx.save();
  ctx.clearRect(0, 0, W, H);
  drawBackground(ctx, W, H, project, opts.bgImage);

  const src = sourceSize(source, project);
  const layout = computeLayout(W, H, project.scene, src.w / Math.max(1, src.h));
  const { hits, transition } = timelineHits(project.segments, timelineT);

  if (transition && opts.altSource) {
    const prev = transition.prev;
    const next = transition.next;
    const p = clamp(transition.progress, 0, 1);
    const drawPrev = () =>
      drawClipLayer(ctx, W, H, opts.altSource ?? null, project, prev, timelineT, opts);
    const drawNext = () =>
      drawClipLayer(ctx, W, H, source, project, next, timelineT, opts);
    if (transition.type === "dissolve") {
      drawPrev();
      const lc = getLayerCanvas(W, H);
      const lctx = lc?.getContext("2d");
      if (lc && lctx) {
        lctx.clearRect(0, 0, W, H);
        lctx.save();
        drawClipLayer(lctx, W, H, source, project, next, timelineT, opts);
        lctx.restore();
        ctx.save();
        ctx.globalAlpha = p;
        ctx.drawImage(lc, 0, 0);
        ctx.restore();
      } else {
        drawNext();
      }
    } else if (transition.type === "black" || transition.type === "white") {
      const color = transition.type === "black" ? "0,0,0" : "255,255,255";
      if (p < 0.5) {
        drawPrev();
        ctx.save();
        ctx.fillStyle = `rgba(${color},${p * 2})`;
        ctx.fillRect(0, 0, W, H);
        ctx.restore();
      } else {
        drawNext();
        ctx.save();
        ctx.fillStyle = `rgba(${color},${(1 - p) * 2})`;
        ctx.fillRect(0, 0, W, H);
        ctx.restore();
      }
    } else if (transition.type === "push-left" || transition.type === "push-right") {
      const dir = transition.type === "push-left" ? 1 : -1;
      ctx.save();
      ctx.translate(-dir * p * W, 0);
      drawPrev();
      ctx.restore();
      ctx.save();
      ctx.translate(dir * (1 - p) * W, 0);
      drawNext();
      ctx.restore();
    } else {
      drawNext();
    }
  } else {
    const hit = hits.length ? hits[hits.length - 1] : null;
    if (hit) drawClipLayer(ctx, W, H, source, project, hit, timelineT, opts);
  }

  // 字幕（转场期间只画一次，避免重影）
  if (!opts.hideCaptions) {
    for (const cap of project.captions) {
      if (timelineT < cap.start || timelineT > cap.end) continue;
      const enter = smoothstep(cap.start, cap.start + 0.18, timelineT);
      const exit = 1 - smoothstep(cap.end - 0.16, cap.end, timelineT);
      const alpha = clamp(enter * exit, 0, 1);
      if (alpha <= 0.001) continue;
      drawCaption(ctx, W, H, cap.text, cap.text2, alpha, (1 - enter) * H * 0.012, project.scene);
    }
  }

  // 独立标题图层（叠在画面与字幕之上；转场期间同样只画一次）
  for (const title of project.titles ?? []) {
    drawTitleLayer(ctx, W, H, title, timelineT, opts.selectedTitleId === title.id);
  }

  void layout;
  ctx.restore();
}

/**
 * 绘制一条独立标题图层：位置 (x, y) 为标题框中心，字号按画布高度百分比换算。
 * 布局比例与 src-tauri/src/exporter.rs 的 build_title_raster / composite_title、Android FrameRenderer 对齐。
 */
export function drawTitleLayer(
  ctx: CanvasRenderingContext2D,
  W: number,
  H: number,
  title: TitleLayer,
  time: number,
  selected = false
) {
  const anim = titleAnimState(title, time);
  if (!anim || anim.alpha <= 0.001) return;
  const rawText = typeof title.text === "string" ? title.text : "";
  const rawSub = typeof title.subtext === "string" ? title.subtext : "";
  const hasSub = rawSub.trim().length > 0;
  let lines = rawText.length ? rawText.split(/\r?\n/) : [];
  if (!lines.some((l) => l.trim().length > 0) && !hasSub) {
    if (!selected) return;
    lines = ["（空标题）"];
  }

  const baseFs = Math.max(10, H * (Number(title.size) / 100));
  const baseFs2 = baseFs * 0.46;
  const bold = title.bold !== false;
  const fontStack = `"Microsoft YaHei UI", "Noto Sans SC", "PingFang SC", sans-serif`;
  const font1Base = `${bold ? 700 : 500} ${baseFs}px ${fontStack}`;
  const font2Base = `500 ${baseFs2}px "Manrope", "Microsoft YaHei UI", "Noto Sans SC", sans-serif`;

  // 先按基准字号测量，超宽时整体等比缩小，保证文字不冲出画布
  ctx.save();
  let maxMeasured = 0;
  if (lines.length) {
    ctx.font = font1Base;
    for (const line of lines) maxMeasured = Math.max(maxMeasured, ctx.measureText(line).width);
  }
  if (hasSub) {
    ctx.font = font2Base;
    maxMeasured = Math.max(maxMeasured, ctx.measureText(rawSub).width);
  }
  const maxTextW = W * 0.86;
  const fit = maxMeasured > maxTextW && maxMeasured > 0 ? maxTextW / maxMeasured : 1;
  const fs = baseFs * fit;
  const fs2 = baseFs2 * fit;
  const font1 = `${bold ? 700 : 500} ${fs}px ${fontStack}`;
  const font2 = `500 ${fs2}px "Manrope", "Microsoft YaHei UI", "Noto Sans SC", sans-serif`;
  const padX = fs * 0.62;
  const padY = fs * 0.34;
  const lineH1 = fs * 1.18;
  const lineH2 = fs2 * 1.35;
  const gap = hasSub && lines.length ? fs * 0.12 : 0;
  const boxW = Math.max(4, maxMeasured * fit + padX * 2);
  const boxH = Math.max(4, padY * 2 + lines.length * lineH1 + gap + (hasSub ? lineH2 : 0));
  const cx = (W * clamp(Number(title.x) || 0, 0, 100)) / 100;
  const cy = (H * clamp(Number(title.y) || 0, 0, 100)) / 100;
  const bx = cx - boxW / 2;
  const by = cy - boxH / 2;
  const align = title.align === "left" || title.align === "right" ? title.align : "center";
  const anchorX = align === "left" ? bx + padX : align === "right" ? bx + boxW - padX : cx;
  const bgAlpha = clamp((Number(title.bgOpacity) || 0) / 100, 0, 1);
  const color = /^#[0-9a-fA-F]{6}$/.test(title.color || "") ? title.color : "#FFFFFF";
  const bgColor = /^#[0-9a-fA-F]{6}$/.test(title.bgColor || "") ? title.bgColor : "#0B1220";

  ctx.globalAlpha = anim.alpha;
  // 以标题框中心缩放，并叠加上浮位移
  ctx.translate(cx, cy + anim.dyEm * fs);
  ctx.scale(anim.scale, anim.scale);
  ctx.translate(-cx, -cy);

  if (bgAlpha > 0.005) {
    const radius = Math.min(boxH * 0.34, fs * 0.42);
    roundRectPath(ctx, bx, by, boxW, boxH, radius);
    ctx.fillStyle = hexToRgba(bgColor, bgAlpha);
    ctx.fill();
    ctx.strokeStyle = "rgba(255, 255, 255, 0.08)";
    ctx.lineWidth = Math.max(1, H * 0.0014);
    ctx.stroke();
  }

  ctx.textAlign = align;
  ctx.textBaseline = "middle";
  const placeholder = lines[0] === "（空标题）";
  ctx.font = font1;
  // 轻投影：浅色画面上也能看清白字（三端一致的固定偏移影）
  if (!placeholder) {
    ctx.fillStyle = "rgba(0, 0, 0, 0.42)";
    for (let i = 0; i < lines.length; i += 1) {
      const lineY = by + padY + lineH1 * (i + 0.5);
      ctx.fillText(lines[i], anchorX + fs * 0.03, lineY + fs * 0.045, maxTextW);
    }
  }
  ctx.fillStyle = placeholder ? "rgba(255,255,255,0.55)" : color;
  for (let i = 0; i < lines.length; i += 1) {
    const lineY = by + padY + lineH1 * (i + 0.5);
    ctx.fillText(lines[i], anchorX, lineY, maxTextW);
  }
  if (hasSub) {
    ctx.font = font2;
    ctx.fillStyle = "rgba(0, 0, 0, 0.32)";
    const subY = by + padY + lines.length * lineH1 + gap + lineH2 * 0.5;
    ctx.fillText(rawSub, anchorX + fs2 * 0.03, subY + fs2 * 0.045, maxTextW);
    ctx.globalAlpha = anim.alpha * 0.82;
    ctx.fillStyle = color;
    ctx.fillText(rawSub, anchorX, subY, maxTextW);
  }

  if (selected) {
    ctx.globalAlpha = 0.9;
    const pad = Math.max(6, H * 0.012);
    roundRectPath(ctx, bx - pad, by - pad, boxW + pad * 2, boxH + pad * 2, Math.min(14, fs * 0.3));
    ctx.setLineDash([Math.max(4, H * 0.008), Math.max(3, H * 0.006)]);
    ctx.strokeStyle = "rgba(72, 128, 255, 0.95)";
    ctx.lineWidth = Math.max(1.5, H * 0.0022);
    ctx.stroke();
    ctx.setLineDash([]);
  }
  ctx.restore();
}

export function drawCaption(
  ctx: CanvasRenderingContext2D,
  W: number,
  H: number,
  text: string,
  text2: string | undefined,
  alpha: number,
  offsetY: number,
  scene: Project["scene"]
) {
  const fs = Math.round(H * ((scene.captionSize ?? 4.4) / 100));
  const fs2 = Math.round(fs * 0.68);
  const font1 = `700 ${fs}px "Microsoft YaHei UI", "Noto Sans SC", "PingFang SC", sans-serif`;
  const font2 = `500 ${fs2}px "Manrope", "Microsoft YaHei UI", sans-serif`;
  const textColor = scene.captionColor || "#FFFFFF";
  const bgAlpha = clamp((scene.captionBg ?? 73) / 100, 0, 1);
  ctx.save();
  ctx.textAlign = "center";
  ctx.textBaseline = "middle";
  ctx.font = font1;
  const w1 = ctx.measureText(text).width;
  let w2 = 0;
  if (text2) {
    ctx.font = font2;
    w2 = ctx.measureText(text2).width;
  }
  const padX = fs * 0.55;
  const padY = fs * 0.3;
  const lineH1 = fs * 1.22;
  const lineH2 = fs2 * 1.35;
  const boxW = Math.min(W * 0.92, Math.max(w1, w2) + padX * 2);
  const boxH = padY * 2 + lineH1 + (text2 ? lineH2 * 0.92 : 0);
  const cx = W / 2;
  const bottom = H * ((scene.captionBottom ?? 88.5) / 100);
  const bx = cx - boxW / 2;
  const by = bottom - boxH + offsetY;

  ctx.globalAlpha = alpha;
  if (bgAlpha > 0.005) {
    ctx.fillStyle = `rgba(9, 7, 18, ${bgAlpha})`;
    roundRectPath(ctx, bx, by, boxW, boxH, fs * 0.26);
    ctx.fill();
    ctx.strokeStyle = "rgba(255, 255, 255, 0.08)";
    ctx.lineWidth = Math.max(1, H * 0.0014);
    ctx.stroke();
  }

  ctx.shadowColor = "rgba(0, 0, 0, 0.55)";
  ctx.shadowBlur = fs * 0.12;
  ctx.shadowOffsetY = 2;
  ctx.fillStyle = textColor;
  ctx.font = font1;
  ctx.fillText(text, cx, by + padY + lineH1 * 0.46, W * 0.88);
  if (text2) {
    ctx.font = font2;
    ctx.globalAlpha = alpha * 0.82;
    ctx.fillStyle = textColor;
    ctx.fillText(text2, cx, by + padY + lineH1 + lineH2 * 0.42, W * 0.88);
  }
  ctx.restore();
}

/* ------------------------------ GPU 预览用绘制辅助 ------------------------------ */

/** 画在画面内容区之上的前景层：细描边 + 手机样机灵动岛 / Home 条（WebGL 合成时作为独立纹理叠在视频之上）。 */
export function paintFrameFrontLayer(ctx: CanvasRenderingContext2D, W: number, H: number, layout: StageLayout) {
  const { x, y, w, h } = layout.content;
  ctx.save();
  roundRectPath(ctx, x + 0.5, y + 0.5, w - 1, h - 1, layout.radius);
  ctx.strokeStyle = "rgba(255,255,255,0.10)";
  ctx.lineWidth = Math.max(1, W * 0.0012);
  ctx.stroke();
  ctx.restore();
  drawFrameFront(ctx, layout);
}

export interface OverlayRenderOptions {
  altSource?: FrameSource;
  selectedCaptionId?: string | null;
  selectedTitleId?: string | null;
  hideCaptions?: boolean;
}

/** 当前时刻是否有需要 2D 叠加层绘制的内容（点击涟漪 / 字幕 / 标题）。 */
export function hasStageOverlay(project: Project, timelineT: number, selectedTitleId?: string | null): boolean {
  for (const cap of project.captions) {
    if (timelineT >= cap.start && timelineT <= cap.end) return true;
  }
  for (const title of project.titles ?? []) {
    if (timelineT < title.start || timelineT > title.end) continue;
    const anim = titleAnimState(title, timelineT);
    if (anim && anim.alpha > 0.001) return true;
  }
  if (project.scene.showClicks) {
    const info = timelineHits(project.segments, timelineT);
    const hits: ClipHits[] = info.transition ? [info.transition.prev, info.transition.next] : info.hits.length ? [info.hits[info.hits.length - 1]] : [];
    for (const hit of hits) {
      for (const c of project.clicks) {
        if (!c.enabled || (c.assetIndex ?? 0) !== hit.assetIndex) continue;
        const dt = hit.sourceT - c.t;
        if (dt >= 0 && dt <= 0.72) return true;
      }
    }
  }
  void selectedTitleId;
  return false;
}

function clipRippleGeometry(
  W: number,
  H: number,
  source: FrameSource,
  project: Project,
  hit: ClipHits,
  timelineT: number
) {
  const seg = project.segments[hit.index];
  if (!seg) return null;
  const src = sourceSize(source, project);
  const layout = computeLayout(W, H, project.scene, src.w / Math.max(1, src.h));
  const { x, y, w, h } = layout.content;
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
  const cropPxW = Math.max(1, seg.crop.w * src.w);
  const cropPxH = Math.max(1, seg.crop.h * src.h);
  const cropAspect = cropPxW / cropPxH;
  let vw = w;
  let vh = w / cropAspect;
  if (vh > h) {
    vh = h;
    vw = h * cropAspect;
  }
  const vx = x + (w - vw) / 2;
  const vy = y + (h - vh) / 2;
  const rotScale = seg.rotation ? rotationCoverScale(seg.rotation, cropAspect) : 1;
  const anim = animationAt(seg, hit.localOut, W, H);
  return { layout, seg, eff, vx, vy, vw, vh, rotScale, anim, cx: x + w / 2, cy: y + h / 2 };
}

/** 只画叠加层（点击涟漪、字幕、独立标题），配合 WebGL 主画面使用；调用方负责决定是否需要重绘。 */
export function renderStageOverlay(
  ctx: CanvasRenderingContext2D,
  W: number,
  H: number,
  source: FrameSource,
  project: Project,
  timelineT: number,
  opts: OverlayRenderOptions = {}
) {
  ctx.save();
  ctx.clearRect(0, 0, W, H);
  const info = timelineHits(project.segments, timelineT);
  const drawHitRipples = (src: FrameSource, hit: ClipHits, tx: number) => {
    if (!src) return;
    const g = clipRippleGeometry(W, H, src, project, hit, timelineT);
    if (!g) return;
    ctx.save();
    ctx.globalAlpha = clamp(g.anim.alpha, 0, 1);
    ctx.translate(tx, 0);
    ctx.translate(g.cx + g.anim.dx, g.cy + g.anim.dy);
    ctx.scale(g.anim.scale, g.anim.scale);
    ctx.translate(-g.cx, -g.cy);
    drawRipples(ctx, g.layout, project, hit, g.eff, g.vx, g.vy, g.vw, g.vh, g.seg.rotation, g.rotScale);
    ctx.restore();
  };
  if (info.transition && opts.altSource) {
    const tr = info.transition;
    const p = clamp(tr.progress, 0, 1);
    const push = tr.type === "push-left" || tr.type === "push-right";
    const dir = tr.type === "push-left" ? 1 : -1;
    const txPrev = push ? -dir * p * W : 0;
    const txNext = push ? dir * (1 - p) * W : 0;
    drawHitRipples(opts.altSource, tr.prev, txPrev);
    drawHitRipples(source, tr.next, txNext);
  } else if (info.hits.length) {
    drawHitRipples(source, info.hits[info.hits.length - 1], 0);
  }

  if (!opts.hideCaptions) {
    for (const cap of project.captions) {
      if (timelineT < cap.start || timelineT > cap.end) continue;
      const enter = smoothstep(cap.start, cap.start + 0.18, timelineT);
      const exit = 1 - smoothstep(cap.end - 0.16, cap.end, timelineT);
      const alpha = clamp(enter * exit, 0, 1);
      if (alpha <= 0.001) continue;
      drawCaption(ctx, W, H, cap.text, cap.text2, alpha, (1 - enter) * H * 0.012, project.scene);
    }
  }
  for (const title of project.titles ?? []) {
    drawTitleLayer(ctx, W, H, title, timelineT, opts.selectedTitleId === title.id);
  }
  ctx.restore();
}
