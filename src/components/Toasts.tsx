import { CheckCircle2, Info, TriangleAlert, X } from "lucide-react";
import { useApp } from "../store/app";

export function Toasts() {
  const toasts = useApp((s) => s.toasts);
  const dismiss = useApp((s) => s.dismissToast);
  if (!toasts.length) return null;
  return (
    <div className="toasts" role="status" aria-live="polite">
      {toasts.map((t) => (
        <div key={t.id} className={`toast toast-${t.tone}`}>
          {t.tone === "ok" ? <CheckCircle2 size={15} /> : t.tone === "warn" ? <TriangleAlert size={15} /> : <Info size={15} />}
          <span>{t.message}</span>
          <button type="button" onClick={() => dismiss(t.id)} aria-label="关闭提示">
            <X size={13} />
          </button>
        </div>
      ))}
    </div>
  );
}