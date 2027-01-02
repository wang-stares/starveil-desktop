import { useEffect, useMemo, useRef, useState } from "react";
import { Check, Pipette } from "lucide-react";
import { hexToHsv, hsvToHex, normalizeHex, type Hsv } from "../lib/color";
import { Modal, ModalHeader } from "./ui";

export const PICKER_SWATCHES = [
  "#FFFFFF",
  "#E8ECFF",
  "#2E6BFF",
  "#6F8CFF",
  "#7C5CFF",
  "#22397D",
  "#0C3A56",
  "#35275F",
  "#12141C",
  "#080D1F",
];

function clamp01(v: number) {
  return Math.min(1, Math.max(0, v));
}

function hueCss(h: number) {
  return `hsl(${h}, 100%, 50%)`;
}

/** 浅色底上用深色文字，深色底上用白字。 */
function inkOn(hex: string) {
  const h = hexToHsv(hex);
  return h && h.v > 0.62 && h.s < 0.55 ? "#111827" : "#FFFFFF";
}

/**
 * 星幕自绘 HSV 取色器：饱和度 / 明度方块 + 色相条 + 十六进制输入 + 快捷色板，新旧颜色并排对比。
 * 与 Android 端 ColorPickerDialog 使用同一套算法（src/lib/color.ts ↔ core/ColorMath.kt）。
 */
