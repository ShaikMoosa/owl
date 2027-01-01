import { useEffect, useState } from "react";
import {
  AppWindow, Camera, Clock, Crop, Download, Lock, Monitor, Pencil, ScanText, ScrollText, Settings, Timer, Video
} from "lucide-react";
import type { LucideIcon } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { OwlMark } from "./components/owl-ui";
import ImageWorkbench from "./components/ImageWorkbench";
import HistoryView from "./components/HistoryView";
import { EVERYTHING } from "./lib/historyFilter";
import LiveCapture from "./components/LiveCapture";
import ShortcutSettings from "./components/ShortcutSettings";
import OpenImage from "./components/OpenImage";
import TextSettings from "./components/TextSettings";
import Updates, { useUpdates } from "./components/Updates";
import type { UpdatesApi } from "./components/Updates";
import { onAction, showWindow } from "./lib/bridge";
import type { CaptureMode } from "./components/LiveCapture";

type Mode = { id: string; label: string; icon: LucideIcon; ready: boolean };

/** Capture modes in the Owl All-In-One design. `ready` means it works today. */
export const MODES: Mode[] = [
  { id: "capture.area", label: "Area", icon: Crop, ready: true },
  { id: "capture.window", label: "Window", icon: AppWindow, ready: false },
  { id: "capture.fullscreen", label: "Fullscreen", icon: Monitor, ready: true },
  { id: "capture.scrolling", label: "Scrolling", icon: ScrollText, ready: false },
  { id: "capture.timer", label: "Timer", icon: Timer, ready: false },
  { id: "capture.text", label: "Text", icon: ScanText, ready: true },
  { id: "record.video", label: "Record", icon: Video, ready: false }
];

type View = "capture" | "history" | "annotate" | "settings";

const DESTINATIONS: { view: View | null; label: string; icon: LucideIcon }[] = [
  { view: "capture", label: "Capture", icon: Camera },
  { view: "history", label: "History", icon: Clock },
  { view: "annotate", label: "Annotate", icon: Pencil },
  { view: null, label: "Studio", icon: Video },
  { view: "settings", label: "Settings", icon: Settings }
];

export default function App({ subscribe = onAction, updatesApi }: { subscribe?: typeof onAction; updatesApi?: UpdatesApi } = {}) {
  const updates = useUpdates(updatesApi);
  const [view, setView] = useState<View>("capture");
  const [mode, setMode] = useState<CaptureMode>("fullscreen");
  // Kept here so the filter lasts for the session.
  const [pinnedOnly, setPinnedOnly] = useState(false);
  const [historyFilter, setHistoryFilter] = useState(EVERYTHING);

  useEffect(() => {
    document.documentElement.classList.add("dark");
  }, []);

  // A file dropped outside a drop target would otherwise replace the page.
  useEffect(() => {
    const ignore = (event: DragEvent) => event.preventDefault();
    window.addEventListener("dragover", ignore);
    window.addEventListener("drop", ignore);
    return () => {
      window.removeEventListener("dragover", ignore);
      window.removeEventListener("drop", ignore);
    };
  }, []);

  // Asked for from the tray or by shortcut; capture actions are LiveCapture's.
  useEffect(() => {
    let stop: (() => void) | undefined;
    let cancelled = false;
    void subscribe((actionId) => {
      if (actionId !== "history.open") return;
      setView("history");
      void showWindow().catch(() => {});
    }).then((unlisten) => {
      if (cancelled) unlisten();
      else stop = unlisten;
    });
    return () => {
      cancelled = true;
      stop?.();
    };
  }, [subscribe]);

  return (
    <div className="grid h-screen grid-cols-[13rem_minmax(0,1fr)] bg-background text-foreground">
      <aside aria-label="Workspace navigation" className="flex flex-col gap-4 border-r border-sidebar-border bg-sidebar p-3">
        <div className="flex items-center gap-2.5 px-2 pt-1">
          <OwlMark />
          <span className="text-base font-semibold tracking-tight">Owl</span>
        </div>
        <nav className="flex flex-col gap-0.5">
          {DESTINATIONS.map(({ view: target, label, icon: Glyph }) => (
            <Button
              key={label}
              variant={target === view ? "secondary" : "ghost"}
              size="lg"
              className="justify-start"
              disabled={target === null}
              aria-current={target === view ? "page" : undefined}
              onClick={() => target && setView(target)}
            >
              <Glyph /> {label}
              {target === null && <Badge variant="outline" className="ml-auto">Soon</Badge>}
            </Button>
          ))}
        </nav>
        {updates.available && (
          <Button variant="outline" size="sm" className="mt-auto" onClick={() => setView("settings")}>
            <Download /> Update to {updates.available.version}
          </Button>
        )}
        <p className={`${updates.available ? "" : "mt-auto "}flex items-start gap-2 px-2 text-xs text-muted-foreground`}>
          <Lock className="mt-0.5 size-3.5 shrink-0" /> Captures stay on this device.
        </p>
      </aside>

      <main className="min-h-0 overflow-auto p-6">
        {view === "annotate" && <OpenImage />}
        <div hidden={view !== "annotate"}><ImageWorkbench /></div>
        {/* Mounted on demand, so it lists the captures made since it was last open. */}
        {view === "history" && (
          <HistoryView pinnedOnly={pinnedOnly} onPinnedOnly={setPinnedOnly} filter={historyFilter} onFilter={setHistoryFilter} />
        )}
        {view === "settings" && (
          <div className="flex flex-col gap-6">
            <ShortcutSettings />
            <TextSettings />
            <Updates updates={updates} />
          </div>
        )}
        {/* Stays mounted so the shortcut works from any view. */}
        <div hidden={view !== "capture"}>
          <div className="mx-auto flex max-w-5xl flex-col gap-4">
            <h1 className="text-xl font-semibold tracking-tight">Capture</h1>
            <div role="group" aria-label="Capture modes" className="flex flex-wrap gap-1 rounded-xl border bg-card p-1.5">
              {MODES.map(({ id, label, icon: Glyph, ready }) => (
                <Button
                  key={id}
                  variant={id === `capture.${mode}` ? "secondary" : "ghost"}
                  className="h-auto min-w-20 flex-col gap-1.5 py-2.5"
                  disabled={!ready}
                  aria-pressed={ready ? id === `capture.${mode}` : undefined}
                  onClick={() => setMode(id.slice("capture.".length) as CaptureMode)}
                  title={ready ? undefined : `${label} is not in this build yet`}
                >
                  <Glyph />
                  <span className="text-xs">{label}</span>
                </Button>
              ))}
            </div>
            <LiveCapture mode={mode} onRequested={() => setView("capture")} />
          </div>
        </div>
      </main>
    </div>
  );
}
