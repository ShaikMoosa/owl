import { useEffect, useMemo, useState } from "react";
import golden from "../contracts/actions.golden.json";
import type { ActionDescriptor, ActionSnapshot } from "./contracts/actionTypes";
import { listActions } from "./lib/bridge";
import { Badge, Button, Icon, Kbd, OwlMark, SectionLabel, Switch } from "./components/ui";
import type { IconName } from "./components/ui";
import ImageWorkbench from "./components/ImageWorkbench";
import LiveCapture from "./components/LiveCapture";

type DockItem = { id: string; label: string; icon: IconName };

/** The seven capture modes from the Owl All-In-One design. */
export const DOCK: DockItem[] = [
  { id: "capture.area", label: "Area", icon: "crop" },
  { id: "capture.fullscreen", label: "Fullscreen", icon: "photo" },
  { id: "capture.window", label: "Window", icon: "video" },
  { id: "capture.scrolling", label: "Scrolling", icon: "upload" },
  { id: "capture.timer", label: "Timer", icon: "stopwatch" },
  { id: "capture.text", label: "OCR", icon: "search" },
  { id: "record.video", label: "Record", icon: "camera" }
];

const fallback = golden as ActionSnapshot;

function acceleratorKeys(accelerator: string | null): string[] {
  if (!accelerator) return [];
  return accelerator.replaceAll("Ctrl", "Ctrl").split("+");
}