export function ColorPickerDialog({
  title,
  initial,
  swatches = PICKER_SWATCHES,
  onClose,
  onApply,
}: {
  title: string;
  initial: string;
  swatches?: string[];
  onClose: () => void;
  onApply: (hex: string) => void;
}) {
  const oldHex = normalizeHex(initial) ?? "#FFFFFF";
  const initialHsv = useMemo<Hsv>(() => hexToHsv(oldHex) ?? { h: 0, s: 0, v: 1 }, [oldHex]);
  const [hsv, setHsv] = useState<Hsv>(initialHsv);
  const [hex, setHex] = useState(oldHex);
  const [input, setInput] = useState(oldHex.slice(1));
  const [inputBad, setInputBad] = useState(false);
  const svRef = useRef<HTMLDivElement>(null);
  const hueRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    setHsv(initialHsv);
    setHex(oldHex);
    setInput(oldHex.slice(1));
    setInputBad(false);
  }, [initialHsv, oldHex]);

  const applyHsv = (next: Hsv) => {
    const nh = { h: ((next.h % 360) + 360) % 360, s: clamp01(next.s), v: clamp01(next.v) };
    setHsv(nh);
    const hx = hsvToHex(nh.h, nh.s, nh.v);
    setHex(hx);
    setInput(hx.slice(1));
    setInputBad(false);
  };

  const commitInput = (raw: string) => {
    const norm = normalizeHex(raw);
    if (!norm) {
      setInputBad(raw.trim().length > 0);
      return;
    }
    const next = hexToHsv(norm);
    if (!next) return;
    setHsv(next);
    setHex(norm);
    setInput(norm.slice(1));
    setInputBad(false);
  };

  const pickSV = (e: React.PointerEvent<HTMLDivElement>) => {
    const el = svRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    const s = clamp01((e.clientX - rect.left) / Math.max(1, rect.width));
    const v = 1 - clamp01((e.clientY - rect.top) / Math.max(1, rect.height));
    applyHsv({ ...hsv, s, v });
  };

  const pickHue = (e: React.PointerEvent<HTMLDivElement>) => {
    const el = hueRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    const x = clamp01((e.clientX - rect.left) / Math.max(1, rect.width));
    applyHsv({ ...hsv, h: x * 359.9 });
  };

  const startSV = (e: React.PointerEvent<HTMLDivElement>) => {
    e.preventDefault();
    e.currentTarget.setPointerCapture(e.pointerId);
    pickSV(e);
  };
  const moveSV = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!e.currentTarget.hasPointerCapture(e.pointerId)) return;
    pickSV(e);
  };
  const startHue = (e: React.PointerEvent<HTMLDivElement>) => {
    e.preventDefault();
    e.currentTarget.setPointerCapture(e.pointerId);
    pickHue(e);
  };
  const moveHue = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!e.currentTarget.hasPointerCapture(e.pointerId)) return;
    pickHue(e);
  };

  const hueColor = hueCss(hsv.h);

  return (
    <Modal open onClose={onClose} width={430}>
      <ModalHeader title={title} sub="拖动选色，或直接输入十六进制色值" onClose={onClose} />
      <div className="cp-body">
        <div
          ref={svRef}
          className="cp-sv"
          style={{
            backgroundColor: hueColor,
            backgroundImage:
              "linear-gradient(to top, #000000, rgba(0,0,0,0)), linear-gradient(to right, #ffffff, rgba(255,255,255,0))",
          }}
          onPointerDown={startSV}
          onPointerMove={moveSV}
        >
          <span className="cp-sv-dot" style={{ left: `${hsv.s * 100}%`, top: `${(1 - hsv.v) * 100}%` }} />
        </div>

        <div
          ref={hueRef}
          className="cp-hue"
          onPointerDown={startHue}
          onPointerMove={moveHue}
          role="slider"
          aria-label="色相"
          aria-valuemin={0}
          aria-valuemax={360}
          aria-valuenow={Math.round(hsv.h)}
        >
          <span className="cp-hue-dot" style={{ left: `${(hsv.h / 360) * 100}%` }} />
        </div>

        <div className="cp-compare">
          <div className="cp-chip" style={{ background: oldHex, color: inkOn(oldHex) }}>
            <span>原来</span>
            <em className="mono">{oldHex}</em>
          </div>
          <div className="cp-chip" style={{ background: hex, color: inkOn(hex) }}>
            <span>新的</span>
            <em className="mono">{hex}</em>
          </div>
        </div>

        <div className="cp-hex-row">
          <div className={`cp-hex-field ${inputBad ? "is-bad" : ""}`}>
            <span className="hash">#</span>
            <input
              className="mono"
              value={input}
              maxLength={7}
              spellCheck={false}
              aria-label="十六进制色值"
              onChange={(e) => {
                const v = e.target.value.replace(/[^0-9a-fA-F#]/g, "").replace(/#/g, "").slice(0, 6);
                setInput(v);
                commitInput(v);
              }}
              onBlur={() => {
                if (!normalizeHex(input)) {
                  setInput(hex.slice(1));
                  setInputBad(false);
                }
              }}
            />
          </div>
          <div className="cp-hsv-read mono">
            H {Math.round(hsv.h)}° · S {Math.round(hsv.s * 100)}% · V {Math.round(hsv.v * 100)}%
          </div>
        </div>

        <div className="cp-swatches">
          {swatches.map((sw) => {
            const norm = normalizeHex(sw) ?? "#FFFFFF";
            const active = norm === hex;
            return (
              <button
                key={norm}
                type="button"
                className={`cp-swatch ${active ? "is-active" : ""}`}
                style={{ background: norm }}
                title={norm}
                aria-label={`使用颜色 ${norm}`}
                onClick={() => {
                  const next = hexToHsv(norm);
                  if (next) applyHsv(next);
                }}
              >
                {active && <Check size={13} color={inkOn(norm)} strokeWidth={3} />}
              </button>
            );
          })}
        </div>

        <div className="cp-foot">
          <span className="cp-tip">
            <Pipette size={13} /> 改完点「使用这个颜色」，可随时 Ctrl+Z 撤回
          </span>
          <div className="cp-actions">
            <button type="button" className="btn btn-ghost" onClick={onClose}>
              取消
            </button>
            <button type="button" className="btn btn-primary" onClick={() => onApply(hex)}>
              使用这个颜色
            </button>
          </div>
        </div>
      </div>
    </Modal>
  );
}