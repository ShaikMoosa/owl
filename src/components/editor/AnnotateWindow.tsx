import { useCallback, useEffect, useRef, useState } from "react";
import {
  alongAngle, commit, duplicateShape, emptyTimeline, extentOf, growShape, handleAt, isStraight, moveShape, newShape, orderShape,
  placeShape, redo, resizeShape, restyleShape, shapeAt, shapeInMiddle, toVectorShape, turnShape, undo
} from "../../lib/annotate";
import type { Handle, Point, Shape, Style, Tool } from "../../lib/annotate";
import { fileStamp } from "../../lib/fileStamp";
import { snapExtent, snapPoint, snapTargets } from "../../lib/snap";
import type { Guide } from "../../lib/snap";
import BottomBar from "./BottomBar";
import type { Zoom } from "./BottomBar";
import { SaveAsDialog, UnsavedDialog } from "./Dialogs";
import { tauriHost } from "./host";
import type { EditorHost, LoadedCapture } from "./host";
import LayersPanel from "./LayersPanel";
import { ColorPopover, StylePopover, WidthPopover } from "./Popovers";
import Stage, { ROTATE_GAP } from "./Stage";
import type { Modifiers } from "./Stage";
import Toolbar from "./Toolbar";
import type { PopoverName } from "./Toolbar";
import "./editor.css";

const STYLE_KEY = "owl.annotate.style";
type Preferences = Style & { remember: boolean };
const DEFAULTS: Preferences = { color: "#F5245F", width: 4, opacity: 100, remember: true };

function loadPreferences(): Preferences {
  try {
    const stored = JSON.parse(localStorage.getItem(STYLE_KEY) ?? "null") as Partial<Preferences> | null;
    if (stored?.remember === false) return { ...DEFAULTS, remember: false };
    if (stored && /^#[0-9a-f]{6}$/i.test(stored.color ?? "") && stored.width! >= 1 && stored.width! <= 24 && stored.opacity! >= 10 && stored.opacity! <= 100) {
      const arrow = ["curved", "tapered", "double"].includes(stored.arrow ?? "") ? stored.arrow : undefined;
      return { ...DEFAULTS, ...stored, arrow, shadow: stored.shadow === true };
    }
  } catch {
    // A damaged value falls back to the starting style.
  }
  return DEFAULTS;
}

type Preview = { preview: Shape[]; guides: Guide[] };
type Drag = Preview & (
  | { mode: "draw"; from: Point; id: string }
  | { mode: "move"; from: Point; original: Shape }
  | { mode: "resize"; handle: Handle; original: Shape }
);

/** How close, in screen pixels, a press has to be to a line or handle, or to snap. */
const REACH = 6;
const NUDGES: Record<string, [number, number]> = {
  ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1]
};

const message = (error: unknown) => (error instanceof Error ? error.message : String(error));
const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);

