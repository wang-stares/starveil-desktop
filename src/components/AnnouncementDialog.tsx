import { useState } from "react";
import { Modal, ModalHeader } from "./ui";
import { APP_VERSION } from "../lib/version";
import { findRelease, RELEASES, splitReleaseItem, type ReleaseNote } from "../lib/announcements";

function ReleaseBody({ release }: { release: ReleaseNote }) {
  return (
    <div className="announcement-sections">
      {release.sections.map((section) => (
        <section className="announcement-section" key={section.heading}>
          <h4>{section.heading}</h4>
          <ul>
            {section.items.map((item, i) => {
              const { lead, body } = splitReleaseItem(item);
              return (
                <li key={i}>
                  {lead && <strong>{lead}</strong>}
                  {lead && body ? " " : ""}
                  {body}
                </li>
              );
            })}
          </ul>
        </section>
      ))}
    </div>
  );
}

/** 当前版本的更新公告：启动时弹出一次，也可以在设置里重新打开。 */
export function AnnouncementDialog({ open, onClose }: { open: boolean; onClose: () => void }) {
  const release = findRelease(APP_VERSION);
  if (!release) return null;
  return (
    <Modal open={open} onClose={onClose} width={640}>
      <ModalHeader
        title={`v${release.version} 更新公告`}
        sub={release.title || "星幕版本更新"}
        onClose={onClose}
      />
      <div className="announcement-body">
        <ReleaseBody release={release} />
      </div>
      <div className="modal-foot">
        <span className="modal-hint">之后也可以在「设置 → 关于与更新 → 查看更新公告」重新查看</span>
        <button type="button" className="btn btn-primary" onClick={onClose}>
          知道了
        </button>
      </div>
    </Modal>
  );
}

/** 设置里的历史更新公告列表（按版本倒序）。 */
export function ReleaseHistoryDialog({ open, onClose }: { open: boolean; onClose: () => void }) {
  const [version, setVersion] = useState(APP_VERSION);
  const release = findRelease(version) ?? RELEASES[0] ?? null;
  if (!release) return null;
  return (
    <Modal open={open} onClose={onClose} width={680}>
      <ModalHeader title="版本更新公告" sub="星幕每个版本的改动记录" onClose={onClose} />
      <div className="release-history">
        <div className="release-history-list">
          {RELEASES.map((r) => (
            <button
              key={r.version}
              type="button"
              className={`release-history-item ${r.version === release.version ? "is-active" : ""}`}
              onClick={() => setVersion(r.version)}
            >
              <b>v{r.version}</b>
              <span>{r.title || "版本更新"}</span>
            </button>
          ))}
        </div>
        <div className="release-history-body">
          <div className="release-history-head">
            <strong>v{release.version}</strong>
            <span>{release.title}</span>
          </div>
          <ReleaseBody release={release} />
        </div>
      </div>
      <div className="modal-foot">
        <span className="modal-hint">完整历史同时记录在仓库 CHANGELOG.md 中</span>
        <button type="button" className="btn btn-primary" onClick={onClose}>
          关闭
        </button>
      </div>
    </Modal>
  );
}
