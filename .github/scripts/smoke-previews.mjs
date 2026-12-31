// Smoke test for image previews and the Annotate editor in a built Owl:
// `tauri dev` does not apply the production CSP or the editor window's
// permissions as users get them, so only a built app shows it.
//
//   node .github/scripts/smoke-previews.mjs target/release/owl-desktop.exe
//
// For CI runners: it takes real captures and adds them to the app's history,
// replaces the clipboard and saves a PNG to Pictures/Owl.
// It prints image sizes, payload types and CSP violations, never pixels.
//
// The app's WebView2 must listen on PORT. See the built-app job in ci.yml.
import { spawn, execFileSync } from "node:child_process";
import { openSync, readFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const PORT = 9333;

if (!process.env.CI) throw new Error("this captures the screen; run it on a CI runner");
const [exe] = process.argv.slice(2);
if (!exe) throw new Error("usage: smoke-previews.mjs <path to owl-desktop.exe>");

const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

/** Press the X of the window with this title: "<found> <still visible>". */
function closeWindow(title) {
  const script = `
Add-Type -Namespace Owl -Name Win -MemberDefinition '
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern System.IntPtr FindWindow(string c, string t);
[DllImport("user32.dll")] public static extern bool PostMessage(System.IntPtr h, uint m, System.IntPtr w, System.IntPtr l);
[DllImport("user32.dll")] public static extern bool IsWindowVisible(System.IntPtr h);
'
$window = [Owl.Win]::FindWindow([NullString]::Value, "${title}")
[void][Owl.Win]::PostMessage($window, 0x10, [System.IntPtr]::Zero, [System.IntPtr]::Zero)
Start-Sleep -Seconds 2
"$($window -ne [System.IntPtr]::Zero) $([Owl.Win]::IsWindowVisible($window))"`;
  const encoded = Buffer.from(script, "utf16le").toString("base64");
  return execFileSync("powershell", ["-NoProfile", "-NonInteractive", "-EncodedCommand", encoded], {
    encoding: "utf8", stdio: ["ignore", "pipe", "ignore"]
  }).trim();
}

async function until(what, probe, timeout = 60_000) {
  const end = Date.now() + timeout;
  while (Date.now() < end) {
    const value = await probe().catch(() => null);
    if (value) return value;
    await sleep(250);
  }
  throw new Error(`timed out waiting for ${what}`);
}

const targets = async () => {
  const response = await fetch(`http://127.0.0.1:${PORT}/json/list`, { signal: AbortSignal.timeout(5_000) });
  return (await response.json()).filter((target) => target.type === "page");
};

/** A DevTools protocol session with one page. */
async function attach(target) {
  const socket = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((done, fail) => {
    socket.onopen = done;
    socket.onerror = () => fail(new Error("debugger socket failed"));
  });
  let id = 0;
  const pending = new Map();
  const log = [];
  socket.onmessage = ({ data }) => {
    const message = JSON.parse(data);
    if (message.id) {
      pending.get(message.id)?.(message);
      pending.delete(message.id);
      return;
    }
    let text = "";
    if (message.method === "Log.entryAdded") text = message.params.entry.text;
    if (message.method === "Runtime.consoleAPICalled") {
      text = message.params.args.map((arg) => arg.value ?? arg.description ?? "").join(" ");
    }
    if (/IPC custom protocol failed|Content Security Policy/i.test(text)) log.push(text);
    if (message.method === "Runtime.exceptionThrown") {
      const details = message.params.exceptionDetails;
      log.push(`uncaught: ${details.exception?.description ?? details.text}`);
    }
  };
  const send = (method, params = {}) => new Promise((done, fail) => {
    const mine = ++id;
    pending.set(mine, (reply) => (reply.error ? fail(new Error(reply.error.message)) : done(reply.result)));
    socket.send(JSON.stringify({ id: mine, method, params }));
    setTimeout(() => fail(new Error(`${method} timed out`)), 60_000).unref();
  });
  const run = async (expression) => {
    const { result, exceptionDetails } = await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
    if (exceptionDetails) throw new Error(exceptionDetails.exception?.description ?? exceptionDetails.text);
    return result.value;
  };
  await send("Runtime.enable");
  await send("Log.enable");
  return { send, run, log };
}

const click = (page, label) => until(`button ${label}`, () => page.run(`(() => {
  const button = [...document.querySelectorAll("button")].find(
    (b) => b.textContent.trim() === ${JSON.stringify(label)} && b.checkVisibility() && !b.disabled);
  button?.click();
  return Boolean(button);
})()`));

/** The decoded size of an image once it has finished loading; 0 × 0 if broken. */
const settled = (page, selector) => until(`image ${selector}`, () => page.run(`(() => {
  const image = document.querySelector(${JSON.stringify(selector)});
  return image?.complete ? { width: image.naturalWidth, height: image.naturalHeight } : null;
})()`), 20_000).catch(() => null);

const stderrFile = join(tmpdir(), "owl-smoke-stderr.log");
const child = spawn(resolve(exe), [], { stdio: ["ignore", "ignore", openSync(stderrFile, "w")] });
const report = {};
let main;
let overlay;
let editor;
const editorLogs = [];
try {
  main = await attach(await until("main window", async () =>
    (await targets()).find((t) => t.url.includes("tauri.localhost") && !t.url.includes("#area")), 90_000));
  // The debugger lists the app's address while the page is still about:blank, and
  // reloading then would cancel the app's own load. Wait until it has rendered.
  const rendered = 'location.hostname === "tauri.localhost" && document.querySelector("nav button") !== null';
  await until("the app to render", () => main.run(rendered));
  // Reload so violations are recorded from the first script on.
  await main.send("Page.enable");
  await main.send("Page.addScriptToEvaluateOnNewDocument", { source: `
    window.__violations = [];
    document.addEventListener("securitypolicyviolation",
      (e) => window.__violations.push(e.effectiveDirective + " " + e.blockedURI));` });
  await main.send("Page.reload");
  await until("reload", () => main.run(`Array.isArray(window.__violations) && ${rendered}`));

  const captureStatus = (pattern) => until("capture result", async () => {
    const text = await main.run(
      `[...document.querySelectorAll('p[aria-live="polite"]')].find((p) => p.checkVisibility())?.textContent`);
    return pattern.test(text) ? text : null;
  });

  // 1. Capture screen preview.
  await click(main, "Capture fullscreen");
  report.captureMessage = await captureStatus(/^(Captured|Capture saved|Capture failed)/);
  report.capturePreview = report.captureMessage.startsWith("Captured")
    ? await settled(main, 'img[alt="Latest desktop capture"]')
    : null;

  // 2. What the page receives for a raw response.
  report.thumbnailPayload = await main.run(`(async () => {
    const invoke = window.__TAURI_INTERNALS__.invoke;
    const [entry] = await invoke("history_list");
    return Object.prototype.toString.call(await invoke("history_thumbnail", { assetId: entry.assetId }));
  })()`);

  // 3. History thumbnail and preview.
  await click(main, "History");
  report.historyThumbnail = await settled(main, 'ul[aria-label="Captures"] img');
  await main.run(`document.querySelector('ul[aria-label="Captures"] button').click()`);
  report.historyPreview = await settled(main, 'img[alt="Selected capture"]');

  // 4. Area-selection overlay, then a drag across it.
  await click(main, "Capture");
  await click(main, "Area");
  await click(main, "Capture area");
  overlay = await attach(await until("area overlay", async () =>
    (await targets()).find((t) => t.url.includes("#area")), 30_000));
  report.overlayBackdrop = await settled(overlay, '[role="application"] img');
  if (report.overlayBackdrop?.width) {
    const mouse = (type, x, y, buttons) =>
      overlay.send("Input.dispatchMouseEvent", { type, x, y, button: "left", buttons, clickCount: 1 });
    await mouse("mousePressed", 200, 200, 1);
    await mouse("mouseMoved", 500, 400, 1);
    await mouse("mouseReleased", 500, 400, 0);
    // The area stays to be adjusted until Enter confirms it.
    await until("the area to be offered",
      () => overlay.run(`document.body.innerText.includes("Press Enter to capture")`), 10_000);
    await overlay.send("Input.dispatchKeyEvent",
      { type: "keyDown", key: "Enter", code: "Enter", windowsVirtualKeyCode: 13 })
      .catch(() => {}); // the overlay closes itself
    report.areaMessage = await captureStatus(/^(Captured the selected|Capture saved|Capture failed)/);
    report.areaPreview = await settled(main, 'img[alt="Latest desktop capture"]');
  }

  // 5. The Annotate window: open it on that capture, draw, copy, save, close.
  // The sidebar has its own "Annotate", so look inside the capture screen.
  await until("Annotate button", () => main.run(`(() => {
    const button = [...document.querySelectorAll('section[aria-label="Fullscreen capture"] button')]
      .find((b) => b.textContent.trim() === "Annotate" && b.checkVisibility());
    button?.click();
    return Boolean(button);
  })()`));
  const editorTarget = async () => (await targets()).find((t) => t.url.includes("#annotate="));
  const first = await until("editor window", editorTarget, 30_000);
  const outputHash = first.url.split("#annotate=")[1];
  editor = await attach(first);
  const surface = '[data-testid="annotate-surface"]';
  const shown = `document.querySelector('${surface}') !== null`;
  await until("the editor to show the capture", () => editor.run(shown));
  await editor.send("Page.enable");
  await editor.send("Page.addScriptToEvaluateOnNewDocument", { source: `
    window.__violations = [];
    document.addEventListener("securitypolicyviolation",
      (e) => window.__violations.push(e.effectiveDirective + " " + e.blockedURI));` });
  await editor.send("Page.reload");
  await until("editor reload", () => editor.run(`Array.isArray(window.__violations) && ${shown}`));
  report.editorCapture = await settled(editor, 'img[alt="Capture being annotated"]');
  report.editorBrokenIcons = await until("editor icons", () => editor.run(`(() => {
    const icons = [...document.querySelectorAll(".annotate button img")];
    return icons.every((i) => i.complete) ? { count: icons.filter((i) => i.naturalWidth === 0).length } : null;
  })()`));

  const box = (selector) => editor.run(`(() => {
    const { x, y, width, height } = document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect();
    return { x, y, width, height };
  })()`);
  const mouse = (type, { x, y }) => editor.send("Input.dispatchMouseEvent",
    { type, x, y, button: "left", buttons: type === "mouseReleased" ? 0 : 1, clickCount: 1 });
  const drag = async (from, to) => {
    await mouse("mousePressed", from);
    await mouse("mouseMoved", to);
    await mouse("mouseReleased", to);
  };
  const press = async (selector) => {
    await until(selector, () => editor.run(`document.querySelector(${JSON.stringify(selector)}) !== null`));
    const b = await box(selector);
    const centre = { x: b.x + b.width / 2, y: b.y + b.height / 2 };
    await mouse("mousePressed", centre);
    await mouse("mouseReleased", centre).catch(() => {}); // Revert closes the window
  };
  const draw = async (from, to) => {
    const b = await box(surface);
    await drag(
      { x: b.x + b.width * from, y: b.y + b.height * from },
      { x: b.x + b.width * to, y: b.y + b.height * to });
  };
  const editorStatus = (pattern) => until("editor status", async () => {
    const text = await editor.run(`document.querySelector(".annotate-status").textContent`);
    return pattern.test(text) ? text : null;
  });

  await draw(0.2, 0.4);
  report.editorShapes = await until("a drawn shape",
    () => editor.run(`document.querySelectorAll("[data-shape]").length`));
  // A curved arrow with a shadow goes through the same copy and save as any shape.
  await press('[aria-label="Style"]');
  await press('[aria-label="Curved arrow"]');
  await press('[aria-label="Draw shadow"]');
  await press('[aria-label="Style"]');
  report.editorStyled = await editor.run(`(() => {
    const shape = document.querySelector("[data-shape]");
    return Boolean(shape.closest("g[filter]")) && shape.getAttribute("d").includes("Q");
  })()`);
  await press('[aria-label="Layers"]');
  report.editorLayers = await until("layer icons", () => editor.run(`(() => {
    const icons = [...document.querySelectorAll(".annotate-layers img")];
    return icons.length && icons.every((i) => i.complete) ? {
      rows: document.querySelectorAll(".annotate-layers li").length,
      brokenIcons: icons.filter((i) => i.naturalWidth === 0).length
    } : null;
  })()`));
  await press('[aria-label="Copy"]');
  report.editorCopy = await editorStatus(/^(Copied|Copy failed)/);
  await press(".annotate-toolbar .annotate-primary");
  await press('[role="dialog"] [type="submit"]');
  report.editorSave = await until("save result", () => editor.run(`(
    document.querySelector('[role="dialog"] [role="alert"]')?.textContent
    ?? [document.querySelector(".annotate-status").textContent].find((t) => t.startsWith("Saved")))`));
  if (report.editorSave.startsWith("Saved to ")) {
    const file = readFileSync(report.editorSave.slice("Saved to ".length));
    report.savedImage = { width: file.readUInt32BE(16), height: file.readUInt32BE(20) };
  }

  await press('[aria-label="Maximize"]');
  report.editorMaximized = await until("maximize",
    () => editor.run(`window.__TAURI_INTERNALS__.invoke("plugin:window|is_maximized")`), 10_000).catch(() => false);
  report.editorViolations = await editor.run("window.__violations");
  await draw(0.6, 0.8);
  await press('[aria-label="Close"]');
  report.editorAskedBeforeClosing = await until("unsaved question",
    () => editor.run(`document.querySelector('[role="dialog"]')?.getAttribute("aria-label")`), 10_000);
  await press('[role="dialog"] .annotate-danger');
  report.editorClosed = await until("the editor to close", async () => !(await editorTarget()), 15_000);
  editorLogs.push(...editor.log);

  // 6. Delete the capture while an editor is on it, fit the narrowest window,
  // then close Owl's window: Owl must end with the last editor, not before.
  report.cspViolations = await main.run("window.__violations");
  // Asked twice at once, one editor opens and neither request fails.
  report.openedTwice = await main.run(`(() => {
    const open = () => window.__TAURI_INTERNALS__.invoke("open_editor", { outputHash: ${JSON.stringify(outputHash)} });
    return Promise.all([open(), open()]).then(() => "ok", String);
  })()`);
  const second = await until("second editor", editorTarget, 30_000);
  editor = await attach(second);
  await until("the second editor to show the capture", () => editor.run(shown));
  await draw(0.2, 0.4);
  report.captureDeleted = await main.run(`(async () => {
    const invoke = window.__TAURI_INTERNALS__.invoke;
    const outputHash = ${JSON.stringify(outputHash)};
    for (const entry of await invoke("history_list")) {
      if (entry.outputHash === outputHash) await invoke("history_delete", { assetId: entry.assetId });
    }
    return invoke("read_capture_png", { outputHash }).then(() => false, () => true);
  })()`);
  await press('[aria-label="Copy"]');
  report.copyAfterDelete = await editorStatus(/^(Copied|Copy failed)/);

  await editor.send("Emulation.setDeviceMetricsOverride", { width: 960, height: 600, deviceScaleFactor: 1, mobile: false });
  await press('[aria-label="Style"]');
  report.stylePanel = await until("Style panel", () => editor.run(`(() => {
    const panel = document.querySelector(".annotate-style-popover");
    return panel ? { right: panel.getBoundingClientRect().right, room: innerWidth } : null;
  })()`));
  await editor.send("Emulation.clearDeviceMetricsOverride");

  report.mainWindowClosed = closeWindow("Owl");
  report.stayedForEditor = child.exitCode === null && Boolean(await editorTarget());
  await press('[aria-label="Close"]');
  await press('[role="dialog"] .annotate-danger');
  report.endedWithLastEditor = await until("Owl to end", async () => child.exitCode !== null, 20_000).catch(() => false);
} catch (error) {
  report.error = error.message;
  // What the page showed, so a failure can be diagnosed from the log.
  report.page = await main?.run(`({
    url: location.href,
    readyState: document.readyState,
    buttons: [...document.querySelectorAll("button")].map((b) =>
      b.textContent.trim() + (b.disabled ? " (disabled)" : "") + (b.checkVisibility() ? "" : " (hidden)")),
    text: document.body?.innerText.slice(0, 200)
  })`).catch((failure) => failure.message);
} finally {
  report.cspViolations ??= main ? await main.run("window.__violations").catch(() => null) : null;
  report.console = [...new Set([...(main?.log ?? []), ...(overlay?.log ?? []), ...editorLogs, ...(editor?.log ?? [])])]
    .map((text) => text.slice(0, 200));
  report.appExitCode = child.exitCode;
  try {
    execFileSync("taskkill", ["/pid", String(child.pid), "/t", "/f"], { stdio: "ignore" });
  } catch {
    // Already gone.
  }
}

const images = ["capturePreview", "historyThumbnail", "historyPreview", "overlayBackdrop", "areaPreview"];
const failed = images.filter((name) => !(report[name]?.width > 0));
if (report.thumbnailPayload !== "[object ArrayBuffer]") failed.push("thumbnailPayload");
if (report.cspViolations?.length !== 0) failed.push("cspViolations");
if (!(report.editorCapture?.width > 0)) failed.push("editorCapture");
if (report.editorBrokenIcons?.count !== 0) failed.push("editorBrokenIcons");
if (report.editorViolations?.length !== 0) failed.push("editorViolations");
if (!report.editorStyled) failed.push("editorStyled");
// The arrow and the screenshot under it.
if (report.editorLayers?.rows !== 2 || report.editorLayers.brokenIcons !== 0) failed.push("editorLayers");
if (report.editorCopy !== "Copied to the clipboard.") failed.push("editorCopy");
if (!(report.savedImage?.width > 0 && report.savedImage.width === report.editorCapture?.width)) failed.push("editorSave");
if (!report.editorMaximized) failed.push("editorMaximized");
if (report.editorAskedBeforeClosing !== "Keep your changes?" || !report.editorClosed) failed.push("editorClose");
if (report.openedTwice !== "ok") failed.push("openedTwice");
if (!report.captureDeleted || report.copyAfterDelete !== "Copied to the clipboard.") failed.push("copyAfterDelete");
if (!(report.stylePanel?.right <= report.stylePanel?.room)) failed.push("stylePanel");
if (report.mainWindowClosed !== "True False" || !report.stayedForEditor) failed.push("mainWindowClosed");
if (!report.endedWithLastEditor) failed.push("endedWithLastEditor");
if (report.error) failed.push("error");

console.log(JSON.stringify(report, null, 2));
if (failed.length) {
  console.log(readFileSync(stderrFile, "utf8"));
  console.error(`FAILED: ${failed.join(", ")}`);
} else {
  console.log("All previews loaded and the editor works.");
}
// Open debugger sockets would keep Node alive.
process.exit(failed.length ? 1 : 0);
