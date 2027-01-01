import { useState } from "react";
import type { PointerEvent } from "react";
import { hexToHsv, hexToRgba, hsvToHex } from "../../lib/annotate";
import type { ArrowStyle, RedactionMode, Style, TextAlign, TextFont } from "../../lib/annotate";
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

const CHANNELS = [
  { key: "r", name: "Red channel" },
  { key: "g", name: "Green channel" },
  { key: "b", name: "Blue channel" }
] as const;

export function ColorPopover({ color, recent, onColor, onGestureEnd }: {
  color: string;
  /** Colours drawn with lately, newest first. */
  recent: string[];
  onColor: (color: string, gesture?: string) => void;
  onGestureEnd: () => void;
}) {
  const [palette, setPalette] = useState(loadPalette);
  // What is being typed, until it makes a whole colour.
  const [typed, setTyped] = useState<string | null>(null);
  const [channel, setChannel] = useState<{ key: string; value: string } | null>(null);
  const rgb = hexToRgba(color);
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

  function keep(next: string[]) {
    setPalette(next);
    localStorage.setItem(PALETTE_KEY, JSON.stringify(next));
  }
  const remember = () => keep([...palette.filter((saved) => saved !== color), color].slice(-6));

  function setChannelValue(key: "r" | "g" | "b", value: string) {
    const number = Number(value);
    // Anything but a whole number from 0 to 255 is left in the field, unused.
    if (value === "" || !Number.isInteger(number) || number < 0 || number > 255) {
      setChannel({ key, value });
      return;
    }
    setChannel(null);
    const next = { ...rgb, [key]: number };
    // The digits of one value are one change, until the field is left.
    onColor(`#${[next.r, next.g, next.b].map((c) => c.toString(16).padStart(2, "0")).join("")}`.toUpperCase(), "color");
  }

  const swatch = (value: string, name: string, remove?: () => void) => (
    <button
      key={value}
      type="button"
      className="annotate-swatch"
      style={{ background: value }}
      aria-label={name}
      title={remove ? `${name} — press Delete to remove` : name}
      aria-pressed={value === color}
      onClick={() => onColor(value)}
      onKeyDown={remove && ((event) => {
        if (event.key !== "Delete" && event.key !== "Backspace") return;
        event.preventDefault();
        remove();
      })}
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
      <div className="annotate-channels">
        {CHANNELS.map((item) => (
          <input
            key={item.key}
            type="number"
            min={0}
            max={255}
            aria-label={item.name}
            title={item.name}
            value={channel?.key === item.key ? channel.value : rgb[item.key]}
            onChange={(event) => setChannelValue(item.key, event.target.value)}
            onBlur={() => { setChannel(null); onGestureEnd(); }}
          />
        ))}
      </div>
      {recent.length > 0 && (
        <>
          <p className="annotate-caption">Recent</p>
          <div className="annotate-swatches" role="group" aria-label="Recent colors">
            {recent.map((value) => swatch(value, value))}
          </div>
        </>
      )}
      <p className="annotate-caption">Saved palette</p>
      <div className="annotate-swatches" role="group" aria-label="Saved palette">
        {palette.map((saved) => swatch(saved, saved, () => keep(palette.filter((other) => other !== saved))))}
        <button type="button" className="annotate-add" aria-label="Save this color" title="Save this color" onClick={remember}>
          <img src={plus} alt="" />
        </button>
      </div>
    </section>
  );
}

/** Ready-made sizes for whatever the size button stands for. */
export function SizePopover({ label, options, value, onPick }: {
  label: string;
  options: { value: number; name: string }[];
  value: number;
  onPick: (value: number) => void;
}) {
  return (
    <section className="annotate-popover annotate-width-popover" aria-label={label}>
      {options.map((option) => (
        <button key={option.value} type="button" aria-pressed={option.value === value} onClick={() => onPick(option.value)}>
          {option.name}
        </button>
      ))}
    </section>
  );
}

type StyleProps = {
  style: Style;
  onStyle: (patch: Partial<Style>, gesture?: string) => void;
  onGestureEnd: () => void;
};

function Slider({ label, value, min, max, onValue, onEnd }: {
  label: string; value: number; min: number; max: number; onValue: (value: number) => void; onEnd: () => void;
}) {
  return (
    <label className="annotate-row">
      <span>{label}</span>
      <input
        type="range"
        className="annotate-slider"
        style={{ "--filled": `${((value - min) / (max - min)) * 100}%` } as Record<string, string>}
        min={min}
        max={max}
        value={value}
        onChange={(event) => onValue(Number(event.target.value))}
        onPointerUp={onEnd}
        onBlur={onEnd}
      />
    </label>
  );
}

