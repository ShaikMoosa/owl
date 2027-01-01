import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  alongAngle, commit, CROP_HANDLE, cropHandlesOf, cropShape, duplicateShape, emptyTimeline, extentOf, growShape, handleAt, HIGHLIGHT, isStraight, moveShape, newShape,
  orderShape, pencilShape, placeShape, redo, resizeShape, restyleShape, shapeAt, shapeInMiddle, textShape, toWire, turnShape, undo, uses
} from "../../lib/annotate";
import type { Handle, Point, Shape, Style, Tool } from "../../lib/annotate";
import { applyAspect, fromSide, NO_FRAME, regionOf, turnedSize } from "../../lib/frame";
import type { Frame, Rect } from "../../lib/frame";
import { remembered } from "../../lib/textBitmap";
import { fileStamp } from "../../lib/fileStamp";
import { strengthName } from "../../lib/redaction";
import { snapExtent, snapPoint, snapTargets } from "../../lib/snap";
import type { Guide } from "../../lib/snap";
import TextCard from "../TextCard";
import type { Reading } from "../TextCard";
import BottomBar from "./BottomBar";
import { CropBar, FramePopover } from "./CropControls";
import type { Zoom } from "./BottomBar";
import { SaveAsDialog, UnsavedDialog } from "./Dialogs";
import type { SaveAsOutput } from "./Dialogs";
import { tauriHost } from "./host";
import type { EditorHost, LoadedCapture } from "./host";
import LayersPanel from "./LayersPanel";
import { ColorPopover, CounterPopover, RedactionPopover, SizePopover, StylePopover, TextPopover } from "./Popovers";
import { counterNumbers } from "../../lib/strokes";
import Stage, { ROTATE_GAP } from "./Stage";
import type { Modifiers } from "./Stage";
import TextEntry from "./TextEntry";
import Toolbar from "./Toolbar";
import type { PopoverName } from "./Toolbar";
import { useAutosave } from "./useAutosave";
import { useProject } from "./useProject";
import type { Start } from "./useProject";
import "./editor.css";

const STYLE_KEY = "owl.annotate.style";
type Preferences = Style & { remember: boolean };
const DEFAULTS: Preferences = {
  color: "#F5245F", width: 4, opacity: 100, remember: true,
  highlight: HIGHLIGHT, mode: "pixelate", strength: 70, dim: 60, fontSize: 24, align: "left", font: "sans"
};
const RECENT_KEY = "owl.annotate.recent";
const HEX = /^#[0-9a-f]{6}$/i;

const within = (value: unknown, low: number, high: number, or: number) =>
  typeof value === "number" && value >= low && value <= high ? value : or;
const oneOf = <T,>(value: unknown, allowed: T[], or: T) => (allowed.includes(value as T) ? (value as T) : or);

function loadRecent(): string[] {
  try {
    const stored: unknown = JSON.parse(localStorage.getItem(RECENT_KEY) ?? "null");
    if (Array.isArray(stored)) return stored.filter((c): c is string => typeof c === "string" && HEX.test(c)).slice(0, 8);
  } catch {
    // A damaged value starts an empty list.
  }
  return [];
}

/** The sizes the toolbar offers for what is being sized. */
const SIZES = {
  Width: [2, 4, 6, 8, 12, 16].map((value) => ({ value, name: `${value} px` })),
  Size: [16, 24, 32, 48, 64].map((value) => ({ value, name: `${value} pt` })),
  Strength: [30, 55, 80].map((value) => ({ value, name: strengthName(value) })),
  Dim: [40, 60, 80].map((value) => ({ value, name: `${value}%` }))
};

function loadPreferences(): Preferences {
  try {
    const stored = JSON.parse(localStorage.getItem(STYLE_KEY) ?? "null") as Partial<Preferences> | null;
    if (stored?.remember === false) return { ...DEFAULTS, remember: false };
    if (stored && /^#[0-9a-f]{6}$/i.test(stored.color ?? "") && stored.width! >= 1 && stored.width! <= 24 && stored.opacity! >= 10 && stored.opacity! <= 100) {
      const arrow = ["curved", "tapered", "double"].includes(stored.arrow ?? "") ? stored.arrow : undefined;
      return {
        ...DEFAULTS, ...stored, arrow, shadow: stored.shadow === true,
        highlight: HEX.test(stored.highlight ?? "") ? stored.highlight : HIGHLIGHT,
        mode: oneOf(stored.mode, ["pixelate", "blur", "solid"], "pixelate"),
        strength: within(stored.strength, 10, 100, 70),
        dim: within(stored.dim, 20, 90, 60),
        fontSize: within(stored.fontSize, 8, 200, 24),
        align: oneOf(stored.align, ["left", "center", "right"], "left"),
        font: oneOf(stored.font, ["sans", "serif", "mono"], "sans")
      };
    }
  } catch {
    // A damaged value falls back to the starting style.
  }
  return DEFAULTS;
}

