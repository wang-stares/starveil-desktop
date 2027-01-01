//! 内置版本更新公告：解析随程序打包的 CHANGELOG.md，供启动弹窗与设置页展示。

#[derive(Debug, Clone)]
pub struct ReleaseSection {
    pub heading: String,
    pub items: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct ReleaseNote {
    pub version: String,
    pub title: String,
    pub sections: Vec<ReleaseSection>,
}

fn clean_md(text: &str) -> String {
    text.replace("**", "").trim().to_string()
}

/// 把 CHANGELOG.md 拆成按版本倒序排列的公告。
pub fn parse_changelog(raw: &str) -> Vec<ReleaseNote> {
    let mut out: Vec<ReleaseNote> = Vec::new();
    let mut cur: Option<ReleaseNote> = None;
    let mut section: Option<ReleaseSection> = None;
    for line in raw.lines() {
        let l = line.trim();
        if let Some(rest) = l.strip_prefix("## ") {
            if let Some(mut note) = cur.take() {
                if let Some(sec) = section.take() {
                    if !sec.items.is_empty() { note.sections.push(sec); }
                }
                out.push(note);
            }
            let mut parts = rest.splitn(2, '·');
            let ver_raw = parts.next().unwrap_or("").trim();
            let version = ver_raw.trim_start_matches('v').trim().to_string();
            let title = parts.next().unwrap_or("").trim().to_string();
            cur = Some(ReleaseNote { version, title, sections: Vec::new() });
        } else if let Some(rest) = l.strip_prefix("### ") {
            if let Some(note) = cur.as_mut() {
                if let Some(sec) = section.take() {
                    if !sec.items.is_empty() { note.sections.push(sec); }
                }
                section = Some(ReleaseSection { heading: rest.trim().to_string(), items: Vec::new() });
            }
        } else if let Some(rest) = l.strip_prefix("- ") {
            if let Some(sec) = section.as_mut() {
                let item = clean_md(rest);
                if !item.is_empty() { sec.items.push(item); }
            }
        } else if !l.is_empty() && !l.starts_with('#') {
            // 续行并入上一条公告
            if let Some(sec) = section.as_mut() {
                if let Some(last) = sec.items.last_mut() {
                    last.push(' ');
                    last.push_str(&clean_md(l));
                }
            }
        }
    }
    if let Some(mut note) = cur.take() {
        if let Some(sec) = section.take() {
            if !sec.items.is_empty() { note.sections.push(sec); }
        }
        out.push(note);
    }
    out
}

pub fn all_releases() -> Vec<ReleaseNote> {
    parse_changelog(include_str!("../../CHANGELOG.md"))
}

pub fn current_release() -> Option<ReleaseNote> {
    let ver = env!("CARGO_PKG_VERSION");
    all_releases().into_iter().find(|r| r.version == ver)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_versions_and_sections_in_order() {
        let raw = "# 更新公告\n\n## v0.19.1 · 版本更新公告\n\n### 新增\n\n- **版本公告：** 启动时展示本版更新内容。\n- 第二条说明。\n\n## v0.19.0 · 全原生重写\n\n### 变更\n\n- 第一条。\n";
        let list = parse_changelog(raw);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].version, "0.19.1");
        assert_eq!(list[0].title, "版本更新公告");
        assert_eq!(list[0].sections[0].heading, "新增");
        assert_eq!(list[0].sections[0].items[0], "版本公告： 启动时展示本版更新内容。");
        assert_eq!(list[1].version, "0.19.0");
    }

    #[test]
    fn current_release_matches_package_version() {
        let cur = current_release().expect("当前版本的更新公告必须存在");
        assert_eq!(cur.version, env!("CARGO_PKG_VERSION"));
        assert!(!cur.sections.is_empty());
    }
}
