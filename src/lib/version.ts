import pkg from "../../package.json";

/** 应用版本号统一从 package.json 读取，避免界面与安装包版本各说各话。 */
export const APP_VERSION: string = pkg.version;