type Cropping = {
  rect: Rect;
  aspect: string;
  drag: { handle: Handle | null; offset: Point; from: Point; rect: Rect } | null;
};
type Preview = { preview: Shape[]; guides: Guide[] };
type Drag = Preview & (
  | { mode: "draw"; from: Point; id: string; points: Point[] }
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

/** The first number no shape of an opened drawing has taken. */
const after = (shapes: Shape[]) =>
  1 + Math.max(0, ...shapes.map((shape) => Number(/^s(\d+)$/.exec(shape.id)?.[1] ?? 0)));

/** The Annotate window (Figma page 03): one stored capture and shapes over it. */
export default function AnnotateWindow({ outputHash, host = tauriHost, start }: {
  outputHash: string;
  host?: EditorHost;
  /** What the window opens with: a project's drawing, or a recovered one. */
  start?: Start;
}) {
  const [capture, setCapture] = useState<LoadedCapture | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [timeline, setTimeline] = useState(() => ({ ...emptyTimeline, ...start?.scene }));
  const project = useProject(host, start);
  const [cropping, setCropping] = useState<Cropping | null>(null);
  // A turn or size being tried, before it is applied.
  const [framing, setFraming] = useState<Frame | null>(null);
  const [tool, setTool] = useState<Tool>("arrow");
  // The next counter placed starts the numbering again.
  const [restartNext, setRestartNext] = useState(false);
  const [preferences, setPreferences] = useState(loadPreferences);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [drag, setDrag] = useState<Drag | null>(null);
  const [popover, setPopover] = useState<PopoverName | null>(null);
  const [dialog, setDialog] = useState<"save" | "unsaved" | null>(null);
  const [status, setStatus] = useState("");
  // Text read from the picture, with the drawing it was read from.
  const [reading, setReading] = useState<(Reading & { id: number; shapes: Shape[]; frame: Frame }) | null>(null);
  const reads = useRef(0);
  const [saveError, setSaveError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [zoom, setZoom] = useState<Zoom>(start?.zoom ?? "fit");
  const [layers, setLayers] = useState(false);
  const [room, setRoom] = useState({ width: 0, height: 0 });
  const nextId = useRef(after(timeline.shapes));
  // Set while one slider or picker movement is still changing the same shape.
  const gesture = useRef<string | null>(null);
  const closeAfterSave = useRef(false);
  const [asking, setAsking] = useState<{ name: string; format: SaveAsOutput["format"] }>({ name: "", format: "png" });

  const [recent, setRecent] = useState(loadRecent);
  // The text being typed; it joins the drawing when the field is left.
  const [editing, setEditing] = useState<Shape | null>(null);
  const editingRef = useRef<Shape | null>(null);

  const shapes = drag?.preview ?? timeline.shapes;
  const selected = shapes.find((shape) => shape.id === selectedId);
  // A hidden shape can stay selected in Layers, but is not edited unseen.
  const target = selected?.hidden ? undefined : selected;
  const style: Style = target ?? preferences;
  // What the toolbar is acting on: the selection, or else the tool in hand.
  const kind = target?.kind ?? (tool === "select" ? null : tool);
  const numbers = useMemo(() => counterNumbers(shapes), [shapes]);
  const drawText = useMemo(() => remembered(host.drawText), [host]);
  const bitmaps = useMemo(
    () => new Map(shapes.filter((shape) => shape.kind === "text").map((shape) => [shape.id, drawText(shape)])),
    [drawText, shapes]
  );
  const closeAsked = useRef<() => boolean>(() => false);

  // While cropping, the whole capture is shown as it was taken.
  const shownFrame = framing ?? (cropping ? NO_FRAME : timeline.frame);
  // 100% is one capture pixel to one screen pixel.
  const ratio = window.devicePixelRatio || 1;
  const picture = capture && turnedSize(shownFrame, capture);
  // The crop bar lies over the foot of the canvas, clear of the bottom handle.
  const below = cropping && !framing ? 144 : 80;
  const fit = picture && room.width > 0
    ? Math.min(1, ((room.width - 80) * ratio) / picture.width, ((room.height - below) * ratio) / picture.height)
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
    void host.onCloseRequested(() => closeAsked.current()).then((unlisten) => {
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

  /** A text box as tall as what it says. */
  function fitText(shape: Shape): Shape {
    const height = drawText(shape)?.height ?? Math.round((shape.fontSize ?? 24) * 1.35);
    return { ...shape, end: { x: shape.end.x, y: shape.start.y + height } };
  }

  // What would be lost if Owl ended now, text still being typed included.
  const drawing = useMemo(() => {
    if (!editing?.text?.trim()) return { shapes: timeline.shapes, frame: timeline.frame };
    const height = drawText(editing)?.height ?? Math.round((editing.fontSize ?? 24) * 1.35);
    const typed = { ...editing, end: { x: editing.end.x, y: editing.start.y + height } };
    const others = timeline.shapes.some((shape) => shape.id === typed.id)
      ? timeline.shapes.map((shape) => (shape.id === typed.id ? typed : shape))
      : [...timeline.shapes, typed];
    return { shapes: others, frame: timeline.frame };
  }, [timeline.shapes, timeline.frame, editing, drawText]);
  const autosave = useAutosave(host, drawing, zoom === "fit" ? undefined : zoom, project.changes(drawing));

  /** Close for good, once nothing is left to recover. */
  async function leave() {
    await autosave.leave();
    await host.destroy();
  }

  function restyle(patch: Partial<Style>, key?: string) {
    // The highlighter keeps a colour of its own.
    const kept = kind === "highlighter" && patch.color ? { highlight: patch.color } : patch;
    const next = { ...preferences, ...kept };
    setPreferences(next);
    if (next.remember) localStorage.setItem(STYLE_KEY, JSON.stringify(next));
    if (!target) return;
    const restyled = (shape: Shape) => {
      const styled = restyleShape(shape, patch);
      return styled.kind === "text" && !same(styled, shape) ? fitText(styled) : styled;
    };
    // There is one dimming for the whole picture, so every spotlight takes it.
    const meant = (shape: Shape) => shape.id === target.id || (patch.dim !== undefined && shape.kind === "spotlight");
    const changed = timeline.shapes.map((shape) => (meant(shape) ? restyled(shape) : shape));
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

  const drawable = (all: Shape[]) => toWire(all, drawText);

  /** One change to the shapes. `continuing` joins it to the change before. */
  function change(next: Shape[], continuing = false) {
    setTimeline((current) => (continuing ? { ...current, shapes: next, future: [] } : commit(current, next)));
  }

  const replace = (next: Shape) => timeline.shapes.map((shape) => (shape.id === next.id ? next : shape));

  function used(shape: Shape) {
    if (!uses(shape.kind, "color") || shape.kind === "highlighter") return;
    const next = [shape.color, ...recent.filter((color) => color !== shape.color)].slice(0, 8);
    setRecent(next);
    localStorage.setItem(RECENT_KEY, JSON.stringify(next));
  }

  function add(shape: Shape) {
    change([...timeline.shapes, shape]);
    setSelectedId(shape.id);
    used(shape);
  }

  function write(shape: Shape) {
    editingRef.current = shape;
    setEditing(shape);
    setSelectedId(shape.id);
  }

  /** Put what was typed into the drawing, and return the shapes as they are then. */
  function finishText(): Shape[] {
    const typed = editingRef.current;
    if (!typed) return timeline.shapes;
    editingRef.current = null;
    setEditing(null);
    const exists = timeline.shapes.some((shape) => shape.id === typed.id);
    let next = timeline.shapes;
    if (typed.text?.trim()) {
      const fitted = fitText(typed);
      next = exists ? replace(fitted) : [...timeline.shapes, fitted];
      used(fitted);
    } else {
      if (exists) next = timeline.shapes.filter((shape) => shape.id !== typed.id);
      setSelectedId(null);
    }
    change(next);
    return next;
  }

  const newId = () => `s${nextId.current++}`;

  const counted = (made: Shape | null) =>
    made?.kind === "counter" && restartNext ? { ...made, restart: true } : made;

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
        : tool === "pencil" ? pencilShape([...active.points, point], preferences, capture, active.id)
        : counted(newShape(tool, active.from, to.point, preferences, capture, active.id));
      return { preview: made ? [...timeline.shapes, made] : timeline.shapes, guides: made && tool !== "pencil" ? to.guides : [] };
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

  function leaveCrop() {
    setCropping(null);
    setFraming(null);
  }

  function startCrop() {
    if (!capture) return;
    finishText();
    setSelectedId(null);
    setPopover(null);
    setFraming(null);
    setCropping({ rect: regionOf(timeline.frame, capture), aspect: "free", drag: null });
  }

  const ratioOf = (aspect: string) => {
    if (aspect === "free" || !capture) return null;
    if (aspect === "original") return capture.width / capture.height;
    const [across, down] = aspect.split(":").map(Number);
    return across / down;
  };

  /** The crop rectangle once `handle` (or, unset, the whole of it) is taken to `to`. */
  function dragCrop(start: Rect, handle: Handle | null, from: Point, to: Point, aspect: string): Rect {
    if (!capture) return start;
    const box = cropShape(start);
    // The pointer is on an edge between pixels; the box's corners are the
    // pixels just inside it.
    const inside = handle && {
      x: to.x + (handle.includes("w") ? 0.5 : -0.5),
      y: to.y + (handle.startsWith("n") ? 0.5 : -0.5)
    };
    const moved = handle && inside
      ? resizeShape(box, handle, inside, capture)
      : moveShape(box, to.x - from.x, to.y - from.y, capture);
    const rect = {
      x: moved.start.x,
      y: moved.start.y,
      width: moved.end.x - moved.start.x + 1,
      height: moved.end.y - moved.start.y + 1
    };
    const ratio = handle && ratioOf(aspect);
    if (!ratio) return rect;
    if (handle === "n" || handle === "s") return fromSide(rect, handle, ratio, capture);
    const fitted = applyAspect(rect, ratio);
    // The side across from the handle stays where it is.
    return {
      ...fitted,
      x: handle.includes("w") ? rect.x + rect.width - fitted.width : rect.x,
      y: handle.startsWith("n") ? rect.y + rect.height - fitted.height : rect.y
    };
  }

  function chooseAspect(aspect: string) {
    if (!cropping || !capture) return;
    const ratio = ratioOf(aspect);
    setCropping({ ...cropping, aspect, rect: ratio ? applyAspect(cropping.rect, ratio) : cropping.rect });
  }

  function applyFrame(frame: Frame) {
    setTimeline((current) => commit(current, current.shapes, frame));
    leaveCrop();
  }

  function applyCrop() {
    if (!cropping || !capture) return;
    const { rect } = cropping;
    const whole = rect.x === 0 && rect.y === 0 && rect.width === capture.width && rect.height === capture.height;
    const next: Frame = { ...timeline.frame, crop: rect };
    if (whole) delete next.crop;
    // A size chosen for the old crop would stretch the new one.
    if (JSON.stringify(next.crop) !== JSON.stringify(timeline.frame.crop)) delete next.size;
    applyFrame(next);
  }

  /** The crop handle under the pointer: its drawn square first, then near its point. */
  function cropGrab(rect: Rect, point: Point) {
    if (!capture) return undefined;
    const handles = cropHandlesOf(rect, capture, 1 / scale);
    const half = CROP_HANDLE / scale;
    return handles.find(({ centre }) => Math.abs(centre.x - point.x) <= half && Math.abs(centre.y - point.y) <= half)
      ?? handles.find((item) => Math.hypot(item.point.x - point.x, item.point.y - point.y) <= REACH / scale);
  }

  /** Where the dragged crop handle is now: it keeps its distance from the pointer. */
  const carried = (point: Point, offset: Point) => ({ x: point.x + offset.x, y: point.y + offset.y });

  function press(point: Point, held: Modifiers) {
    setPopover(null);
    gesture.current = null;
    if (!capture) return;
    if (framing) return;
    if (cropping) {
      const grabbed = cropGrab(cropping.rect, point);
      const { x, y, width, height } = cropping.rect;
      const inside = point.x >= x && point.x <= x + width && point.y >= y && point.y <= y + height;
      const offset = grabbed ? { x: grabbed.point.x - point.x, y: grabbed.point.y - point.y } : { x: 0, y: 0 };
      if (grabbed || inside) {
        setCropping({ ...cropping, drag: { handle: grabbed?.handle ?? null, offset, from: point, rect: cropping.rect } });
      }
      return;
    }
    // A press away from the text being typed only finishes it.
    if (editingRef.current) {
      finishText();
      return;
    }
    const reach = REACH / scale;
    const still = { preview: timeline.shapes, guides: [] };
    const handle = target ? handleAt(target, point, reach, ROTATE_GAP / scale) : null;
    if (target && handle) {
      setDrag({ mode: "resize", handle, original: target, ...still });
      return;
    }
    // Marks over an area are grabbed with Select or their own tool, so the
    // other tools can draw inside them.
    const grabbed = tool === "select" ? timeline.shapes : timeline.shapes.filter(
      (shape) => shape.kind === tool || !["redact", "highlighter", "spotlight"].includes(shape.kind)
    );
    const hit = shapeAt(grabbed, point, reach);
    if (hit) {
      setSelectedId(hit.id);
      setDrag({ mode: "move", from: point, original: hit, ...still });
      return;
    }
    setSelectedId(null);
    if (tool === "select") return;
    // The number is used only once something is drawn with it.
    const id = `s${nextId.current}`;
    const loose = held.alt || tool === "pencil" || tool === "counter";
    const from = loose ? point : snapPoint(point, snapTargets(timeline.shapes, id, capture), reach).point;
    setDrag({ mode: "draw", from, id, points: [point], ...still });
  }

  function move(point: Point, held: Modifiers) {
    if (cropping) {
      setCropping((current) => current?.drag
        ? {
          ...current,
          rect: dragCrop(current.drag.rect, current.drag.handle, current.drag.from, carried(point, current.drag.offset), current.aspect)
        }
        : current);
      return;
    }
    setDrag((current) => {
      if (!current) return current;
      const next = current.mode === "draw" ? { ...current, points: [...current.points, point] } : current;
      return { ...next, ...previewAt(current, point, held) };
    });
  }

  function release(point: Point, held: Modifiers) {
    if (cropping) {
      setCropping((current) => current?.drag
        ? {
          ...current,
          rect: dragCrop(current.drag.rect, current.drag.handle, current.drag.from, carried(point, current.drag.offset), current.aspect),
          drag: null
        }
        : current);
      return;
    }
    if (!drag || !capture) return;
    setDrag(null);
    if (drag.mode === "draw" && tool === "text") {
      // A click is enough to start typing.
      nextId.current += 1;
      write(textShape(drag.from, point, preferences, capture, drag.id));
      return;
    }
    let { preview } = previewAt(drag, point, held);
    const resized = drag.mode === "resize" && drag.original.kind === "text" ? drag.original.id : null;
    if (resized) preview = preview.map((shape) => (shape.id === resized ? fitText(shape) : shape));
    change(preview);
    const made = drag.mode === "draw" ? preview.find((shape) => shape.id === drag.id) : undefined;
    if (made) {
      nextId.current += 1;
      setSelectedId(made.id);
      if (made.kind === "counter") setRestartNext(false);
      used(made);
    }
  }

  /** What Enter does on the canvas: a shape in the middle, for drawing without a pointer. */
  function drawInMiddle() {
    if (!capture || tool === "select") return;
    const middle = { x: (capture.width - 1) / 2, y: (capture.height - 1) / 2 };
    const made = counted(shapeInMiddle(tool, middle, preferences, capture, `s${nextId.current}`));
    if (!made) return;
    nextId.current += 1;
    if (made.kind === "counter") setRestartNext(false);
    if (made.kind === "text") write(made);
    else add(made);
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
      let next = command ? growShape(shape, dx, dy, capture) : moveShape(shape, dx, dy, capture);
      // A new width wraps text differently.
      if (command && next.kind === "text") next = fitText(next);
      change(replace(next), event.repeat);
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
      await host.copy(outputHash, drawable(finishText()), timeline.frame);
      setStatus("Copied to the clipboard.");
    } catch (error) {
      setStatus(`Copy failed: ${message(error)}`);
    }
  }

  function copyText() {
    const shapes = finishText();
    const { frame } = timeline;
    const id = ++reads.current;
    // An answer to an earlier request is dropped.
    const settle = (next: Reading) => {
      if (reads.current === id) setReading({ ...next, id, shapes, frame });
    };
    setPopover(null);
    setReading({ status: "reading", id, shapes, frame });
    host.readText(outputHash, drawable(shapes), frame).then(
      (result) => settle({ status: "done", result }),
      (error) => settle({ status: "failed", reason: message(error) })
    );
  }

  function closeText() {
    reads.current += 1;
    setReading(null);
  }

  // Words read before a change may no longer be what the picture shows.
  const textCard = reading && reading.shapes === timeline.shapes && reading.frame === timeline.frame ? reading : null;

  function openSaveAs(thenClose: boolean) {
    finishText();
    closeAfterSave.current = thenClose;
    setAsking({
      name: project.name ?? `Owl ${fileStamp(new Date()).join(" ")}`,
      format: project.name === null ? "png" : "owl"
    });
    setSaveError(null);
    setPopover(null);
    setDialog("save");
  }

  const writeProject = (kept: Shape[], name?: string) => project.write(
    { shapes: kept, frame: timeline.frame }, zoom === "fit" ? undefined : zoom, drawable(kept), name
  );

  /** Save over the project's file, which needs no questions. */
  async function saveInPlace(thenClose: boolean) {
    const kept = finishText();
    setPopover(null);
    try {
      setStatus(`Saved to ${await writeProject(kept)}`);
      setDialog(null);
      if (thenClose) await leave();
    } catch (error) {
      setDialog(null);
      setStatus(`Save failed: ${message(error)}`);
      void host.keepOpen();
    }
  }

  async function save(name: string, output: SaveAsOutput) {
    const { shapes: kept, frame } = timeline;
    setSaving(true);
    try {
      let path: string;
      // A picture of a project leaves the project itself unsaved.
      let keeps = true;
      if (output.format === "owl") path = await writeProject(kept, name);
      else {
        path = await host.save(outputHash, drawable(kept), name, frame, output);
        keeps = project.exported({ shapes: kept, frame });
      }
      setStatus(keeps ? `Saved to ${path}` : `Saved to ${path}. The project has not been saved.`);
      setDialog(null);
      if (closeAfterSave.current && keeps) await leave();
      else if (closeAfterSave.current) void host.keepOpen();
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
      const typing = event.target instanceof HTMLTextAreaElement
        || (event.target instanceof HTMLInputElement && (event.target.type === "text" || event.target.type === "number"));
      const adjusting = event.target instanceof HTMLInputElement || event.target instanceof HTMLSelectElement;
      if (cropping && capture) {
        if (event.key === "Escape") {
          if (framing) setFraming(null);
          else leaveCrop();
          return;
        }
        if (typing || adjusting || framing) return;
        const nudge = NUDGES[event.key];
        if (event.key === "Enter") applyCrop();
        else if (nudge) {
          const by = event.shiftKey ? 10 : 1;
          const { x, y, width, height } = cropping.rect;
          const [dx, dy] = [nudge[0] * by, nudge[1] * by];
          const ratio = ratioOf(cropping.aspect);
          let rect: Rect;
          if (!command) rect = dragCrop(cropping.rect, null, { x: 0, y: 0 }, { x: dx, y: dy }, cropping.aspect);
          // Each arrow changes one side, so a locked ratio follows that one.
          else if (ratio) {
            const grown = { x, y, width: Math.max(1, width + dx), height: Math.max(1, height + dy) };
            rect = fromSide(grown, dx ? "e" : "s", ratio, capture);
          } else rect = dragCrop(cropping.rect, "se", { x: 0, y: 0 }, { x: x + width - 0.5 + dx, y: y + height - 0.5 + dy }, cropping.aspect);
          setCropping({ ...cropping, rect });
        } else return;
        event.preventDefault();
        return;
      }
      if (event.key === "Escape") {
        if (textCard) closeText();
        else if (popover) setPopover(null);
        else if (drag) setDrag(null);
        else setSelectedId(null);
        return;
      }
      if (typing || !capture) return;
      // After undo or redo, the next change is a step of its own.
      if (command && (key === "z" || key === "y")) gesture.current = null;
      if (command && key === "z" && !event.shiftKey) setTimeline(undo);
      else if (command && (key === "y" || (key === "z" && event.shiftKey))) setTimeline(redo);
      // With the text card open, Ctrl+C is the card's.
      else if (command && key === "c" && !textCard && !window.getSelection()?.toString()) void copy();
      else if (command && key === "s") {
        if (project.hasFile && !event.shiftKey) void saveInPlace(false);
        else openSaveAs(false);
      }
      else if (adjusting || drag || !target || !editKey(event, target)) return;
      event.preventDefault();
    };
  });
  useEffect(() => {
    closeAsked.current = () => {
      const now = finishText();
      if (!project.changed({ shapes: now, frame: timeline.frame })) return false;
      setPopover(null);
      setDialog("unsaved");
      return true;
    };
  });
  useEffect(() => {
    const listener = (event: KeyboardEvent) => keys.current(event);
    window.addEventListener("keydown", listener);
    return () => window.removeEventListener("keydown", listener);
  }, []);

  const added = timeline.shapes.filter((shape) => !project.saved?.shapes.some((old) => old.id === shape.id)).length;
  const modal = dialog !== null;

  // A counter's size is in its style; where a width would be, it is numbering.
  const sizeName = kind === "text" ? "Size" : kind === "redact" ? "Strength" : kind === "spotlight" ? "Dim"
    : kind === "counter" ? "Numbering" : "Width";
  const sizeValue = sizeName === "Size" ? style.fontSize ?? 24
    : sizeName === "Strength" ? style.strength ?? 70
    // A selected spotlight shows the dimming in effect, which is the last one's.
    : sizeName === "Dim" ? (target && shapes.filter((shape) => shape.kind === "spotlight" && !shape.hidden).at(-1)?.dim)
      || (style.dim ?? 60)
    : style.width;
  const color = target?.color ?? (tool === "highlighter" ? preferences.highlight ?? HIGHLIGHT : preferences.color);

  return (
    <div className="annotate">
      <div inert={modal}>
        <Toolbar
          tool={tool}
          cropping={cropping !== null}
          onCrop={() => { if (cropping) leaveCrop(); else startCrop(); }}
          onTool={(next) => {
            leaveCrop();
            setTool(next);
            setSelectedId(null);
          }}
          styleIcon={kind === "redact" ? "redact" : kind === "text" ? "text" : kind === "arrow" ? "arrow"
            : kind === "counter" ? "counter" : kind === "spotlight" ? "spotlight" : "line"}
          color={color}
          size={sizeName === "Numbering" ? "1, 2, 3"
            : sizeName === "Width" ? `${style.width} px`
            : sizeName === "Size" ? `${sizeValue} pt`
            : sizeName === "Dim" ? `Dim ${sizeValue}%`
            : strengthName(sizeValue)}
          menus={{
            color: { name: "Color", disabled: kind !== null && !uses(kind, "color") },
            width: { name: sizeName, disabled: (sizeName === "Width" && kind !== null && !uses(kind, "width"))
              // A solid block has no strength to set.
              || (sizeName === "Strength" && style.mode === "solid") },
            style: {
              name: kind === "redact" ? "Redaction" : kind === "text" ? "Text style" : "Style",
              disabled: kind === "highlighter" || kind === "spotlight"
            }
          }}
          popover={popover}
          onPopover={(name) => {
            gesture.current = null;
            setPopover(name);
          }}
          popovers={{
            color: (
              <ColorPopover
                color={color}
                recent={recent}
                onColor={(picked, key) => restyle({ color: picked }, key)}
                onGestureEnd={() => { gesture.current = null; }}
              />
            ),
            width: sizeName === "Numbering" ? (
              <CounterPopover
                next={restartNext}
                onNext={() => setRestartNext((armed) => !armed)}
                restarted={target?.kind === "counter" ? target.restart === true : null}
                onRestart={() => {
                  if (target) change(replace({ ...target, restart: target.restart ? undefined : true }));
                }}
              />
            ) : (
              <SizePopover
                label={sizeName}
                options={SIZES[sizeName]}
                value={sizeValue}
                onPick={(value) => {
                  restyle(sizeName === "Width" ? { width: value } : sizeName === "Size" ? { fontSize: value }
                    : sizeName === "Dim" ? { dim: value } : { strength: value });
                  setPopover(null);
                }}
              />
            ),
            style: kind === "redact" ? (
              <RedactionPopover
                style={style}
                regions={shapes.filter((shape) => shape.kind === "redact" && !shape.hidden).length}
                onStyle={restyle}
                onGestureEnd={() => { gesture.current = null; }}
              />
            ) : kind === "text" ? (
              <TextPopover style={style} onStyle={restyle} onGestureEnd={() => { gesture.current = null; }} />
            ) : (
              <StylePopover
                style={style}
                arrows={kind === "arrow"}
                remember={preferences.remember}
                onRemember={setRemember}
                onStyle={restyle}
                onGestureEnd={() => { gesture.current = null; }}
              />
            )
          }}
          onSaveAs={() => { if (capture) openSaveAs(false); }}
          unsaved={project.changed({ shapes: timeline.shapes, frame: timeline.frame })}
          window={{
            minimize: () => void host.minimize(),
            toggleMaximize: () => void host.toggleMaximize(),
            close: () => void host.close()
          }}
        />
      </div>
      <main className="annotate-main">
        {/* Room to scroll the bottom handle out from under the crop bar. */}
        <div className={`annotate-canvas${cropping && !framing ? " is-cropping" : ""}`} ref={canvas}>
          {capture ? (
            <Stage
              capture={capture}
              scale={scale}
              frame={shownFrame}
              crop={cropping && !framing ? cropping.rect : undefined}
              shapes={editing ? shapes.filter((shape) => shape.id !== editing.id) : shapes}
              selected={editing ? undefined : selected}
              guides={drag?.guides ?? []}
              drawing={tool !== "select"}
              numbers={numbers}
              bitmaps={bitmaps}
              onDown={press}
              onMove={move}
              onUp={release}
              onCancel={() => setDrag(null)}
              onEnter={() => { if (cropping) applyCrop(); else if (target?.kind === "text") write(target); else drawInMiddle(); }}
              onDouble={(point) => {
                const hit = shapeAt(timeline.shapes, point, REACH / scale);
                if (hit?.kind === "text") {
                  setDrag(null);
                  write(hit);
                }
              }}
            >
              {editing && (
                <TextEntry
                  key={editing.id}
                  shape={editing}
                  scale={scale}
                  onText={(text) => write({ ...editing, text })}
                  onDone={() => { finishText(); }}
                />
              )}
            </Stage>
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
        {cropping && !framing && (
          <CropBar
            rect={cropping.rect}
            aspect={cropping.aspect}
            onAspect={chooseAspect}
            onFrame={() => {
              const next: Frame = { ...timeline.frame, crop: cropping.rect };
              const { rect } = cropping;
              if (capture && rect.width === capture.width && rect.height === capture.height) delete next.crop;
              setFraming(next);
            }}
            onCancel={leaveCrop}
            onApply={applyCrop}
          />
        )}
        {framing && capture && (
          <FramePopover
            frame={framing}
            capture={capture}
            onFrame={setFraming}
            onReset={() => setFraming(framing.crop ? { angle: 0, crop: framing.crop } : NO_FRAME)}
            onApply={() => applyFrame(framing)}
          />
        )}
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
        {textCard && (
          <div className="annotate-text" inert={modal}>
            <TextCard key={textCard.id} reading={textCard} onClose={closeText} />
          </div>
        )}
        {dialog === "save" && (
          <SaveAsDialog
            defaultName={asking.name}
            defaultFormat={asking.format}
            error={saveError}
            busy={saving}
            onSave={(name, output) => void save(name, output)}
            onCancel={dismiss}
          />
        )}
        {dialog === "unsaved" && (
          <UnsavedDialog
            added={added}
            onRevert={() => void leave()}
            onCancel={dismiss}
            onSave={() => { if (project.hasFile) void saveInPlace(true); else openSaveAs(true); }}
          />
        )}
      </main>
      <div inert={modal}>
        <BottomBar
          zoom={zoom}
          fitPercent={Math.round(Math.max(fit, 0.05) * 100)}
          onZoom={setZoom}
          status={autosave.stopped ? `Autosave stopped: ${autosave.stopped}. Save your work to keep it.` : status}
          canCopy={capture !== null}
          onCopy={() => void copy()}
          onCopyText={copyText}
          layers={layers}
          onLayers={() => setLayers((shown) => !shown)}
        />
      </div>
    </div>
  );
}
