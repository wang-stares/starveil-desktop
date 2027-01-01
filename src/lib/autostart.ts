import { api } from "./tauri";

const STORAGE_KEY = "starveil.autostart.enabled";

/** 解析本机保存的开机自启动偏好；从未设置过时默认开启。 */
export function parseAutostartPreference(raw: string | null): boolean {
  return raw !== "0";
}

export function loadAutostartPreference(): boolean {
  try {
    return parseAutostartPreference(localStorage.getItem(STORAGE_KEY));
  } catch {
    return true;
  }
}

export function saveAutostartPreference(enabled: boolean): void {
  try {
    localStorage.setItem(STORAGE_KEY, enabled ? "1" : "0");
  } catch {
    /* 本地存储不可用时仍尝试写入系统设置 */
  }
}

/** 启动时把偏好同步到系统注册表，保证默认开启且用户关闭后不会再次自动写回。 */
export async function syncAutostartPreference(): Promise<void> {
  await api.setAutostart(loadAutostartPreference());
}

/** 切换开机自启动：保存偏好并写入系统；失败时恢复原偏好并抛出错误。 */
export async function applyAutostartPreference(enabled: boolean): Promise<void> {
  const prev = loadAutostartPreference();
  saveAutostartPreference(enabled);
  try {
    await api.setAutostart(enabled);
  } catch (err) {
    saveAutostartPreference(prev);
    throw err;
  }
}