export default function App() {
  const [actions, setActions] = useState<ActionDescriptor[]>(fallback.actions);
  const [activeId, setActiveId] = useState("capture.window");
  const [feedback, setFeedback] = useState("Window capture is ready in the preview dock.");
  const [quickAccess, setQuickAccess] = useState(true);
  const [rememberTool, setRememberTool] = useState(true);
  const [localOnly, setLocalOnly] = useState(true);
  const [runtime, setRuntime] = useState<"browser" | "tauri">("browser");
  const [workspaceView, setWorkspaceView] = useState<"capture" | "annotate">("capture");

  useEffect(() => {
    let mounted = true;
    void listActions()
      .then((next) => {
        if (!mounted) return;
        setActions((previous) =>
          previous.length === next.length && previous.every((item, index) => item.id === next[index]?.id)
            ? previous
            : next
        );
        const nextRuntime = "__TAURI_INTERNALS__" in window ? "tauri" : "browser";
        setRuntime((previous) => (previous === nextRuntime ? previous : nextRuntime));
      })
      .catch(() => setFeedback("Could not read the action registry. Using the verified contract snapshot."));
    return () => {
      mounted = false;
    };
  }, []);

  const active = useMemo(
    () => actions.find((action) => action.id === activeId) ?? actions[0],
    [actions, activeId]
  );
  const captureCount = actions.filter((action) => action.category === "capture").length;
  const editingCount = actions.filter(
    (action) => action.category === "editor" || action.category === "overlay"
  ).length;

  function choose(actionId: string) {
    const next = actions.find((action) => action.id === actionId);
    if (!next) return;
    setActiveId(actionId);
    setFeedback(`${next.label} · ${next.description}`);
  }

  return (
    <div className="app">
      <header className="topbar">
        <div className="brand-lock">
          <OwlMark />
          <div>
            <div className="brand-name">Owl</div>
            <div className="brand-sub">Desktop Capture OS</div>
          </div>
        </div>
        <div className="topbar-center">
          <Badge tone="blue">FOUNDATION PREVIEW</Badge>
          <span className="topbar-label">Local-first workspace</span>
        </div>
        <div className="topbar-right">
          <span className={`runtime-dot ${runtime === "tauri" ? "is-live" : ""}`} />
          <span>{runtime === "tauri" ? "Tauri core connected" : "Browser preview"}</span>
          <span className="avatar" aria-label="Maya Chen">MC</span>
        </div>
      </header>

      <div className="shell">
        <aside className="sidebar" aria-label="Workspace navigation">
          <SectionLabel>Workspace</SectionLabel>
          <nav className="nav">
            <button className={`nav-item ${workspaceView === "capture" ? "is-active" : ""}`} type="button" aria-current={workspaceView === "capture" ? "page" : undefined} onClick={() => setWorkspaceView("capture")}>
              <Icon name="camera" /> Capture
            </button>
            <button className="nav-item" type="button" onClick={() => setFeedback("Capture History is planned, but this foundation slice does not record assets yet.")}>
              <Icon name="clock" /> History <span className="nav-soon">soon</span>
            </button>
            <button className={`nav-item ${workspaceView === "annotate" ? "is-active" : ""}`} type="button" aria-current={workspaceView === "annotate" ? "page" : undefined} onClick={() => setWorkspaceView("annotate")}>
              <Icon name="pencil" /> Annotate
            </button>
            <button className="nav-item" type="button" onClick={() => setFeedback("Studio is planned, but this foundation slice has no video engine yet.")}>
              <Icon name="video" /> Studio
            </button>
          </nav>
          <SectionLabel>Library</SectionLabel>
          <nav className="nav">
            <button className="nav-item" type="button" onClick={() => setFeedback("Owl Cloud is optional and not connected in this build.")}>
              <Icon name="cloud" /> Cloud <span className="nav-soon">optional</span>
            </button>
            <button className="nav-item" type="button" onClick={() => setFeedback("All settings are local. The Preferences window is planned next.")}>
              <Icon name="settings" /> Preferences
            </button>
          </nav>
          <div className="sidebar-spacer" />
          <div className="privacy-card">
            <div className="privacy-icon"><Icon name="lock" size={15} /></div>
            <div>
              <strong>Private by default</strong>
              <p>Your captures stay on this device. Cloud is always opt-in.</p>
            </div>
          </div>
          <div className="side-version">Owl v0.1.0 · Foundation</div>
        </aside>

        <main className="main">
          <div hidden={workspaceView !== "annotate"}><ImageWorkbench /></div>
          {workspaceView === "capture" && <>
          <LiveCapture />
          <section className="hero">
            <div className="hero-copy">
              <div className="eyebrow"><span className="eyebrow-dot" /> OWL / CAPTURE · POLISH · DELIVER</div>
              <h1>Capture clearly.<br /><span>Share instantly.</span></h1>
              <p className="hero-lede">
                A calm, fast desktop capture workspace. Everything starts with one gesture — then the next step is exactly where you expect it.
              </p>
              <div className="hero-actions">
                <Button variant="primary" size="lg" icon={<Icon name="crop" size={17} />} onClick={() => choose(activeId)}>
                  Preview {active.label}
                </Button>
                <Button variant="ghost" size="lg" icon={<Icon name="settings" size={16} />} onClick={() => setFeedback("Preferences window is queued for the next UI slice.")}>
                  Explore the workspace
                </Button>
              </div>
            </div>
            <div className="hero-art" aria-hidden="true">
              <div className="orb orb-a" /><div className="orb orb-b" /><div className="orb orb-c" />
              <div className="hero-window">
                <div className="window-bar"><span className="lights"><i /><i /><i /></span><span>Beacon — Analytics overview</span><span /></div>
                <div className="analytics">
                  <div className="analytics-head"><div><small>Overview</small><p>Monday, 24 November · Team workspace</p></div><span className="mini-avatar">MC</span></div>
                  <div className="stat-row"><div><small>Revenue</small><strong>$284,190</strong><Badge tone="green">+8.2% this month</Badge></div><div><small>Active users</small><strong>1,284</strong><Badge tone="green">+12.4% this month</Badge></div><div><small>Avg. session</small><strong>14m 32s</strong><Badge tone="amber">−2.8% this month</Badge></div></div>
                  <div className="chart-card"><div className="chart-title"><span>Daily active sessions</span><small>9,431 total</small></div><svg viewBox="0 0 500 104" preserveAspectRatio="none"><defs><linearGradient id="area" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stopColor="#3568f0" stopOpacity=".34" /><stop offset="1" stopColor="#3568f0" stopOpacity="0" /></linearGradient></defs><path d="M0 89 C42 92 51 73 82 68 S142 84 170 54 S220 43 245 55 S294 65 326 44 S369 18 402 33 S449 29 500 8 L500 104 L0 104Z" fill="url(#area)" /><path d="M0 89 C42 92 51 73 82 68 S142 84 170 54 S220 43 245 55 S294 65 326 44 S369 18 402 33 S449 29 500 8" fill="none" stroke="#3568f0" strokeWidth="3" /></svg></div>
                </div>
              </div>
            </div>
          </section>

          <section className="dock-section" aria-labelledby="dock-title">
            <div className="dock-heading"><div><div className="eyebrow"><span className="eyebrow-dot" /> ALL-IN-ONE</div><h2 id="dock-title">What do you want to capture?</h2></div><span className="dock-context"><span className="dot" /> Preview only · native capture engine comes next</span></div>
            <div className="capture-dock" role="group" aria-label="Capture modes">
              {DOCK.map((item) => (
                <button key={item.id} className={`dock-tool ${item.id === activeId ? "is-active" : ""}`} type="button" aria-pressed={item.id === activeId} onClick={() => choose(item.id)}>
                  <Icon name={item.icon} size={22} /><span>{item.label}</span>
                </button>
              ))}
              <span className="dock-divider" />
              <div className="dock-meta"><small>CAPTURE SIZE</small><div><span>760</span><i>×</i><span>560</span></div></div>
              <Button variant="primary" size="lg" onClick={() => choose(activeId)} icon={<Icon name={DOCK.find((item) => item.id === activeId)?.icon ?? "crop"} size={17} />}>
                {active.category === "recording" ? "Open Studio" : `Capture ${DOCK.find((item) => item.id === activeId)?.label.toLowerCase()}`}
              </Button>
            </div>
            <p className="dock-feedback" role="status" aria-live="polite"><Icon name="check" size={14} />{feedback}</p>
          </section>

          <section className="bottom-grid">
            <article className="info-card">
              <div className="card-heading"><div><SectionLabel>SHARED CONTRACT</SectionLabel><h3>One vocabulary, every surface.</h3></div><Badge tone="blue">RUST → IPC → REACT</Badge></div>
              <p>The command registry is owned by <code>owl-core</code>. Tray menus, shortcuts, automation and the renderer will all validate against the same 22 commands.</p>
              <div className="metric-row"><div><strong>{actions.length}</strong><span>registered actions</span></div><div><strong>{captureCount + 3}</strong><span>capture + recording modes</span></div><div><strong>{editingCount}</strong><span>overlay + editor actions</span></div></div>
            </article>
            <article className="settings-card">
              <div className="card-heading"><div><SectionLabel>LOCAL DEFAULTS</SectionLabel><h3>A quieter workflow.</h3></div><Icon name="settings" /></div>
              <div className="setting-row"><div><strong>Show Quick Access after capture</strong><small>Open the delivery router as soon as a capture is ready.</small></div><Switch checked={quickAccess} onChange={setQuickAccess} label="Show Quick Access after capture" /></div>
              <div className="setting-row"><div><strong>Remember the last capture mode</strong><small>Shortcuts should adapt to the way you work.</small></div><Switch checked={rememberTool} onChange={setRememberTool} label="Remember the last capture mode" /></div>
              <div className="setting-row"><div><strong>Local-only by default</strong><small>Nothing leaves this device until you explicitly upload.</small></div><Switch checked={localOnly} onChange={setLocalOnly} label="Local-only by default" /></div>
            </article>
          </section>
          <footer className="page-footer"><span><OwlMark small /> Original Owl preview · No CleanShot assets</span><span><Kbd>Ctrl</Kbd><Kbd>Alt</Kbd><Kbd>Space</Kbd> opens All-In-One <span className="footer-sep">·</span> {acceleratorKeys(active.defaultAccelerator).map((key) => <Kbd key={key}>{key}</Kbd>)}</span></footer>
          </>}
        </main>
      </div>
    </div>
  );
}
