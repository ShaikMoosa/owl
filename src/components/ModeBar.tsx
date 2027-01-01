import { AppWindow, Monitor, Scan, ScanText, SquareArrowDown, Timer, Video } from "lucide-react";

export type BarMode = "area" | "fullscreen" | "window" | "text";

/** In the design's order. A mode without an `id` is not in this build. */
const MODES: { label: string; icon: typeof Scan; id?: BarMode }[] = [
  { id: "area", label: "Area", icon: Scan },
  { id: "fullscreen", label: "Fullscreen", icon: Monitor },
  { id: "window", label: "Window", icon: AppWindow },
  { label: "Scrolling", icon: SquareArrowDown },
  { label: "Timer", icon: Timer },
  { id: "text", label: "Text", icon: ScanText },
  { label: "Record", icon: Video }
];

/** The All-In-One capture bar (Figma: 02 All-In-One). */
export default function ModeBar({ selected, onChoose }: { selected: BarMode; onChoose: (mode: BarMode) => void }) {
  return (
    <div role="group" aria-label="Capture modes"
      className="flex cursor-default gap-0.5 rounded-xl border border-white bg-[#202228] p-1.5 text-white shadow-[0_10px_30px_#00000059,0_2px_6px_#00000033]">
      {MODES.map(({ id, label, icon: Glyph }) => (
        <button
          key={label}
          type="button"
          disabled={!id}
          title={id ? undefined : `${label} is not in this build yet`}
          aria-pressed={id && id !== "fullscreen" ? id === selected : undefined}
          className="flex h-[58px] w-[76px] flex-col items-center justify-center gap-1.5 rounded-lg text-[11px] enabled:hover:bg-white/10 disabled:opacity-40 aria-pressed:bg-[#2f6bf2]"
          onClick={(event) => {
            if (!id) return;
            onChoose(id);
            // After a mouse click the next Enter is for the capture, not this button.
            if (event.detail > 0) event.currentTarget.blur();
          }}
        >
          <Glyph className="size-5" />
          {label}
        </button>
      ))}
    </div>
  );
}