function Segments<T extends string>({ label, options, value, onPick }: {
  label: string; options: { value: T; name: string }[]; value: T; onPick: (value: T) => void;
}) {
  return (
    <div className="annotate-segments" role="group" aria-label={label}>
      {options.map((option) => (
        <button key={option.value} type="button" aria-pressed={option.value === value} onClick={() => onPick(option.value)}>
          {option.name}
        </button>
      ))}
    </div>
  );
}

const MODES: { value: RedactionMode; name: string }[] = [
  { value: "pixelate", name: "Pixelate" }, { value: "blur", name: "Blur" }, { value: "solid", name: "Solid" }
];

export function RedactionPopover({ style, regions, onStyle, onGestureEnd }: StyleProps & { regions: number }) {
  const mode = style.mode ?? "pixelate";
  return (
    <section className="annotate-popover annotate-style-popover" aria-label="Redaction">
      <h2>Redaction</h2>
      <Segments label="Redaction type" options={MODES} value={mode} onPick={(picked) => onStyle({ mode: picked })} />
      {mode !== "solid" && (
        <Slider label="Strength" value={style.strength ?? 70} min={10} max={100}
          onValue={(strength) => onStyle({ strength }, "strength")} onEnd={onGestureEnd} />
      )}
      <p className="annotate-protected">
        {regions} protected {regions === 1 ? "region" : "regions"}. Original pixels are removed on export.
      </p>
    </section>
  );
}

const FONT_NAMES: { value: TextFont; name: string }[] = [
  { value: "sans", name: "Sans" }, { value: "serif", name: "Serif" }, { value: "mono", name: "Mono" }
];
const ALIGNS: { value: TextAlign; name: string }[] = [
  { value: "left", name: "Left" }, { value: "center", name: "Center" }, { value: "right", name: "Right" }
];

export function TextPopover({ style, onStyle, onGestureEnd }: StyleProps) {
  return (
    <section className="annotate-popover annotate-style-popover" aria-label="Text style">
      <h2>Text</h2>
      <Segments label="Font" options={FONT_NAMES} value={style.font ?? "sans"} onPick={(font) => onStyle({ font })} />
      <Segments label="Alignment" options={ALIGNS} value={style.align ?? "left"} onPick={(align) => onStyle({ align })} />
      <Slider label="Opacity" value={style.opacity} min={10} max={100}
        onValue={(opacity) => onStyle({ opacity }, "opacity")} onEnd={onGestureEnd} />
    </section>
  );
}

/** Ready-made looks (SMO-385). Colour and arrow style stay as they are. */
const LOOKS = [
  { value: "Thin", name: "Thin", width: 2, opacity: 100, shadow: false },
  { value: "Bold", name: "Bold", width: 8, opacity: 100, shadow: true },
  { value: "Soft", name: "Soft", width: 6, opacity: 50, shadow: false }
];

export function StylePopover({ style, arrows, remember, onRemember, onStyle, onGestureEnd }: StyleProps & {
  /** Only arrows have arrow styles. */
  arrows: boolean;
  remember: boolean;
  onRemember: (remember: boolean) => void;
}) {
  const slider = (label: string, key: "width" | "opacity", min: number, max: number) => (
    <Slider label={label} value={style[key]} min={min} max={max}
      onValue={(value) => onStyle({ [key]: value }, key)} onEnd={onGestureEnd} />
  );

  return (
    <section className="annotate-popover annotate-style-popover" aria-label="Style">
      <h2>Style</h2>
      {arrows && <div className="annotate-arrow-styles">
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
      </div>}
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
      <p className="annotate-caption">Presets</p>
      <Segments label="Presets" options={LOOKS}
        value={LOOKS.find((look) => look.width === style.width && look.opacity === style.opacity
          && look.shadow === (style.shadow === true))?.value ?? ""}
        onPick={(picked) => {
          const { width, opacity, shadow } = LOOKS.find((look) => look.value === picked)!;
          onStyle({ width, opacity, shadow });
        }} />
    </section>
  );
}

/** Where the counting starts again (Figma 16:1731, "1, 2, 3"). */
export function CounterPopover({ next, onNext, restarted, onRestart }: {
  /** The next counter placed will be a 1. */
  next: boolean;
  onNext: () => void;
  /** Whether the selected counter starts at 1; `null` with none selected. */
  restarted: boolean | null;
  onRestart: () => void;
}) {
  return (
    <section className="annotate-popover annotate-width-popover annotate-counter-popover" aria-label="Numbering">
      <button type="button" aria-pressed={next} onClick={onNext}>Next counter starts at 1</button>
      {restarted !== null && (
        <button type="button" aria-pressed={restarted} onClick={onRestart}>This counter starts at 1</button>
      )}
    </section>
  );
}
