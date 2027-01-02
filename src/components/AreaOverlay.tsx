import { Lock, LockOpen, ScanText } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { areaBackdrop, areaNotice, finishAreaCapture, readAreaText } from "../lib/bridge";
import type { Selection } from "../lib/bridge";
import { MIN_SIDE, centredRect, dragRect, moveRect, nudgeRect, resizeRect, sizeRect, toImagePoint } from "../lib/selection";
import type { Handle } from "../lib/selection";
import Magnifier from "./Magnifier";
import ModeBar from "./ModeBar";
import type { BarMode } from "./ModeBar";
import TextCard from "./TextCard";
import type { Reading } from "./TextCard";
import WindowPicker from "./WindowPicker";

type Point = { x: number; y: number };
type Size = { width: number; height: number };
type Drag =
  | { kind: "new"; anchor: Point }
  | { kind: "move"; grab: Point; start: Selection }
  | { kind: "handle"; handle: Handle; start: Selection };

const RATIOS = [
  { label: "Freeform", value: null },
  { label: "1:1", value: 1 },
  { label: "4:3", value: 4 / 3 },
  { label: "16:9", value: 16 / 9 },
  { label: "3:2", value: 3 / 2 }
];

const HANDLES: { handle: Handle; className: string }[] = [
  { handle: "nw", className: "top-0 left-0 cursor-nwse-resize" },
  { handle: "n", className: "top-0 left-1/2 cursor-ns-resize" },
  { handle: "ne", className: "top-0 left-full cursor-nesw-resize" },
  { handle: "e", className: "top-1/2 left-full cursor-ew-resize" },
  { handle: "se", className: "top-full left-full cursor-nwse-resize" },
  { handle: "s", className: "top-full left-1/2 cursor-ns-resize" },
  { handle: "sw", className: "top-full left-0 cursor-nesw-resize" },
  { handle: "w", className: "top-1/2 left-0 cursor-ew-resize" }
];

const capturable = (rect: Selection) => rect.width >= MIN_SIDE && rect.height >= MIN_SIDE;

/**
 * Fullscreen selection surface drawn over the frozen display. In `text` mode the
 * area is read and copied as soon as it is chosen; `window` picks one window,
 * which Space swaps with area selection; `all` is All-In-One, whose bar moves
 * between the modes.
 */
