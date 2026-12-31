import { useState } from "react";
import type { PointerEvent } from "react";
import { hexToHsv, hsvToHex } from "../../lib/annotate";
import type { ArrowStyle, Style } from "../../lib/annotate";
import arrowCurved from "../../assets/annotate/arrow-curved.svg";
import arrowDouble from "../../assets/annotate/arrow-double.svg";
import arrowStraight from "../../assets/annotate/arrow-straight.svg";
import arrowTapered from "../../assets/annotate/arrow-tapered.svg";
import eyedropper from "../../assets/annotate/eyedropper.svg";
import plus from "../../assets/annotate/plus.svg";

export const SWATCHES = [
  { name: "Pink", color: "#F5245F" },
  { name: "Red", color: "#E5484D" },
  { name: "Orange", color: "#E08A14" },
  { name: "Yellow", color: "#FFD84D" },
  { name: "Green", color: "#1F9D63" },
  { name: "Blue", color: "#2F6BF2" },
  { name: "Purple", color: "#8252E0" }
];
const WIDTHS = [2, 4, 6, 8, 12, 16];
const ARROWS: { arrow: ArrowStyle; name: string; icon: string }[] = [
  { arrow: "straight", name: "Straight arrow", icon: arrowStraight },
  { arrow: "curved", name: "Curved arrow", icon: arrowCurved },
  { arrow: "tapered", name: "Tapered arrow", icon: arrowTapered },
  { arrow: "double", name: "Double arrow", icon: arrowDouble }
];
const PALETTE_KEY = "owl.annotate.palette";
const DEFAULT_PALETTE = ["#0B1330", "#4AC6FF", "#FFB199"];
const HEX = /^#[0-9a-f]{6}$/i;

function loadPalette(): string[] {
  try {
    const stored: unknown = JSON.parse(localStorage.getItem(PALETTE_KEY) ?? "null");
    if (Array.isArray(stored)) return stored.filter((c): c is string => typeof c === "string" && HEX.test(c));
  } catch {
    // A damaged value falls back to the starting palette.
  }
  return DEFAULT_PALETTE;
}

type EyeDropperWindow = { EyeDropper?: new () => { open: () => Promise<{ sRGBHex: string }> } };

export function ColorPopover({ color, onColor, onGestureEnd }: {
  color: string;
  onColor: (color: string, gesture?: string) => void;
  onGestureEnd: () => void;
}) {
  const [palette, setPalette] = useState(loadPalette);
  // What is being typed, until it makes a whole colour.
  const [typed, setTyped] = useState<string | null>(null);
  const hsv = hexToHsv(color);
  const [hue, setHue] = useState(hsv.h);
  // Greys carry no hue of their own, so the bar keeps the one it was on.
  const shownHue = hsv.s === 0 || hsv.v === 0 ? hue : hsv.h;
  const Picker = (window as EyeDropperWindow).EyeDropper;

  function pick(event: PointerEvent<HTMLDivElement>) {
    const box = event.currentTarget.getBoundingClientRect();
    const s = Math.min(Math.max((event.clientX - box.left) / (box.width || 1), 0), 1);
    const v = 1 - Math.min(Math.max((event.clientY - box.top) / (box.height || 1), 0), 1);
    onColor(hsvToHex({ h: shownHue, s, v }), "color");
  }

  function remember() {
    const next = [...palette.filter((saved) => saved !== color), color].slice(-6);
    setPalette(next);
    localStorage.setItem(PALETTE_KEY, JSON.stringify(next));
  }

  const swatch = (value: string, name: string) => (
    <button
      key={value}
      type="button"
      className="annotate-swatch"
      style={{ background: value }}
      aria-label={name}
      title={name}
      aria-pressed={value === color}
      onClick={() => onColor(value)}
    />
  );

  return (
    <section className="annotate-popover annotate-color-popover" aria-label="Color">
      <h2>Color</h2>
      <div className="annotate-swatches">{SWATCHES.map((item) => swatch(item.color, item.name))}</div>
      <div
        className="annotate-shade"
        style={{ backgroundColor: hsvToHex({ h: shownHue, s: 1, v: 1 }) }}
        aria-hidden="true"
        onPointerDown={(event) => {
          event.currentTarget.setPointerCapture?.(event.pointerId);
          pick(event);
        }}
        onPointerMove={(event) => { if (event.buttons === 1) pick(event); }}
        onPointerUp={onGestureEnd}
        onPointerCancel={onGestureEnd}
      >
        <span style={{ left: `${hsv.s * 100}%`, top: `${(1 - hsv.v) * 100}%` }} />
      </div>
      <input
        type="range"
        className="annotate-hue"
        aria-label="Hue"
        min={0}
        max={359}
        value={Math.round(shownHue)}
        onChange={(event) => {
          const h = Number(event.target.value);
          setHue(h);
          onColor(hsvToHex({ h, s: hsv.s || 1, v: hsv.v || 1 }), "color");
        }}
        onPointerUp={onGestureEnd}
        onBlur={onGestureEnd}
      />
      <div className="annotate-hex-row">
        <input
          className="annotate-hex"
          aria-label="Hex color"
          value={typed ?? color}
          onChange={(event) => {
            const value = event.target.value;
            if (HEX.test(value)) {
              setTyped(null);
              onColor(value.toUpperCase());
            } else setTyped(value);
          }}
          onBlur={() => setTyped(null)}
        />
        <button
          type="button"
          className="annotate-eyedropper"
          aria-label="Pick a color from the screen"
          title="Pick a color from the screen"
          disabled={!Picker}
          onClick={() => {
            if (!Picker) return;
            // Escape rejects, and leaves the colour as it was.
            new Picker().open().then((result) => onColor(result.sRGBHex.toUpperCase()), () => {});
          }}
        >
          <img src={eyedropper} alt="" />
        </button>
        <span className="annotate-caption">{SWATCHES.find((item) => item.color === color)?.name ?? "Custom"}</span>
      </div>
      <p className="annotate-caption">Saved palette</p>
      <div className="annotate-swatches">
        {palette.map((saved) => swatch(saved, saved))}
        <button type="button" className="annotate-add" aria-label="Save this color" title="Save this color" onClick={remember}>
          <img src={plus} alt="" />
        </button>
      </div>
    </section>
  );
}

