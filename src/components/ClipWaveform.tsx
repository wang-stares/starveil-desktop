import { useEffect, useRef, useState } from "react";

interface Props {
  peaks: number[];
  sourceStart: number;
  sourceEnd: number;
  assetDuration: number;
}

/** 叠在画面片段缩略图上的原声波形：只显示当前片段用到的源区间，随片段宽度自适应。 */
export function ClipWaveform({ peaks, sourceStart, sourceEnd, assetDuration }: Props) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const [width, setWidth] = useState(0);

  useEffect(() => {
    const cv = canvasRef.current;
    if (!cv) return;
    const host = cv.parentElement;
    const measure = () => setWidth(Math.max(1, Math.round(host?.clientWidth ?? cv.clientWidth)));
    measure();
    if (!host || typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(measure);
    ro.observe(host);
    return () => ro.disconnect();
  }, []);

  useEffect(() => {
    const cv = canvasRef.current;
    if (!cv || !width) return;
    const dpr = Math.min(2, window.devicePixelRatio || 1);
    const cssH = 40;
    cv.width = Math.max(1, Math.round(width * dpr));
    cv.height = Math.round(cssH * dpr);
    const ctx = cv.getContext("2d");
    if (!ctx) return;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, width, cssH);
    if (!peaks.length) return;

    const total = Math.max(0.001, assetDuration);
    const s0 = Math.max(0, Math.min(total, sourceStart));
    const s1 = Math.max(s0 + 0.001, Math.min(total, sourceEnd));
    const maxH = cssH - 2;
    const step = 2;
    ctx.fillStyle = "rgba(255, 255, 255, 0.78)";
    for (let x = 0; x < width; x += step) {
      const frac = (x + step / 2) / width;
      const srcT = s0 + frac * (s1 - s0);
      const idx = Math.min(peaks.length - 1, Math.max(0, Math.floor((srcT / total) * peaks.length)));
      const amp = Math.min(1, Math.max(0, peaks[idx] ?? 0));
      const h = Math.max(1.5, amp * maxH);
      ctx.fillRect(x, cssH - h, Math.max(1.2, step - 0.6), h);
    }
  }, [peaks, sourceStart, sourceEnd, assetDuration, width]);

  return (
    <div className="tl-clip-wave" aria-hidden="true">
      <canvas ref={canvasRef} />
    </div>
  );
}
