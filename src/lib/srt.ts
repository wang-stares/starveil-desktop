import type { Caption } from "./types";
import { newId } from "./scene";

function toMs(s: string) {
  const m = s.trim().match(/(\d+):(\d+):(\d+)[,.](\d+)/);
  if (!m) return 0;
  return Number(m[1]) * 3600000 + Number(m[2]) * 60000 + Number(m[3]) * 1000 + Number(m[4].padEnd(3, "0").slice(0, 3));
}

export function parseSrt(content: string): Caption[] {
  const blocks = content.replace(/\r/g, "").split(/\n{2,}/);
  const out: Caption[] = [];
  for (const block of blocks) {
    const lines = block.split("\n").filter(Boolean);
    if (lines.length < 2) continue;
    const timeLineIdx = lines.findIndex((l) => l.includes("-->"));
    if (timeLineIdx < 0) continue;
    const [a, b] = lines[timeLineIdx].split("-->");
    const start = toMs(a) / 1000;
    const end = toMs(b) / 1000;
    const textLines = lines.slice(timeLineIdx + 1);
    const text = textLines[0]?.trim() ?? "";
    const text2 = textLines.slice(1).join(" ").trim();
    if (text && end > start) {
      out.push({ id: newId("cap"), start, end, text, ...(text2 ? { text2 } : {}) });
    }
  }
  return out.sort((x, y) => x.start - y.start);
}

function pad(n: number, l = 2) {
  return String(Math.floor(n)).padStart(l, "0");
}

function msToSrt(sec: number) {
  const ms = Math.max(0, Math.round(sec * 1000));
  const h = ms / 3600000;
  const m = (ms % 3600000) / 60000;
  const s = (ms % 60000) / 1000;
  return `${pad(h)}:${pad(m)}:${pad(s)},${pad(ms % 1000, 3)}`;
}

export function toSrt(captions: Caption[]): string {
  return captions
    .slice()
    .sort((a, b) => a.start - b.start)
    .map((c, i) => `${i + 1}\n${msToSrt(c.start)} --> ${msToSrt(c.end)}\n${c.text}${c.text2 ? "\n" + c.text2 : ""}\n`)
    .join("\n");
}