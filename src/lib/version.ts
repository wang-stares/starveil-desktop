import pkg from "../../package.json";

/** 应用版本号统一从 package.json 读取，避免界面与安装包版本各说各话。 */
export const APP_VERSION: string = pkg.version;

/** 开发阶段只允许 0.x（严格低于 1.0.0）。 */
export function isDevelopmentVersion(version: string): boolean {
  const m = /^(\d+)\.(\d+)\.(\d+)/.exec(version.trim().replace(/^v/i, ""));
  return !!m && Number(m[1]) < 1;
}

export const IS_DEV_VERSION: boolean = isDevelopmentVersion(APP_VERSION);
