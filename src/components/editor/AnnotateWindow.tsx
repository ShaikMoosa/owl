import { useCallback, useEffect, useRef, useState } from "react";
import { commit, emptyTimeline, handleAt, moveShape, newShape, redo, resizeShape, shapeAt, toVectorShape, undo } from "../../lib/annotate";
import type { Handle, Point, Shape, Style, Tool } from "../../lib/annotate";
import { fileStamp } from "../../lib/fileStamp";
import BottomBar from "./BottomBar";
import type { Zoom } from "./BottomBar";
import { SaveAsDialog, UnsavedDialog } from "./Dialogs";
import { tauriHost } from "./host";
import type { EditorHost, LoadedCapture } from "./host";
import { ColorPopover, StylePopover, WidthPopover } from "./Popovers";
import Stage from "./Stage";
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
      return { ...DEFAULTS, ...stored };
    }
  } catch {
    // A damaged value falls back to the starting style.
  }
  return DEFAULTS;
}

type Drag =
  | { mode: "draw"; from: Point; id: string; preview: Shape[] }
  | { mode: "move"; from: Point; original: Shape; preview: Shape[] }
  | { mode: "resize"; handle: Handle; original: Shape; preview: Shape[] };

/** How close, in screen pixels, a press has to be to a line or handle. */
const REACH = 6;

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
  const [room, setRoom] = useState({ width: 0, height: 0 });
  const nextId = useRef(1);
  // Set while one slider or picker movement is still changing the same shape.
  const gesture = useRef<string | null>(null);
  const closeAfterSave = useRef(false);
  const [defaultName, setDefaultName] = useState("");

  const shapes = drag?.preview ?? timeline.shapes;
  const selected = shapes.find((shape) => shape.id === selectedId);
  const style: Style = selected ?? preferences;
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
    if (!selected) return;
    const changed = timeline.shapes.map((shape) => (shape.id === selected.id ? { ...shape, ...patch } : shape));
    // A movement only starts once it changes something, so it has its own undo step.
    if (same(changed, timeline.shapes)) return;
    const continuing = key !== undefined && gesture.current === `${selected.id}:${key}`;
    gesture.current = key === undefined ? null : `${selected.id}:${key}`;
    setTimeline((current) => (continuing ? { ...current, shapes: changed, future: [] } : commit(current, changed)));
  }

  function setRemember(remember: boolean) {
    const next = { ...preferences, remember };
    setPreferences(next);
    localStorage.setItem(STYLE_KEY, JSON.stringify(next));
  }

  function previewAt(active: Drag, point: Point): Shape[] {
    if (!capture) return active.preview;
    if (active.mode === "draw") {
      const { color, width, opacity } = preferences;
      const made = tool === "select" ? null
        : newShape(tool, active.from, point, { color, width, opacity }, capture, active.id);
      return made ? [...timeline.shapes, made] : timeline.shapes;
    }
    const { original } = active;
    const next = active.mode === "move"
      ? moveShape(original, point.x - active.from.x, point.y - active.from.y, capture)
      : resizeShape(original, active.handle, point, capture);
    return timeline.shapes.map((shape) => (shape.id === original.id ? next : shape));
  }

  function press(point: Point) {
    setPopover(null);
    gesture.current = null;
    const reach = REACH / scale;
    const handle = selected ? handleAt(selected, point, reach) : null;
    if (selected && handle) {
      setDrag({ mode: "resize", handle, original: selected, preview: timeline.shapes });
      return;
    }
    const hit = shapeAt(timeline.shapes, point, reach);
    if (hit) {
      setSelectedId(hit.id);
      setDrag({ mode: "move", from: point, original: hit, preview: timeline.shapes });
      return;
    }
    setSelectedId(null);
    if (tool !== "select") setDrag({ mode: "draw", from: point, id: `s${nextId.current++}`, preview: timeline.shapes });
  }

  function release(point: Point) {
    if (!drag) return;
    const next = previewAt(drag, point);
    setTimeline((current) => commit(current, next));
    if (drag.mode === "draw" && next.some((shape) => shape.id === drag.id)) setSelectedId(drag.id);
    setDrag(null);
  }

  async function copy() {
    try {
      await host.copy(outputHash, timeline.shapes.map(toVectorShape));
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
      const path = await host.save(outputHash, saved.map(toVectorShape), name);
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
      if (dialog) {
        if (event.key === "Escape") dismiss();
        return;
      }
      const typing = event.target instanceof HTMLInputElement && event.target.type === "text";
      if (event.key === "Escape") {
        if (popover) setPopover(null);
        else if (drag) setDrag(null);
        else setSelectedId(null);
        return;
      }
      if (typing || !capture) return;
      const command = event.ctrlKey || event.metaKey;
      const key = event.key.toLowerCase();
      // After undo or redo, the next change is a step of its own.
      if (command && (key === "z" || key === "y")) gesture.current = null;
      if (command && key === "z" && !event.shiftKey) setTimeline(undo);
      else if (command && (key === "y" || (key === "z" && event.shiftKey))) setTimeline(redo);
      else if (command && key === "c" && !window.getSelection()?.toString()) void copy();
      else if (command && key === "s") openSaveAs(false);
      else if ((key === "delete" || key === "backspace") && selected) {
        setTimeline((current) => commit(current, current.shapes.filter((shape) => shape.id !== selected.id)));
        setSelectedId(null);
      } else return;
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
          arrowStyle={(selected?.kind ?? tool) === "arrow"}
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
              drawing={tool !== "select"}
              onDown={press}
              onMove={(point) => { if (drag) setDrag({ ...drag, preview: previewAt(drag, point) }); }}
              onUp={release}
              onCancel={() => setDrag(null)}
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
        />
      </div>
    </div>
  );
}
