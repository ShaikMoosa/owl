import { useEffect, useRef, useState } from "react";
import { areaBackdrop, areaNotice, finishAreaCapture } from "../lib/bridge";
import { toImageRect } from "../lib/selection";

type Point = { x: number; y: number };

/** Fullscreen selection surface drawn over the frozen display. */
export default function AreaOverlay() {
  const [backdrop, setBackdrop] = useState<string | null>(null);
  // Why this opened, when it was asked to repeat the previous area.
  const [notice, setNotice] = useState<string | null>(null);
  const [from, setFrom] = useState<Point | null>(null);
  const [to, setTo] = useState<Point | null>(null);
  const image = useRef<HTMLImageElement>(null);
  const [size, setSize] = useState<{ width: number; height: number } | null>(null);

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
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") void finishAreaCapture(null);
    };
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("keydown", onKey);
      if (url) URL.revokeObjectURL(url);
    };
  }, []);

  function selection(end: Point) {
    const shown = image.current;
    if (!from || !shown) return null;
    return toImageRect(from, end,
      { width: shown.clientWidth, height: shown.clientHeight },
      { width: shown.naturalWidth, height: shown.naturalHeight });
  }

  return (
    <div
      role="application"
      aria-label="Drag to select an area. Press Escape to cancel."
      className="fixed inset-0 cursor-crosshair touch-none overflow-hidden select-none"
      onContextMenu={(event) => {
        event.preventDefault();
        void finishAreaCapture(null);
      }}
      onPointerDown={(event) => {
        if (event.button !== 0) return;
        event.currentTarget.setPointerCapture?.(event.pointerId);
        setFrom({ x: event.clientX, y: event.clientY });
        setTo(null);
      }}
      onPointerMove={(event) => {
        if (!from) return;
        const end = { x: event.clientX, y: event.clientY };
        setTo(end);
        setSize(selection(end));
      }}
      onPointerUp={(event) => {
        const chosen = selection({ x: event.clientX, y: event.clientY });
        setFrom(null);
        setTo(null);
        // A click without a drag is not a selection.
        if (chosen && chosen.width > 2 && chosen.height > 2) void finishAreaCapture(chosen);
      }}
    >
      {backdrop && <img ref={image} src={backdrop} alt="" draggable={false} className="h-full w-full" />}
      {from && to ? (
        <div
          className="pointer-events-none absolute border border-primary shadow-[0_0_0_100vmax_rgb(0_0_0/0.45)]"
          style={{
            left: Math.min(from.x, to.x),
            top: Math.min(from.y, to.y),
            width: Math.abs(to.x - from.x),
            height: Math.abs(to.y - from.y)
          }}
        >
          {size && (
            <span className="absolute top-1 left-1 rounded bg-black/70 px-1.5 py-0.5 text-xs text-white">
              {size.width} × {size.height}
            </span>
          )}
        </div>
      ) : (
        <div className="pointer-events-none absolute inset-0 bg-black/30" />
      )}
      {notice && !from && (
        <div role="status"
          className="pointer-events-none absolute top-8 left-1/2 -translate-x-1/2 rounded-xl bg-black/80 px-4 py-3 text-center text-white">
          <p className="text-sm font-medium">{notice}</p>
          <p className="text-xs opacity-75">Drag to choose a new area, or press Esc to cancel.</p>
        </div>
      )}
    </div>
  );
}