export function WidthPopover({ width, onWidth }: { width: number; onWidth: (width: number) => void }) {
  return (
    <section className="annotate-popover annotate-width-popover" aria-label="Width">
      {WIDTHS.map((value) => (
        <button key={value} type="button" aria-pressed={value === width} onClick={() => onWidth(value)}>
          {value} px
        </button>
      ))}
    </section>
  );
}

export function StylePopover({ style, remember, onRemember, onStyle, onGestureEnd }: {
  style: Style;
  remember: boolean;
  onRemember: (remember: boolean) => void;
  onStyle: (patch: Partial<Style>, gesture?: string) => void;
  onGestureEnd: () => void;
}) {
  const slider = (label: string, key: "width" | "opacity", min: number, max: number) => (
    <label className="annotate-row">
      <span>{label}</span>
      <input
        type="range"
        className="annotate-slider"
        style={{ "--filled": `${((style[key] - min) / (max - min)) * 100}%` } as Record<string, string>}
        min={min}
        max={max}
        value={style[key]}
        onChange={(event) => onStyle({ [key]: Number(event.target.value) }, key)}
        onPointerUp={onGestureEnd}
        onBlur={onGestureEnd}
      />
    </label>
  );

  return (
    <section className="annotate-popover annotate-style-popover" aria-label="Style">
      <h2>Style</h2>
      <div className="annotate-arrow-styles">
        {ARROWS.map((item) => (
          <button
            key={item.arrow}
            type="button"
            aria-label={item.name}
            title={item.name}
            aria-pressed={(style.arrow ?? "straight") === item.arrow}
            onClick={() => onStyle({ arrow: item.arrow })}
          >
            <img src={item.icon} alt="" />
          </button>
        ))}
      </div>
      {slider("Width", "width", 1, 24)}
      {slider("Opacity", "opacity", 10, 100)}
      <div className="annotate-row">
        <span>Draw shadow</span>
        <button
          type="button"
          role="switch"
          className="annotate-switch"
          aria-label="Draw shadow"
          aria-checked={style.shadow === true}
          onClick={() => onStyle({ shadow: !style.shadow })}
        />
      </div>
      <div className="annotate-row">
        <span>Remember style</span>
        <button
          type="button"
          role="switch"
          className="annotate-switch"
          aria-label="Remember style"
          aria-checked={remember}
          onClick={() => onRemember(!remember)}
        />
      </div>
    </section>
  );
}
