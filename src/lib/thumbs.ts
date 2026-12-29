const thumbCache = new Map<string, string[]>();

function waitEvent(el: HTMLVideoElement, name: string, timeout = 8000): Promise<void> {
  return new Promise((resolve, reject) => {
    const t = window.setTimeout(() => {
      cleanup();
      reject(new Error(`timeout:${name}`));
    }, timeout);
    const ok = () => {
      cleanup();
      resolve();
    };
    const bad = () => {
      cleanup();
      reject(new Error("media error"));
    };
    const cleanup = () => {
      window.clearTimeout(t);
      el.removeEventListener(name, ok);
      el.removeEventListener("error", bad);
    };
    el.addEventListener(name, ok, { once: true });
    el.addEventListener("error", bad, { once: true });
  });
}

export async function generateThumbs(url: string, duration: number, count = 12): Promise<string[]> {
  const key = `${url}|${count}|${duration}`;
  const hit = thumbCache.get(key);
  if (hit) return hit;
  const video = document.createElement("video");
  video.muted = true;
  video.preload = "auto";
  video.playsInline = true;
  video.src = url;
  const out: string[] = [];
  try {
    if (video.readyState < 1) await waitEvent(video, "loadedmetadata");
    const canvas = document.createElement("canvas");
    canvas.width = 192;
    canvas.height = 108;
    const ctx = canvas.getContext("2d");
    if (!ctx) return [];
    const dur = Math.min(duration || video.duration || 1, video.duration || duration || 1);
    for (let i = 0; i < count; i++) {
      const t = Math.min(Math.max(0.02, ((i + 0.5) / count) * dur), Math.max(0.02, dur - 0.05));
      await new Promise<void>((resolve, reject) => {
        const timer = window.setTimeout(() => resolve(), 2500);
        const done = () => {
          window.clearTimeout(timer);
          video.removeEventListener("seeked", done);
          resolve();
        };
        video.addEventListener("seeked", done, { once: true });
        video.currentTime = t;
        window.setTimeout(() => {
          if (video.readyState < 2) reject(new Error("no frame"));
        }, 2600);
      }).catch(() => {});
      try {
        ctx.drawImage(video, 0, 0, canvas.width, canvas.height);
        out.push(canvas.toDataURL("image/jpeg", 0.72));
      } catch {
        break;
      }
    }
  } catch {
    /* 无法解码时退回占位封面 */
  } finally {
    video.removeAttribute("src");
    video.load();
  }
  if (out.length) thumbCache.set(key, out);
  return out;
}

const posterCache = new Map<string, string>();

export async function getPoster(url: string, duration: number): Promise<string | null> {
  if (posterCache.has(url)) return posterCache.get(url) ?? null;
  const thumbs = await generateThumbs(url, duration, 1);
  const poster = thumbs[0] ?? null;
  if (poster) posterCache.set(url, poster);
  return poster;
}

export function getCachedThumbs(url: string, duration: number, count = 12): string[] | null {
  return thumbCache.get(`${url}|${count}|${duration}`) ?? null;
}