export default function AreaOverlay({ mode = "capture" }: { mode?: "capture" | "text" | "window" | "all" }) {
  const [reads, setReads] = useState(mode === "text");
  // Whether a window is being picked rather than an area selected.
  const [picking, setPicking] = useState(mode === "window");
  // What the latest read gave; `id` tells one read from the next.
  const [outcome, setOutcome] = useState<(Reading & { id: number }) | null>(null);
  const latest = useRef(0);
  const [backdrop, setBackdrop] = useState<string | null>(null);
  // Why this opened, when it was asked to repeat the previous area.
  const [notice, setNotice] = useState<string | null>(null);
  // The size of the frozen image, which selections are measured in.
  const [frame, setFrame] = useState<Size | null>(null);
  const [rect, setRect] = useState<Selection | null>(null);
  const [ratio, setRatio] = useState<number | null>(null);
  const [drag, setDrag] = useState<Drag | null>(null);
  // Where the pointer is, and the image pixel under it.
  const [pointer, setPointer] = useState<(Point & { pixel: Point | null }) | null>(null);
  const [loaded, setLoaded] = useState<HTMLImageElement | null>(null);
  const image = useRef<HTMLImageElement>(null);
  const done = useRef(false);

  useEffect(() => {
    let url: string | null = null;
    // Without the reason the overlay still works.
    void areaNotice().then(setNotice, () => {});
    void areaBackdrop()
      .then((bytes) => {
        url = URL.createObjectURL(new Blob([bytes], { type: "image/png" }));
        setBackdrop(url);
      })
      // Without the frozen image there is nothing to select.
      .catch(() => void finishAreaCapture(null));
    return () => {
      if (url) URL.revokeObjectURL(url);
    };
  }, []);

  function commit(chosen: Selection) {
    if (done.current || !capturable(chosen)) return;
    if (reads) return read(chosen);
    done.current = true;
    void finishAreaCapture(chosen);
  }

  function read(chosen: Selection) {
    const id = ++latest.current;
    // An answer for an area since replaced is dropped.
    const settle = (next: Reading) => {
      if (latest.current === id) setOutcome({ ...next, id });
    };
    setOutcome({ status: "reading", id });
    readAreaText(chosen).then(
      (result) => settle({ status: "done", result }),
      (reason) => settle({ status: "failed", reason: String(reason) })
    );
  }

  function forget() {
    latest.current += 1;
    setOutcome(null);
  }

  function pickWindows(on: boolean) {
    setPicking(on);
    setDrag(null);
    setPointer(null);
  }

  function pick(next: BarMode) {
    if (next === "window") {
      setReads(false);
      forget();
      return pickWindows(true);
    }
    if (next !== "fullscreen") pickWindows(false);
    if (next === "fullscreen") {
      if (done.current || !frame) return;
      done.current = true;
      // The whole display is not an area to repeat later.
      return void finishAreaCapture({ x: 0, y: 0, ...frame }, false);
    }
    const toText = next === "text";
    if (toText === reads) return;
    setReads(toText);
    setDrag(null);
    forget();
    // An area already chosen is what Text is wanted for.
    if (toText && rect && capturable(rect)) read(rect);
  }

  /** The image pixel under a point of the window. */
  function pixelAt(event: { clientX: number; clientY: number }): Point | null {
    const shown = image.current;
    if (!shown || !frame) return null;
    return toImagePoint({ x: event.clientX, y: event.clientY },
      { width: shown.clientWidth, height: shown.clientHeight }, frame);
  }

  const keys = useRef<(event: KeyboardEvent) => void>(() => {});
  useEffect(() => {
    keys.current = (event) => {
      if (event.key === "Escape") return void finishAreaCapture(null);
      // Fields and buttons use the other keys themselves. The ratio list has no
      // use for Enter, which still means capture.
      const listEnter = event.key === "Enter" && event.target instanceof HTMLSelectElement;
      if (!listEnter && event.target instanceof HTMLElement && event.target.closest("input, select, button, textarea")) return;
      if (event.key === " " && !reads) {
        event.preventDefault();
        return pickWindows(!picking);
      }
      // The picker has its own keys.
      if (picking) return;
      const arrow = event.key.startsWith("Arrow");
      if (!frame || (!arrow && event.key !== "Enter")) return;
      event.preventDefault();
      // The first key offers an area to adjust.
      if (!rect) return setRect(centredRect(frame, ratio));
      if (!arrow) return commit(rect);
      forget();
      setRect(nudgeRect(rect, event.key, event.shiftKey ? 10 : 1, event.ctrlKey, frame, ratio));
    };
  });
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => keys.current(event);
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  function press(event: React.PointerEvent) {
    const at = pixelAt(event);
    if (picking || event.button !== 0 || !at) return;
    event.currentTarget.setPointerCapture?.(event.pointerId);
    // Text is read on release, so every drag starts over.
    if (reads) return setDrag({ kind: "new", anchor: at });
    const handle = (event.target as HTMLElement).dataset?.handle as Handle | undefined;
    if (handle && rect) return setDrag({ kind: "handle", handle, start: rect });
    const inside = rect && at.x >= rect.x && at.x <= rect.x + rect.width && at.y >= rect.y && at.y <= rect.y + rect.height;
    setDrag(inside ? { kind: "move", grab: at, start: rect } : { kind: "new", anchor: at });
  }

  function track(event: React.PointerEvent) {
    if (picking) return;
    const at = pixelAt(event);
    setPointer({ x: event.clientX, y: event.clientY, pixel: at });
    if (!drag || !at || !frame) return;
    if (drag.kind === "new") {
      // A click without a drag leaves the chosen area alone.
      if (at.x !== drag.anchor.x || at.y !== drag.anchor.y) {
        if (reads) forget();
        setRect(dragRect(drag.anchor, at, frame, ratio));
      }
    } else if (drag.kind === "move") {
      setRect(moveRect(drag.start, at.x - drag.grab.x, at.y - drag.grab.y, frame));
    } else {
      setRect(resizeRect(drag.start, drag.handle, at, frame, ratio));
    }
  }

  function release(event: React.PointerEvent) {
    const at = pixelAt(event);
    if (reads && drag?.kind === "new" && at && frame) {
      const chosen = dragRect(drag.anchor, at, frame, null);
      if (capturable(chosen)) {
        setRect(chosen);
        read(chosen);
      }
    }
    setDrag(null);
    setRect((current) => (current && !capturable(current) ? null : current));
  }

  function chooseRatio(value: number | null) {
    setRatio(value);
    if (value !== null && rect && frame) setRect(sizeRect(rect, "width", rect.width, frame, value));
  }

  const percent = (value: number, of: number) => `${(value / of) * 100}%`;
  const choosing = !rect || drag !== null;
  // Once the text is back the screen is shown as it was, with the lines marked.
  const result = outcome?.status === "done" ? outcome.result : null;
  const marked = result !== null && result.lines.length > 0;
  const bar = mode === "all" && !outcome && drag === null
    ? <ModeBar selected={picking ? "window" : reads ? "text" : "area"} onChoose={pick} />
    : null;
  // The controls under a selection, and half their width, which keeps them on screen.
  const controls = { height: bar ? 124 : 52, half: bar ? 290 : 150 };

  return (
    <div
      role="application"
      aria-label={picking
        ? "Click a window to capture it, or press Tab to cycle. Press Escape to cancel."
        : `Drag to select ${reads ? "text" : "an area"}, or press an arrow key. Press Escape to cancel.`}
      className="fixed inset-0 cursor-crosshair touch-none overflow-hidden select-none"
      onContextMenu={(event) => {
        event.preventDefault();
        void finishAreaCapture(null);
      }}
      onPointerDown={press}
      onPointerMove={track}
      onPointerUp={release}
      onDoubleClick={(event) => {
        const at = pixelAt(event);
        if (!picking && rect && at && at.x >= rect.x && at.x <= rect.x + rect.width && at.y >= rect.y && at.y <= rect.y + rect.height) {
          commit(rect);
        }
      }}
    >
      {backdrop && (
        <img
          ref={image}
          src={backdrop}
          alt=""
          draggable={false}
          className="h-full w-full"
          onLoad={(event) => {
            setLoaded(event.currentTarget);
            setFrame({ width: event.currentTarget.naturalWidth, height: event.currentTarget.naturalHeight });
          }}
        />
      )}
      {picking ? (
        frame && <WindowPicker frame={frame} toPixel={pixelAt} />
      ) : marked && rect && frame ? (
        result.lines.map(({ bounds }, index) => (
          <div
            key={index}
            data-line
            className="pointer-events-none absolute rounded-sm bg-blue-500/20"
            style={{
              left: percent(rect.x + bounds.x, frame.width),
              top: percent(rect.y + bounds.y, frame.height),
              width: percent(bounds.width, frame.width),
              height: percent(bounds.height, frame.height)
            }}
          />
        ))
      ) : rect && frame ? (
        <div
          className={`absolute border border-white shadow-[0_0_0_100vmax_rgb(0_0_0/0.45)] ${reads ? "" : "cursor-move"}`}
          style={{
            left: percent(rect.x, frame.width),
            top: percent(rect.y, frame.height),
            width: percent(rect.width, frame.width),
            height: percent(rect.height, frame.height)
          }}
        >
          {!reads && (
            <span className="pointer-events-none absolute bottom-full left-0 mb-1 rounded-md bg-[#202228] px-2 py-0.5 text-[11px] font-medium whitespace-nowrap text-white">
              {rect.width} × {rect.height}
            </span>
          )}
          {!reads && drag === null && HANDLES.map(({ handle, className }) => (
            <span key={handle} data-handle={handle}
              className={`absolute size-2.5 -translate-x-1/2 -translate-y-1/2 rounded-full border border-black/30 bg-white ${className}`} />
          ))}
        </div>
      ) : (
        <div className="pointer-events-none absolute inset-0 bg-black/30" />
      )}
      {!picking && choosing && pointer && (
        <>
          <div className="pointer-events-none absolute top-0 bottom-0 w-px bg-white/80" style={{ left: pointer.x }} />
          <div className="pointer-events-none absolute right-0 left-0 h-px bg-white/80" style={{ top: pointer.y }} />
        </>
      )}
      {!picking && !reads && choosing && loaded && pointer?.pixel && <Magnifier image={loaded} pixel={pointer.pixel} pointer={pointer} />}
      {reads && !outcome && (
        <p className="pointer-events-none absolute top-16 left-1/2 flex -translate-x-1/2 items-center gap-2 rounded-full bg-[#202228] px-4 py-2 text-[13px] whitespace-nowrap text-white">
          <ScanText className="size-3.5" />Select the text to copy
        </p>
      )}
      {outcome && (
        <div className="absolute bottom-6 left-6"
          onPointerDown={(event) => event.stopPropagation()}
          onPointerMove={(event) => event.stopPropagation()}
          onDoubleClick={(event) => event.stopPropagation()}
          onContextMenu={(event) => event.stopPropagation()}>
          <TextCard key={outcome.id} reading={outcome} onClose={() => void finishAreaCapture(null)} />
        </div>
      )}
      {!picking && !reads && rect && frame && drag === null && (
        <>
          <p className="pointer-events-none absolute top-6 left-1/2 -translate-x-1/2 rounded-full bg-[#202228] px-4 py-2 text-[13px] whitespace-nowrap text-white">
            Press Enter to capture · Esc to cancel
          </p>
          <div
            className="absolute flex w-max -translate-x-1/2 cursor-default flex-col items-center gap-2"
            style={{
              left: `clamp(${controls.half}px, ${percent(rect.x + rect.width / 2, frame.width)}, calc(100% - ${controls.half}px))`,
              // Inside the area when there is no room under it.
              top: `min(calc(${percent(rect.y + rect.height, frame.height)} + 10px), calc(100% - ${controls.height}px))`
            }}
            onPointerDown={(event) => event.stopPropagation()}
            onDoubleClick={(event) => event.stopPropagation()}
          >
          <div
            role="group"
            aria-label="Selection size"
            className="flex items-center gap-1.5 rounded-[10px] bg-[#202228] p-1.5 text-[13px] text-white"
          >
            <SideField label="Width" value={rect.width} apply={(v) => setRect(sizeRect(rect, "width", v, frame, ratio))} />
            <span className="text-white/60">×</span>
            <SideField label="Height" value={rect.height} apply={(v) => setRect(sizeRect(rect, "height", v, frame, ratio))} />
            <button
              type="button"
              aria-label="Lock aspect ratio"
              aria-pressed={ratio !== null}
              className="grid size-7 place-items-center rounded-md hover:bg-white/10 aria-pressed:bg-white/15"
              onClick={(event) => {
                setRatio(ratio === null ? rect.width / rect.height : null);
                // After a mouse click the next Enter is for the capture, not this button.
                if (event.detail > 0) event.currentTarget.blur();
              }}
            >
              {ratio === null ? <LockOpen className="size-3.5" /> : <Lock className="size-3.5" />}
            </button>
            <select
              aria-label="Aspect ratio"
              className="h-7 rounded-md bg-white/10 px-2"
              value={ratio ?? ""}
              onChange={(event) => chooseRatio(event.target.value === "" ? null : Number(event.target.value))}
            >
              {RATIOS.map(({ label, value }) => <option key={label} value={value ?? ""} className="text-black">{label}</option>)}
              {ratio !== null && !RATIOS.some(({ value }) => value === ratio) && (
                <option value={ratio} className="text-black">Locked</option>
              )}
            </select>
          </div>
          {bar}
          </div>
        </>
      )}
      {/* The same controls when there is no selection to put them under. */}
      {(picking || reads || !rect) && drag === null && (bar || (!reads && !picking)) && (
        <div className="absolute bottom-6 left-1/2 flex w-max -translate-x-1/2 cursor-default flex-col items-center gap-2"
          onPointerDown={(event) => event.stopPropagation()}
          onDoubleClick={(event) => event.stopPropagation()}>
          {!reads && !picking && (
            <select
              aria-label="Aspect ratio"
              className="h-8 cursor-default rounded-md bg-[#202228] px-2 text-[13px] text-white"
              value={ratio ?? ""}
              onChange={(event) => chooseRatio(event.target.value === "" ? null : Number(event.target.value))}
            >
              {RATIOS.map(({ label, value }) => <option key={label} value={value ?? ""}>{label}</option>)}
            </select>
          )}
          {bar}
        </div>
      )}
      {!picking && notice && !rect && (
        <div role="status"
          className="pointer-events-none absolute top-8 left-1/2 -translate-x-1/2 rounded-xl bg-black/80 px-4 py-3 text-center text-white">
          <p className="text-sm font-medium">{notice}</p>
          <p className="text-xs opacity-75">Drag to choose a new area, or press Esc to cancel.</p>
        </div>
      )}
    </div>
  );
}

/** A typed width or height, applied on Enter or when the field is left. */
function SideField({ label, value, apply }: { label: string; value: number; apply: (value: number) => void }) {
  const commit = (input: HTMLInputElement) => {
    const typed = Number(input.value);
    if (typed > 0 && typed !== value) apply(typed);
    else input.value = String(value);
  };
  return (
    <input
      key={value}
      type="number"
      aria-label={label}
      defaultValue={value}
      className="h-7 w-16 rounded-md bg-white/10 text-center [appearance:textfield]"
      onBlur={(event) => commit(event.currentTarget)}
      onKeyDown={(event) => {
        if (event.key === "Enter") commit(event.currentTarget);
      }}
    />
  );
}
