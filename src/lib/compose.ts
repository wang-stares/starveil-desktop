import type { Project } from "./types";
import { computeLayout, hexToRgba } from "./scene";
import { clamp, smoothstep, timelineToSource, visibleRect, zoomAt } from "./zoom";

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

function drawBackground(ctx: CanvasRenderingContext2D, W: number, H: number, project: Project) {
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
  glow.addColorStop(0, "rgba(155, 123, 255, 0.16)");
  glow.addColorStop(0.5, "rgba(155, 123, 255, 0.04)");
  glow.addColorStop(1, "rgba(155, 123, 255, 0)");
  ctx.fillStyle = glow;
  ctx.fillRect(0, 0, W, H);

  const moon = ctx.createRadialGradient(W * 0.08, H * 0.96, 0, W * 0.08, H * 0.96, Math.max(W, H) * 0.42);
  moon.addColorStop(0, "rgba(244, 230, 198, 0.07)");
  moon.addColorStop(1, "rgba(244, 230, 198, 0)");
  ctx.fillStyle = moon;
  ctx.fillRect(0, 0, W, H);
}

export interface RenderOptions {
  selectedCaptionId?: string | null;
  hideCaptions?: boolean;
  emptyLabel?: string;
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
  drawBackground(ctx, W, H, project);

  const src = sourceSize(source, project);
  const srcAspect = src.w / src.h;
  const layout = computeLayout(W, H, project.scene, srcAspect);
  const { x, y, w, h } = layout.content;
  const hit = timelineToSource(project.segments, timelineT);
  const srcT = hit ? hit.sourceT : 0;

  // 阴影
  if (project.scene.shadow > 0) {
    ctx.save();
    ctx.shadowColor = `rgba(2, 1, 8, ${layout.shadowAlpha})`;
    ctx.shadowBlur = layout.shadowBlur;
    ctx.shadowOffsetY = layout.shadowOffsetY;
    ctx.fillStyle = "#08060F";
    roundRectPath(ctx, x, y, w, h, layout.radius);
    ctx.fill();
    ctx.restore();
  }

  // 画面
  const sample = zoomAt(srcT, project.clicks, project.zoom);
  const vis = visibleRect(sample);
  ctx.save();
  roundRectPath(ctx, x, y, w, h, layout.radius);
  ctx.clip();
  ctx.fillStyle = "#0B0913";
  ctx.fillRect(x, y, w, h);
  if (source) {
    try {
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
    } catch {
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
      ctx.strokeStyle = `rgba(232, 220, 255, ${0.85 * alpha})`;
      ctx.lineWidth = Math.max(1.5, unit * 0.0075);
      ctx.stroke();
      ctx.beginPath();
      ctx.arc(cx, cy, unit * 0.011, 0, Math.PI * 2);
      ctx.fillStyle = `rgba(255, 250, 240, ${0.95 * alpha})`;
      ctx.fill();
      ctx.beginPath();
      ctx.arc(cx, cy, ringR * 0.55, 0, Math.PI * 2);
      ctx.fillStyle = `rgba(190, 168, 255, ${0.14 * alpha})`;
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