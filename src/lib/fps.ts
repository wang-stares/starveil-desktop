/** 录制与导出帧率：统一在 15–240 fps 之间按 1 fps 无级调节，覆盖 120/144/165/180/185/240Hz 高刷设备 */
export const FPS_MIN = 15;
export const FPS_MAX = 240;
export const FPS_DEFAULT = 30;
export const FPS_PRESETS = [24, 30, 50, 60, 90, 120, 144, 165, 180, 185, 240] as const;

/** 把任意输入收拢到合法整数帧率；非法值回退到 fallback（默认 30） */
export function clampFps(value: number, fallback = FPS_DEFAULT): number {
  if (typeof value !== "number" || !Number.isFinite(value)) return fallback;
  return Math.max(FPS_MIN, Math.min(FPS_MAX, Math.round(value)));
}

/** 按素材帧率挑一个合适的默认导出帧率（25/30/50/60/120/240 等），过小或异常时回到 30 */
export function fpsFromAsset(assetFps: number): number {
  if (typeof assetFps !== "number" || !Number.isFinite(assetFps) || assetFps < FPS_MIN) return FPS_DEFAULT;
  return clampFps(assetFps);
}
