import { AppWindow } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { areaWindows, captureAreaWindow } from "../lib/bridge";
import type { WindowChoice } from "../lib/bridge";

type Point = { x: number; y: number };
type Size = { width: number; height: number };
type Choice = WindowChoice & { iconUrl: string | null };

const contains = (window: Choice, at: Point) =>
  at.x >= window.x && at.x < window.x + window.width && at.y >= window.y && at.y < window.y + window.height;

/**
 * Picks one window on the frozen display (Figma: 04 Window picker). `frame` is
 * the frozen image's size, which the windows are measured in.
 */
export default function WindowPicker({ frame, toPixel }: {
  frame: Size;
  toPixel: (event: { clientX: number; clientY: number }) => Point | null;
}) {
  // Front first; `null` until they have been listed.
  const [windows, setWindows] = useState<Choice[] | null>(null);
  const [unlisted, setUnlisted] = useState(false);
  const [target, setTarget] = useState<number | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  const busy = useRef(false);

  useEffect(() => {
    const urls: string[] = [];
    let cancelled = false;
    void areaWindows().then(
      (listed) => {
        if (cancelled) return;
        setWindows(listed.map((window) => {
          if (!window.icon) return { ...window, iconUrl: null };
          const url = URL.createObjectURL(new Blob([new Uint8Array(window.icon)], { type: "image/png" }));
          urls.push(url);
          return { ...window, iconUrl: url };
        }));
      },
      () => {
        if (!cancelled) setUnlisted(true);
      }
    );
    return () => {
      cancelled = true;
      urls.forEach((url) => URL.revokeObjectURL(url));
    };
  }, []);

  const under = (event: { clientX: number; clientY: number }) => {
    const at = toPixel(event);
    return (at && windows?.find((window) => contains(window, at))) || null;
  };

  function capture(id: number) {
    // The overlay closes once the pixels are taken; one pick is enough.
    if (busy.current) return;
    busy.current = true;
    setFailure(null);
    captureAreaWindow(id).catch((reason) => {
      busy.current = false;
      setFailure(String(reason));
      setWindows((listed) => listed?.filter((window) => window.id !== id) ?? null);
      setTarget(null);
    });
  }

  const keys = useRef<(event: KeyboardEvent) => void>(() => {});
  useEffect(() => {
    keys.current = (event) => {
      if (event.key === "Tab") {
        event.preventDefault();
        if (!windows?.length) return;
        const step = event.shiftKey ? -1 : 1;
        const current = windows.findIndex((window) => window.id === target);
        const next = current < 0 ? (step > 0 ? 0 : windows.length - 1) : (current + step + windows.length) % windows.length;
        return setTarget(windows[next].id);
      }
      // A focused button keeps Enter for itself.
      if (event.key !== "Enter" || (event.target instanceof HTMLElement && event.target.closest("button"))) return;
      event.preventDefault();
      if (target !== null) capture(target);
    };
  });
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => keys.current(event);
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const chosen = windows?.find((window) => window.id === target) ?? null;
  const percent = (value: number, of: number) => `${(value / of) * 100}%`;
  // The middle of what can be seen of a window that runs off the display.
  const middle = (start: number, length: number, of: number) =>
    percent((Math.max(start, 0) + Math.min(start + length, of)) / 2, of);
  const pill = "pointer-events-none absolute left-1/2 w-max max-w-[90%] -translate-x-1/2 rounded-[18px] bg-[#202228] px-4 py-2 text-[13px]/[18px] font-medium text-white shadow-[0_10px_30px_#00000059,0_2px_6px_#00000033]";

  return (
    <div
      data-testid="window-picker"
      className="absolute inset-0 cursor-pointer"
      onPointerMove={(event) => setTarget(under(event)?.id ?? null)}
      onClick={(event) => {
        const window = under(event);
        if (window) capture(window.id);
      }}
    >
      {chosen ? (
        <>
          <div
            className="pointer-events-none absolute rounded-[10px] border-[3px] border-[#2f6bf2] bg-[#2f6bf233] shadow-[0_0_0_100vmax_rgb(0_0_0/0.45)]"
            style={{
              left: percent(chosen.x, frame.width),
              top: percent(chosen.y, frame.height),
              width: percent(chosen.width, frame.width),
              height: percent(chosen.height, frame.height)
            }}
          />
          <div
            data-testid="window-badge"
            className="pointer-events-none absolute flex w-max -translate-x-1/2 -translate-y-1/2 items-center gap-2.5 rounded-[10px] bg-[#202228] px-4 py-2.5 text-white shadow-[0_10px_30px_#00000059,0_2px_6px_#00000033]"
            style={{ left: middle(chosen.x, chosen.width, frame.width), top: middle(chosen.y, chosen.height, frame.height) }}
          >
            {chosen.iconUrl ? <img src={chosen.iconUrl} alt="" className="size-5" /> : <AppWindow className="size-5" />}
            <span>
              <span className="block max-w-90 truncate text-[13px]/[18px] font-medium">{chosen.title || "Untitled window"}</span>
              <span className="block text-[11px]/[15px] text-[#9a9ea8]">{chosen.width} × {chosen.height}</span>
            </span>
          </div>
        </>
      ) : (
        <div className="pointer-events-none absolute inset-0 bg-black/45" />
      )}
      <p className={`${pill} top-[8%]`}>Click to capture window · Space for area · Tab to cycle · Esc to cancel</p>
      {failure && <p role="alert" className={`${pill} top-[calc(8%+44px)]`}>{failure}. Pick another one.</p>}
      {unlisted && (
        <p role="alert" className={`${pill} top-1/2`}>Could not list the windows. Press Space to select an area.</p>
      )}
      {windows?.length === 0 && (
        <p role="status" className={`${pill} top-1/2`}>No windows to capture on this display. Press Space to select an area.</p>
      )}
    </div>
  );
}
