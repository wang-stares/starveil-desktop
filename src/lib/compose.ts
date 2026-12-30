import type { Project } from "./types";
import type { StageLayout } from "./scene";
import { computeLayout, hexToRgba } from "./scene";
import { filterCss } from "./colorGrade";
import { clamp, smoothstep, timelineDuration, timelineToSource, visibleRect, zoomAt } from "./zoom";

export type FrameSource = HTMLVideoElement | HTMLImageElement | HTMLCanvasElement | null;

function sourceSize(src: FrameSource, project: Project) {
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

function drawBackground(ctx: CanvasRenderingContext2D, W: number, H: number, project: Project, bgImage?: HTMLImageElement | null) {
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

let noiseTile: HTMLCanvasElement | null = null;
let noiseKey = "";
function getNoiseTile(w: number, h: number): HTMLCanvasElement | null {
  const tw = Math.max(64, Math.floor(w));
  const th = Math.max(64, Math.floor(h));
  const key = `${tw}x${th}`;
  if (noiseTile && noiseKey === key) return noiseTile;
  if (typeof document === "undefined") return null;
  const tile = document.createElement("canvas");
  tile.width = tw;
  tile.height = th;
  const nctx = tile.getContext("2d");
  if (!nctx) return null;
  const img = nctx.createImageData(tw, th);
  for (let i = 0; i < img.data.length; i += 4) {
    const v = 128 + (Math.random() * 2 - 1) * 48;
    img.data[i] = v;
    img.data[i + 1] = v;
    img.data[i + 2] = v;
    img.data[i + 3] = 255;
  }
  nctx.putImageData(img, 0, 0);
  noiseTile = tile;
  noiseKey = key;
  return tile;
}

interface SpotInfo {
  x: number;
  y: number;
  fade: number;
}

function activeSpotlight(srcT: number, clicks: Project["clicks"], vis: { x: number; y: number; w: number; h: number }): SpotInfo | null {
  let best: { c: Project["clicks"][number]; dt: number } | null = null;
  for (const c of clicks) {
    if (!c.enabled) continue;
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
  vis: { x: number; y: number; w: number; h: number }
) {
  const { x, y, w, h } = layout.content;
  const spot = (scene.spotlight ?? 0) > 0.5 ? activeSpotlight(srcT, clicks, vis) : null;
  // 暗角：径向渐变压暗四角，边缘比中心更暗
  if ((scene.vignette ?? 0) > 0.5) {
    const maxA = (scene.vignette / 100) * 0.72;
    const rMax = 0.5 * Math.hypot(w, h);
    const cx = x + w / 2;
    const cy = y + h / 2;
    const grad = ctx.createRadialGradient(cx, cy, 0, cx, cy, rMax);
    grad.addColorStop(0, "rgba(0,0,0,0)");
    grad.addColorStop(0.247, "rgba(0,0,0,0)");
    grad.addColorStop(0.5, `rgba(0,0,0,${maxA * 0.347})`);
    grad.addColorStop(0.7, `rgba(0,0,0,${maxA * 0.8})`);
    grad.addColorStop(0.885, `rgba(0,0,0,${maxA})`);
    grad.addColorStop(1, `rgba(0,0,0,${maxA})`);
    ctx.fillStyle = grad;
    ctx.fillRect(x, y, w, h);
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
  // 胶片颗粒：叠一层细噪点，随播放头轻微移动
  if ((scene.grain ?? 0) > 0.5) {
    const tw = ctx.canvas.width;
    const th = ctx.canvas.height;
    const tile = getNoiseTile(tw, th);
    if (tile) {
      const pat = ctx.createPattern(tile, "repeat");
      if (pat) {
        ctx.save();
        ctx.globalCompositeOperation = "overlay";
        ctx.globalAlpha = clamp((scene.grain / 100) * 0.5, 0, 1);
        const ox = Math.floor(srcT * 1000) % tw;
        ctx.translate(ox, 0);
        ctx.fillStyle = pat;
        ctx.fillRect(x - ox, y, w, h);
        ctx.restore();
      }
    }
  }
}

export interface RenderOptions {
  selectedCaptionId?: string | null;
  hideCaptions?: boolean;
  emptyLabel?: string;
  bgImage?: HTMLImageElement | null;
}

/**
 * 把当前工程画面合成到 canvas 上。
 * 这里的布局、背景、圆角、自动运镜、点击涟漪与字幕，和 Rust 导出器保持同一套几何公式。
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
  const srcAspect = src.w / src.h;
  const layout = computeLayout(W, H, project.scene, srcAspect);
  const { x, y, w, h } = layout.content;
  const hit = timelineToSource(project.segments, timelineT);
  const srcT = hit ? hit.sourceT : 0;

  // 阴影（落在样机 / 窗口外框上）
  if (project.scene.shadow > 0) {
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

  // 样机 / 窗口 / 浏览器外框
  drawFrameBack(ctx, layout, project.scene);

  // 画面
  const sample = zoomAt(srcT, project.clicks, project.zoom, timelineT, timelineDuration(project));
  const vis = visibleRect(sample);
  ctx.save();
  roundRectPath(ctx, x, y, w, h, layout.radius);
  ctx.clip();
  ctx.fillStyle = "#0B0913";
  ctx.fillRect(x, y, w, h);
  if (source) {
    try {
      const cssFilter = filterCss(project.scene);
      const flipped = project.scene.flipH || project.scene.flipV;
      if (flipped) {
        ctx.save();
        ctx.translate(x + w / 2, y + h / 2);
        ctx.scale(project.scene.flipH ? -1 : 1, project.scene.flipV ? -1 : 1);
        ctx.translate(-(x + w / 2), -(y + h / 2));
      }
      ctx.filter = cssFilter;
      ctx.drawImage(
        source,
        vis.x * src.w,
        vis.y * src.h,
        vis.w * src.w,
        vis.h * src.h,
        x,
        y,
        w,
        h
      );
      ctx.filter = "none";
      if (flipped) ctx.restore();
    } catch {
      ctx.filter = "none";
      /* 视频帧尚未就绪 */
    }
  } else {
    ctx.fillStyle = "rgba(255,255,255,0.04)";
    ctx.fillRect(x, y, w, h);
    ctx.fillStyle = "rgba(231,226,246,0.55)";
    ctx.font = `500 ${Math.round(H * 0.028)}px "Manrope", "Microsoft YaHei UI", sans-serif`;
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.fillText(opts.emptyLabel ?? "等待画面", W / 2, H / 2);
  }
  drawContentEffects(ctx, layout, project.scene, project.clicks, srcT, vis);
  ctx.restore();

  // 圆角描边，模拟玻璃边缘
  ctx.save();
  roundRectPath(ctx, x + 0.5, y + 0.5, w - 1, h - 1, layout.radius);
  ctx.strokeStyle = "rgba(255,255,255,0.10)";
  ctx.lineWidth = Math.max(1, W * 0.0012);
  ctx.stroke();
  ctx.restore();

  // 点击涟漪与光标星点
  if (project.scene.showClicks && hit) {
    ctx.save();
    roundRectPath(ctx, x, y, w, h, layout.radius);
    ctx.clip();
    for (const c of project.clicks) {
      if (!c.enabled) continue;
      const dt = srcT - c.t;
      if (dt < 0 || dt > 0.72) continue;
      const p = clamp(dt / 0.72, 0, 1);
      const eased = 1 - Math.pow(1 - p, 3);
      const alpha = Math.pow(1 - p, 1.4);
      // 点击点映射到当前取景画面
      const nx = (c.x - vis.x) / vis.w;
      const ny = (c.y - vis.y) / vis.h;
      if (nx < -0.08 || nx > 1.08 || ny < -0.08 || ny > 1.08) continue;
      // 只显示可见区域内（提前按可见范围判断，避免缩放后偏移到画外）
      if (c.x < vis.x || c.x > vis.x + vis.w || c.y < vis.y || c.y > vis.y + vis.h) continue;
      const cx = x + nx * w;
      const cy = y + ny * h;
      const unit = w / srcAspect > h ? h : w / srcAspect; // 近似取景短边
      const ringR = (0.014 + 0.05 * eased) * unit;
      ctx.beginPath();
      ctx.arc(cx, cy, ringR, 0, Math.PI * 2);
      ctx.strokeStyle = `rgba(86, 136, 255, ${0.9 * alpha})`;
      ctx.lineWidth = Math.max(1.5, unit * 0.0075);
      ctx.stroke();
      ctx.beginPath();
      ctx.arc(cx, cy, unit * 0.011, 0, Math.PI * 2);
      ctx.fillStyle = `rgba(255, 255, 255, ${0.95 * alpha})`;
      ctx.fill();
      ctx.beginPath();
      ctx.arc(cx, cy, ringR * 0.55, 0, Math.PI * 2);
      ctx.fillStyle = `rgba(46, 107, 255, ${0.16 * alpha})`;
      ctx.fill();
    }
    ctx.restore();
  }

  // 字幕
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

  // 手机灵动岛与 Home 指示条画在最上层
  drawFrameFront(ctx, layout);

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