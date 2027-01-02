import raw from "../../CHANGELOG.md?raw";

export interface ReleaseSection {
  heading: string;
  items: string[];
}

export interface ReleaseNote {
  version: string;
  title: string;
  sections: ReleaseSection[];
}

const VERSION_RE = /^##\s+v?(\d+\.\d+\.\d+)(?:\s*[·\-—]\s*(.*))?$/;

/** 解析仓库根目录的 CHANGELOG.md，供启动公告和「关于与更新」展示。 */
export function parseChangelog(markdown: string): ReleaseNote[] {
  const releases: ReleaseNote[] = [];
  let current: ReleaseNote | null = null;
  let section: ReleaseSection | null = null;
  for (const rawLine of markdown.split(/\r?\n/)) {
    const line = rawLine.trim();
    const versionMatch = VERSION_RE.exec(line);
    if (versionMatch) {
      current = { version: versionMatch[1], title: (versionMatch[2] ?? "").trim(), sections: [] };
      releases.push(current);
      section = null;
      continue;
    }
    if (!current) continue;
    const sectionMatch = /^###\s+(.+)$/.exec(line);
    if (sectionMatch) {
      section = { heading: sectionMatch[1].trim(), items: [] };
      current.sections.push(section);
      continue;
    }
    const itemMatch = /^[-*]\s+(.+)$/.exec(line);
    if (itemMatch && section) {
      section.items.push(itemMatch[1].trim());
    }
  }
  return releases.filter((r) => r.sections.length > 0);
}

/** 把「**短标题：** 说明」拆成标题与正文；没有加粗标题时整条作为正文。 */
export function splitReleaseItem(item: string): { lead: string; body: string } {
  const m = /^\*\*(.+?)\*\*\s*(.*)$/.exec(item.trim());
  if (!m) return { lead: "", body: item.trim() };
  return { lead: m[1].trim(), body: m[2].trim() };
}

export const RELEASES: ReleaseNote[] = parseChangelog(raw);

export function findRelease(version: string, list: ReleaseNote[] = RELEASES): ReleaseNote | null {
  return list.find((r) => r.version === version) ?? null;
}
