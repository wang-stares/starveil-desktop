import React, { useEffect, useRef, useState } from "react";
import { X } from "lucide-react";
import { clampFps, FPS_MAX, FPS_MIN, FPS_PRESETS } from "../lib/fps";

export function Segmented<T extends string>({
  options,
  value,
  onChange,
  size = "md",
  full = false,
}: {
  options: { value: T; label: React.ReactNode; title?: string }[];
  value: T;
  onChange: (v: T) => void;
  size?: "sm" | "md";
  full?: boolean;
}) {
  return (
    <div className={`seg ${size === "sm" ? "seg-sm" : ""} ${full ? "seg-full" : ""}`} role="tablist">
      {options.map((o) => (
        <button
          key={o.value}
          type="button"
          title={o.title}
          role="tab"
          aria-selected={value === o.value}
          className={`seg-item ${value === o.value ? "is-active" : ""}`}
          onClick={() => onChange(o.value)}
        >
          {o.label}
        </button>
      ))}
    </div>
  );
}

export function Toggle({
  checked,
  onChange,
  disabled,
  label,
}: {
  checked: boolean;
  onChange: (v: boolean) => void;
  disabled?: boolean;
  label?: string;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      disabled={disabled}
      className={`toggle ${checked ? "is-on" : ""}`}
      onClick={() => onChange(!checked)}
    >
      <span className="toggle-knob" />
    </button>
  );
}

export function Slider({
  label,
  value,
  min,
  max,
  step = 1,
  unit = "",
  defaultValue,
  onChange,
  format,
  hint,
}: {
  label?: string;
  value: number;
  min: number;
  max: number;
  step?: number;
  unit?: string;
  defaultValue?: number;
  onChange: (v: number) => void;
  format?: (v: number) => string;
  hint?: string;
}) {
  const pct = Math.max(0, Math.min(100, ((value - min) / (max - min)) * 100));
  return (
    <div className="slider-row" title={hint}>
      {label && (
        <div className="slider-head">
          <span className="slider-label">{label}</span>
          <span className="slider-value mono">{format ? format(value) : `${Number(value.toFixed(2))}${unit}`}</span>
        </div>
      )}
      <input
        type="range"
        className="slider"
        style={{ ["--fill" as string]: `${pct}%` }}
        min={min}
        max={max}
        step={step}
        value={value}
        onChange={(e) => onChange(Number(e.target.value))}
        onDoubleClick={() => {
          if (defaultValue !== undefined) onChange(defaultValue);
        }}
      />
    </div>
  );
}

/** 帧率无级调节：15–240 fps 连续滑杆 + 常用帧率快捷键 */
export function FpsPicker({
  value,
  onChange,
  caption,
}: {
  value: number;
  onChange: (v: number) => void;
  caption?: string;
}) {
  const v = clampFps(value);
  const pct = ((v - FPS_MIN) / (FPS_MAX - FPS_MIN)) * 100;
  return (
    <div className="fps-picker">
      <div className="fps-picker-head">
        <span className="fps-picker-caption">{caption ?? `15–${FPS_MAX} 帧无级调节`}</span>
        <span className="fps-picker-value mono">{v} fps</span>
      </div>
      <input
        type="range"
        className="slider fps-range"
        aria-label="帧率"
        min={FPS_MIN}
        max={FPS_MAX}
        step={1}
        value={v}
        style={{ ["--fill" as string]: `${pct}%` }}
        onChange={(e) => onChange(clampFps(Number(e.target.value)))}
      />
      <div className="fps-picker-foot">
        <span className="fps-picker-hint">常用</span>
        <div className="fps-presets">
          {FPS_PRESETS.map((n) => (
            <button
              key={n}
              type="button"
              className={`fps-preset ${v === n ? "is-active" : ""}`}
              aria-pressed={v === n}
              onClick={() => onChange(n)}
            >
              {n}
            </button>
          ))}
        </div>
        <span className="fps-picker-range mono">
          {FPS_MIN}–{FPS_MAX}
        </span>
      </div>
    </div>
  );
}

export function Modal({
  open,
  onClose,
  children,
  width = 520,
  className = "",
  dismissable = true,
}: {
  open: boolean;
  onClose: () => void;
  children: React.ReactNode;
  width?: number | string;
  className?: string;
  dismissable?: boolean;
}) {
  useEffect(() => {
    if (!open || !dismissable) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        onClose();
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [open, dismissable, onClose]);
  if (!open) return null;
  return (
    <div className="modal-backdrop" onMouseDown={(e) => e.target === e.currentTarget && dismissable && onClose()}>
      <div className={`modal-card ${className}`} style={{ width }} role="dialog" aria-modal="true">
        {children}
      </div>
    </div>
  );
}

export function ModalHeader({ title, sub, onClose }: { title: string; sub?: string; onClose?: () => void }) {
  return (
    <div className="modal-head">
      <div>
        <div className="modal-title">{title}</div>
        {sub && <div className="modal-sub">{sub}</div>}
      </div>
      {onClose && (
        <button type="button" className="icon-btn" onClick={onClose} aria-label="关闭">
          <X size={16} />
        </button>
      )}
    </div>
  );
}

export function Popover({
  trigger,
  children,
  align = "right",
  width = 260,
  className = "",
}: {
  trigger: (open: boolean, toggle: () => void) => React.ReactNode;
  children: (close: () => void) => React.ReactNode;
  align?: "left" | "right";
  width?: number;
  className?: string;
}) {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const onDown = (e: MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) setOpen(false);
    };
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && setOpen(false);
    window.addEventListener("mousedown", onDown);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("mousedown", onDown);
      window.removeEventListener("keydown", onKey);
    };
  }, [open]);
  return (
    <div className="popover-anchor" ref={ref}>
      {trigger(open, () => setOpen((v) => !v))}
      {open && (
        <div className={`popover-menu popover-${align} ${className}`} style={{ width }}>
          {children(() => setOpen(false))}
        </div>
      )}
    </div>
  );
}

export function Kbd({ children }: { children: React.ReactNode }) {
  return <kbd className="kbd">{children}</kbd>;
}

export function ColorDot({ color, size = 18 }: { color: string; size?: number }) {
  return <span className="color-dot" style={{ width: size, height: size, background: color }} />;
}
export function ConfirmDialog({
  open,
  title,
  sub,
  confirmLabel = "确认",
  cancelLabel = "取消",
  danger = false,
  onCancel,
  onConfirm,
}: {
  open: boolean;
  title: string;
  sub?: string;
  confirmLabel?: string;
  cancelLabel?: string;
  danger?: boolean;
  onCancel: () => void;
  onConfirm: () => void;
}) {
  return (
    <Modal open={open} onClose={onCancel} width={430}>
      <div className="confirm-body">
        <div className="confirm-title">{title}</div>
        {sub && <div className="confirm-sub">{sub}</div>}
        <div className="confirm-actions">
          <button type="button" className="btn btn-ghost" onClick={onCancel}>
            {cancelLabel}
          </button>
          <button type="button" className={`btn ${danger ? "btn-danger" : "btn-primary"}`} onClick={onConfirm}>
            {confirmLabel}
          </button>
        </div>
      </div>
    </Modal>
  );
}