/** The Annotate window (Figma page 03): one stored capture and shapes over it. */
export default function AnnotateWindow({ outputHash, host = tauriHost }: { outputHash: string; host?: EditorHost }) {
  const [capture, setCapture] = useState<LoadedCapture | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [timeline, setTimeline] = useState(emptyTimeline);
  const [savedShapes, setSavedShapes] = useState<Shape[]>([]);
  const [tool, setTool] = useState<Tool>("arrow");
  const [preferences, setPreferences] = useState(loadPreferences);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [drag, setDrag] = useState<Drag | null>(null);
  const [popover, setPopover] = useState<PopoverName | null>(null);
  const [dialog, setDialog] = useState<"save" | "unsaved" | null>(null);
  const [status, setStatus] = useState("");
  const [saveError, setSaveError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [zoom, setZoom] = useState<Zoom>("fit");
  const [layers, setLayers] = useState(false);
  const [room, setRoom] = useState({ width: 0, height: 0 });
  const nextId = useRef(1);
  // Set while one slider or picker movement is still changing the same shape.
  const gesture = useRef<string | null>(null);
  const closeAfterSave = useRef(false);
  const [defaultName, setDefaultName] = useState("");

  const shapes = drag?.preview ?? timeline.shapes;
  const selected = shapes.find((shape) => shape.id === selectedId);
  // A hidden shape can stay selected in Layers, but is not edited unseen.
  const target = selected?.hidden ? undefined : selected;
  const style: Style = target ?? preferences;
  const dirty = !same(timeline.shapes, savedShapes);
  const dirtyRef = useRef(dirty);
  useEffect(() => { dirtyRef.current = dirty; }, [dirty]);

  // 100% is one capture pixel to one screen pixel.
  const ratio = window.devicePixelRatio || 1;
  const fit = capture && room.width > 0
    ? Math.min(1, ((room.width - 80) * ratio) / capture.width, ((room.height - 80) * ratio) / capture.height)
    : 1;
  const scale = (zoom === "fit" ? Math.max(fit, 0.05) : zoom) / ratio;

  useEffect(() => {
    let cancelled = false;
    let url: string | null = null;
    const release = () => { if (url?.startsWith("blob:")) URL.revokeObjectURL?.(url); };
    host.load(outputHash).then(
      (loaded) => {
        url = loaded.url;
        if (cancelled) release();
        else setCapture(loaded);
      },
      (error: unknown) => { if (!cancelled) setLoadError(message(error)); }
    );
    return () => {
      cancelled = true;
      release();
    };
  }, [host, outputHash]);

  useEffect(() => {
    let stop: (() => void) | undefined;
    let cancelled = false;
    void host.onCloseRequested(() => {
      if (!dirtyRef.current) return false;
      setPopover(null);
      setDialog("unsaved");
      return true;
    }).then((unlisten) => {
      if (cancelled) unlisten();
      else stop = unlisten;
    });
    return () => {
      cancelled = true;
      stop?.();
    };
  }, [host]);

  const canvas = useCallback((element: HTMLElement | null) => {
    if (!element || typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(() => setRoom({ width: element.clientWidth, height: element.clientHeight }));
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  function restyle(patch: Partial<Style>, key?: string) {
    const next = { ...preferences, ...patch };
    setPreferences(next);
    if (next.remember) localStorage.setItem(STYLE_KEY, JSON.stringify(next));
    if (!target) return;
    const changed = timeline.shapes.map((shape) => (shape.id === target.id ? restyleShape(shape, patch) : shape));
    // A movement only starts once it changes something, so it has its own undo step.
    if (same(changed, timeline.shapes)) return;
    const continuing = key !== undefined && gesture.current === `${target.id}:${key}`;
    gesture.current = key === undefined ? null : `${target.id}:${key}`;
    setTimeline((current) => (continuing ? { ...current, shapes: changed, future: [] } : commit(current, changed)));
  }

  function setRemember(remember: boolean) {
    const next = { ...preferences, remember };
    setPreferences(next);
    localStorage.setItem(STYLE_KEY, JSON.stringify(next));
  }

  // Hidden shapes are left out of what is copied and saved.
  const drawable = (all: Shape[]) => all.filter((shape) => !shape.hidden).map(toVectorShape);

  /** One change to the shapes. `continuing` joins it to the change before. */
  function change(next: Shape[], continuing = false) {
    setTimeline((current) => (continuing ? { ...current, shapes: next, future: [] } : commit(current, next)));
  }

  const replace = (next: Shape) => timeline.shapes.map((shape) => (shape.id === next.id ? next : shape));

  function add(shape: Shape) {
    change([...timeline.shapes, shape]);
    setSelectedId(shape.id);
  }

  const newId = () => `s${nextId.current++}`;

  function previewAt(active: Drag, point: Point, held: Modifiers): Preview {
    if (!capture) return active;
    const reach = REACH / scale;
    const targets = (except: string) => snapTargets(timeline.shapes, except, capture);
    const free = { point, guides: [] as Guide[] };
    if (active.mode === "draw") {
      // Holding a line's angle wins over lining its end up.
      const held45 = held.shift && tool !== "select" && isStraight(tool);
      const to = held45 ? { ...free, point: alongAngle(active.from, point) }
        : held.alt ? free : snapPoint(point, targets(active.id), reach);
      const made = tool === "select" ? null
        : newShape(tool, active.from, to.point, preferences, capture, active.id);
      return { preview: made ? [...timeline.shapes, made] : timeline.shapes, guides: made ? to.guides : [] };
    }
    const { original } = active;
    if (active.mode === "move") {
      const [dx, dy] = [point.x - active.from.x, point.y - active.from.y];
      const moved = moveShape(original, dx, dy, capture);
      // A press that has not gone anywhere leaves the shape exactly where it was.
      if (held.alt || same(moved, original)) return { preview: replace(moved), guides: [] };
      const snap = snapExtent(extentOf(moved), targets(original.id), reach);
      return { preview: replace(moveShape(original, dx + snap.dx, dy + snap.dy, capture)), guides: snap.guides };
    }
    const { handle } = active;
    // Turning and bending have their own rules, and a turned box has no upright edges to line up.
    const lines = !held.alt && handle !== "rotate" && handle !== "bend" && (isStraight(original.kind) || !original.rotation);
    const to = held.shift && (handle === "start" || handle === "end")
      ? { ...free, point: alongAngle(original[handle === "start" ? "end" : "start"], point) }
      : lines ? snapPoint(point, targets(original.id), reach) : free;
    const guides = to.guides.filter((guide) => handle !== "n" && handle !== "s" ? true : guide.axis === "y");
    return { preview: replace(resizeShape(original, handle, to.point, capture, held.shift)), guides };
  }

  function press(point: Point, held: Modifiers) {
    setPopover(null);
    gesture.current = null;
    if (!capture) return;
    const reach = REACH / scale;
    const still = { preview: timeline.shapes, guides: [] };
    const handle = target ? handleAt(target, point, reach, ROTATE_GAP / scale) : null;
    if (target && handle) {
      setDrag({ mode: "resize", handle, original: target, ...still });
      return;
    }
    const hit = shapeAt(timeline.shapes, point, reach);
    if (hit) {
      setSelectedId(hit.id);
      setDrag({ mode: "move", from: point, original: hit, ...still });
      return;
    }
    setSelectedId(null);
    if (tool === "select") return;
    // The number is used only once something is drawn with it.
    const id = `s${nextId.current}`;
    const from = held.alt ? point : snapPoint(point, snapTargets(timeline.shapes, id, capture), reach).point;
    setDrag({ mode: "draw", from, id, ...still });
  }

  function release(point: Point, held: Modifiers) {
    if (!drag) return;
    const { preview } = previewAt(drag, point, held);
    change(preview);
    if (drag.mode === "draw" && preview.some((shape) => shape.id === drag.id)) {
      nextId.current += 1;
      setSelectedId(drag.id);
    }
    setDrag(null);
  }

  /** What Enter does on the canvas: a shape in the middle, for drawing without a pointer. */
  function drawInMiddle() {
    if (!capture || tool === "select") return;
    const middle = { x: (capture.width - 1) / 2, y: (capture.height - 1) / 2 };
    const made = shapeInMiddle(tool, middle, preferences, capture, `s${nextId.current}`);
    if (!made) return;
    nextId.current += 1;
    add(made);
  }

  /** The keys that change the selected shape. True when one of them was pressed. */
  function editKey(event: KeyboardEvent, shape: Shape): boolean {
    if (!capture) return false;
    const command = event.ctrlKey || event.metaKey;
    const key = event.key.toLowerCase();
    const nudge = NUDGES[event.key];
    const bracket = event.code === "BracketRight" ? 1 : event.code === "BracketLeft" ? -1 : 0;
    if (nudge && !event.altKey) {
      const by = event.shiftKey ? 10 : 1;
      const [dx, dy] = [nudge[0] * by, nudge[1] * by];
      // A held key is one step to undo.
      change(replace(command ? growShape(shape, dx, dy, capture) : moveShape(shape, dx, dy, capture)), event.repeat);
    } else if (command && bracket) {
      const order = bracket > 0 ? (event.shiftKey ? "front" : "forward") : event.shiftKey ? "back" : "backward";
      change(orderShape(timeline.shapes, shape.id, order));
    } else if (command && key === "d") add(duplicateShape(shape, newId(), capture));
    else if (!command && key === "r") change(replace(turnShape(shape, event.shiftKey ? -15 : 15)), event.repeat);
    else if (key === "delete" || key === "backspace") {
      change(timeline.shapes.filter((other) => other.id !== shape.id));
      setSelectedId(null);
    } else return false;
    return true;
  }

  async function copy() {
    try {
      await host.copy(outputHash, drawable(timeline.shapes));
      setStatus("Copied to the clipboard.");
    } catch (error) {
      setStatus(`Copy failed: ${message(error)}`);
    }
  }

  function openSaveAs(thenClose: boolean) {
    closeAfterSave.current = thenClose;
    setDefaultName(`Owl ${fileStamp(new Date()).join(" ")}`);
    setSaveError(null);
    setPopover(null);
    setDialog("save");
  }

  async function save(name: string) {
    const saved = timeline.shapes;
    setSaving(true);
    try {
      const path = await host.save(outputHash, drawable(saved), name);
      setSavedShapes(saved);
      setStatus(`Saved to ${path}`);
      setDialog(null);
      if (closeAfterSave.current) await host.destroy();
    } catch (error) {
      setSaveError(`Save failed: ${message(error)}`);
    } finally {
      setSaving(false);
    }
  }

  /** Back out of a dialog, and with it any pending close. */
  function dismiss() {
    setDialog(null);
    void host.keepOpen();
  }

  const keys = useRef<(event: KeyboardEvent) => void>(() => {});
  useEffect(() => {
    keys.current = (event) => {
      const command = event.ctrlKey || event.metaKey;
      const key = event.key.toLowerCase();
      // Reloading the page would throw the drawing away.
      if (event.key === "F5" || (command && key === "r")) {
        event.preventDefault();
        return;
      }
      if (event.defaultPrevented) return;
      if (dialog) {
        if (event.key === "Escape") dismiss();
        return;
      }
      // Fields, sliders and lists use these keys themselves.
      const typing = event.target instanceof HTMLInputElement && event.target.type === "text";
      const adjusting = event.target instanceof HTMLInputElement || event.target instanceof HTMLSelectElement;
      if (event.key === "Escape") {
        if (popover) setPopover(null);
        else if (drag) setDrag(null);
        else setSelectedId(null);
        return;
      }
      if (typing || !capture) return;
      // After undo or redo, the next change is a step of its own.
      if (command && (key === "z" || key === "y")) gesture.current = null;
      if (command && key === "z" && !event.shiftKey) setTimeline(undo);
      else if (command && (key === "y" || (key === "z" && event.shiftKey))) setTimeline(redo);
      else if (command && key === "c" && !window.getSelection()?.toString()) void copy();
      else if (command && key === "s") openSaveAs(false);
      else if (adjusting || drag || !target || !editKey(event, target)) return;
      event.preventDefault();
    };
  });
  useEffect(() => {
    const listener = (event: KeyboardEvent) => keys.current(event);
    window.addEventListener("keydown", listener);
    return () => window.removeEventListener("keydown", listener);
  }, []);

  const added = timeline.shapes.filter((shape) => !savedShapes.some((old) => old.id === shape.id)).length;
  const modal = dialog !== null;

  return (
    <div className="annotate">
      <div inert={modal}>
        <Toolbar
          tool={tool}
          onTool={(next) => {
            setTool(next);
            setSelectedId(null);
          }}
          arrowStyle={(target?.kind ?? tool) === "arrow"}
          color={style.color}
          width={style.width}
          popover={popover}
          onPopover={(name) => {
            gesture.current = null;
            setPopover(name);
          }}
          popovers={{
            color: (
              <ColorPopover
                color={style.color}
                onColor={(color, key) => restyle({ color }, key)}
                onGestureEnd={() => { gesture.current = null; }}
              />
            ),
            width: <WidthPopover width={style.width} onWidth={(width) => { restyle({ width }); setPopover(null); }} />,
            style: (
              <StylePopover
                style={style}
                remember={preferences.remember}
                onRemember={setRemember}
                onStyle={restyle}
                onGestureEnd={() => { gesture.current = null; }}
              />
            )
          }}
          onSaveAs={() => { if (capture) openSaveAs(false); }}
          window={{
            minimize: () => void host.minimize(),
            toggleMaximize: () => void host.toggleMaximize(),
            close: () => void host.close()
          }}
        />
      </div>
      <main className="annotate-main">
        <div className="annotate-canvas" ref={canvas}>
          {capture ? (
            <Stage
              capture={capture}
              scale={scale}
              shapes={shapes}
              selected={selected}
              guides={drag?.guides ?? []}
              drawing={tool !== "select"}
              onDown={press}
              onMove={(point, held) => { if (drag) setDrag({ ...drag, ...previewAt(drag, point, held) }); }}
              onUp={release}
              onCancel={() => setDrag(null)}
              onEnter={drawInMiddle}
            />
          ) : loadError !== null ? (
            <div className="annotate-notice" role="alert">
              <h2>This capture can't be opened</h2>
              <p>{loadError}</p>
              <button type="button" className="annotate-button annotate-primary" onClick={() => void host.close()}>Close</button>
            </div>
          ) : (
            <p className="annotate-caption annotate-loading">Opening the capture…</p>
          )}
        </div>
        {layers && (
          <div className="annotate-side" inert={modal}>
            <LayersPanel
              shapes={shapes}
              selectedId={selectedId}
              onSelect={setSelectedId}
              onToggle={(id) => change(timeline.shapes.map((shape) => (shape.id === id ? { ...shape, hidden: !shape.hidden } : shape)))}
              onPlace={(id, index, dragging) => {
                const next = placeShape(timeline.shapes, id, index);
                if (same(next, timeline.shapes)) return;
                const continuing = dragging && gesture.current === `${id}:order`;
                gesture.current = dragging ? `${id}:order` : null;
                change(next, continuing);
              }}
              onPlaceEnd={() => { gesture.current = null; }}
            />
          </div>
        )}
        {dialog === "save" && (
          <SaveAsDialog
            defaultName={defaultName}
            error={saveError}
            busy={saving}
            onSave={(name) => void save(name)}
            onCancel={dismiss}
          />
        )}
        {dialog === "unsaved" && (
          <UnsavedDialog
            added={added}
            onRevert={() => void host.destroy()}
            onCancel={dismiss}
            onSave={() => openSaveAs(true)}
          />
        )}
      </main>
      <div inert={modal}>
        <BottomBar
          zoom={zoom}
          fitPercent={Math.round(Math.max(fit, 0.05) * 100)}
          onZoom={setZoom}
          status={status}
          canCopy={capture !== null}
          onCopy={() => void copy()}
          layers={layers}
          onLayers={() => setLayers((shown) => !shown)}
        />
      </div>
    </div>
  );
}
