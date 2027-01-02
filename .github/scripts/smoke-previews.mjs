// Smoke test for a built Owl: image previews, the Annotate editor, opening an
// image, reading text, the settings, the All-In-One bar and window capture. `tauri dev` does not apply the
// production CSP or the editor window's permissions as users get them, so only a
// built app shows it.
//
//   node .github/scripts/smoke-previews.mjs target/release/owl-desktop.exe
//
// For CI runners: it takes real captures and adds them to the app's history,
// replaces the clipboard, saves a PNG to Pictures/Owl, presses system-wide
// shortcuts, and changes settings before putting them back.
// It prints image sizes, payload types and CSP violations, never pixels, nor text
// read from the screen: only whether the words it put there were found.
//
// The app's WebView2 must listen on cdp.mjs's PORT. See the built-app job in ci.yml.
import { spawn, execFileSync } from "node:child_process";
import { openSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { attach, click, powershell, sleep, targets, until } from "./cdp.mjs";

if (!process.env.CI) throw new Error("this captures the screen; run it on a CI runner");
const [exe] = process.argv.slice(2);
if (!exe) throw new Error("usage: smoke-previews.mjs <path to owl-desktop.exe>");

/** Press keys as a keyboard would, so a system-wide shortcut sees them. */
const pressSystemWide = (...keys) => powershell(`
Add-Type -Namespace Owl -Name Keys -MemberDefinition '
[DllImport("user32.dll")] public static extern void keybd_event(byte key, byte scan, uint flags, System.UIntPtr extra);
'
foreach ($key in ${keys.join(",")}) { [Owl.Keys]::keybd_event($key, 0, 0, [System.UIntPtr]::Zero) }
foreach ($key in ${[...keys].reverse().join(",")}) { [Owl.Keys]::keybd_event($key, 0, 2, [System.UIntPtr]::Zero) }`);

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
  return powershell(script);
}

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
let textOverlay;
let modeOverlay;
let staged;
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
  // An editor asks for something only Owl's own window may do.
  report.editorRefused = await editor.run(`window.__TAURI_INTERNALS__.invoke("history_reset")
    .then(() => "", String)`);
  await draw(0.6, 0.8);
  await press('[aria-label="Close"]');
  report.editorAskedBeforeClosing = await until("unsaved question",
    () => editor.run(`document.querySelector('[role="dialog"]')?.getAttribute("aria-label")`), 10_000);
  await press('[role="dialog"] .annotate-danger');
  report.editorClosed = await until("the editor to close", async () => !(await editorTarget()), 15_000);
  editorLogs.push(...editor.log);

  // 6. Open an image file through the input behind "Open file…". The file's
  // bytes go to the app as a raw request, which only a built app sends for real.
  const words = await main.run(`(() => {
    const canvas = Object.assign(document.createElement("canvas"), { width: 640, height: 240 });
    const pen = canvas.getContext("2d");
    pen.fillStyle = "white";
    pen.fillRect(0, 0, 640, 240);
    pen.fillStyle = "black";
    pen.font = "bold 72px Arial";
    pen.fillText("SMOKE TEST", 90, 145);
    return canvas.toDataURL("image/png").split(",")[1];
  })()`);
  const wordsFile = join(tmpdir(), "owl-smoke-words.png");
  writeFileSync(wordsFile, Buffer.from(words, "base64"));
  await click(main, "Annotate");
  const chooser = `document.querySelector('input[aria-label="Image file"]')`;
  await until("the file chooser", () => main.run(`${chooser} !== null`));
  const { result: input } = await main.send("Runtime.evaluate", { expression: chooser });
  await main.send("DOM.setFileInputFiles", { files: [wordsFile], objectId: input.objectId });
  editor = await attach(await until("an editor on the opened image", editorTarget, 30_000));
  await until("the editor to show the opened image", () => editor.run(shown));
  report.openedImage = await settled(editor, 'img[alt="Capture being annotated"]');

  // 7. Copy text from a capture, with those words on screen in the editor.
  const setClipboard = () => powershell("Set-Clipboard -Value untouched");
  const clipboardHasWords = () => /SMOKE/i.test(powershell("Get-Clipboard -Raw"));
  const textRead = (page) => until("the text to be read", () => page.run(`(() => {
    const title = [...document.querySelectorAll('[role="status"]')]
      .map((e) => e.textContent).find((t) => /^(Text |No text)/.test(t));
    return title ? {
      title,
      found: /SMOKE/i.test(document.querySelector('[aria-label="Text found"]')?.textContent ?? ""),
      alert: [...document.querySelectorAll('[role="alert"]')].map((e) => e.textContent).join(" ")
    } : null;
  })()`), 30_000);
  setClipboard();
  await click(main, "Capture");
  await click(main, "Fullscreen");
  await click(main, "Capture fullscreen");
  await captureStatus(/^(Captured in|Capture saved|Capture failed)/);
  await click(main, "Copy text");
  report.captureText = { ...await textRead(main), copied: clipboardHasWords() };

  // 8. Capture Text: drag over the whole screen, which reads on release.
  setClipboard();
  await click(main, "Text");
  await click(main, "Capture text");
  textOverlay = await attach(await until("text overlay", async () =>
    (await targets()).find((t) => t.url.includes("#area-text")), 30_000));
  await settled(textOverlay, '[role="application"] img');
  const screen = await textOverlay.run("({ width: innerWidth, height: innerHeight })");
  const pointer = (type, x, y, buttons) =>
    textOverlay.send("Input.dispatchMouseEvent", { type, x, y, button: "left", buttons, clickCount: 1 });
  await pointer("mousePressed", 2, 2, 1);
  await pointer("mouseMoved", screen.width - 3, screen.height - 3, 1);
  await pointer("mouseReleased", screen.width - 3, screen.height - 3, 0);
  report.areaText = { ...await textRead(textOverlay), copied: clipboardHasWords() };
  await textOverlay.send("Input.dispatchKeyEvent",
    { type: "keyDown", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 })
    .catch(() => {}); // the overlay closes itself
  report.textOverlayClosed = await until("the text overlay to close",
    async () => !(await targets()).some((t) => t.url.includes("#area-text")), 15_000);
  // Copy text in the editor reads the picture as drawn: a box over the words
  // must leave nothing to read.
  setClipboard();
  await press('[aria-label="Copy text"]');
  report.editorText = { ...await textRead(editor), copied: clipboardHasWords() };
  await press('[aria-label="Filled box"]');
  await draw(0.01, 0.99);
  await until("the box over the words", () => editor.run(`document.querySelectorAll("[data-shape]").length === 1`));
  setClipboard();
  await press('[aria-label="Copy text"]');
  report.coveredText = { ...await textRead(editor), copied: clipboardHasWords() };
  // Undone, so closing asks nothing.
  await editor.send("Input.dispatchKeyEvent",
    { type: "rawKeyDown", modifiers: 2, key: "z", code: "KeyZ", windowsVirtualKeyCode: 90 });
  await until("the box to be undone", () => editor.run(`document.querySelectorAll("[data-shape]").length === 0`));
  editorLogs.push(...editor.log);
  await press('[aria-label="Close"]');
  await until("the opened image's editor to close", async () => !(await editorTarget()), 15_000);

  // 9. Record a shortcut with the Windows key, press it for real, restore.
  const historyKeys = 'button[aria-label^="Shortcut for Open capture history:"]';
  const label = (selector) => main.run(`document.querySelector(${JSON.stringify(selector)})?.textContent`);
  await click(main, "Settings");
  report.areaShortcut = await until("the shortcut list",
    () => label('button[aria-label^="Shortcut for Capture area:"]'));
  await main.run(`(() => {
    const button = document.querySelector(${JSON.stringify(historyKeys)});
    button.focus();
    button.click();
  })()`);
  await until("recording", async () => (await label(historyKeys)) === "Type shortcut…");
  // Ctrl, Alt and Win are 2, 1 and 4.
  await main.send("Input.dispatchKeyEvent",
    { type: "rawKeyDown", modifiers: 7, key: "F9", code: "F9", windowsVirtualKeyCode: 120 });
  report.shortcutRecorded = await until("the shortcut to be taken", async () => {
    const text = await label(historyKeys);
    return text?.includes("F9") ? text : null;
  });
  await sleep(1_000); // a refusal shows after the keys do
  report.shortcutAlert = await main.run(
    `[...document.querySelectorAll('[role="alert"]')].map((e) => e.textContent).join(" ")`);
  await click(main, "Capture");
  // Ctrl, Alt, left Win, F9.
  pressSystemWide(0x11, 0x12, 0x5b, 0x78);
  report.shortcutOpenedHistory = await until("History to open", () => main.run(
    `[...document.querySelectorAll("h1")].some((h) => h.textContent === "History" && h.checkVisibility())`),
  15_000).catch(() => false);
  await click(main, "Settings");
  await click(main, "Restore defaults");
  report.shortcutRestored = await until("the default shortcuts",
    async () => (await label(historyKeys)) === "Record shortcut", 15_000).catch(() => false);

  // Keys another action holds are refused, and say so.
  const alertsNow = () => main.run(
    `[...document.querySelectorAll('[role="alert"]')].map((e) => e.textContent).join(" ")`);
  await main.run(`(() => {
    const button = document.querySelector(${JSON.stringify(historyKeys)});
    button.focus();
    button.click();
  })()`);
  await until("recording again", async () => (await label(historyKeys)) === "Type shortcut…");
  // Ctrl and Shift are 2 and 8; Ctrl+Shift+4 is Capture area's.
  await main.send("Input.dispatchKeyEvent",
    { type: "rawKeyDown", modifiers: 10, key: "4", code: "Digit4", windowsVirtualKeyCode: 52 });
  report.shortcutConflict = await until("the refusal", alertsNow, 15_000).catch(() => "");
  await click(main, "Restore defaults");

  // The shortcut rows arrive a moment after Settings is opened.
  const openSettings = async () => {
    await click(main, "Settings");
    await until("the shortcut rows",
      () => main.run(`document.querySelector(${JSON.stringify(historyKeys)}) !== null`), 15_000);
  };

  // Capture Text switched off does nothing when pressed; switched on, it opens.
  const textSwitch = '[aria-label="Use shortcut for Capture text"]';
  const textSwitched = (value) => until(`the switch to be ${value}`, async () =>
    (await main.run(`document.querySelector('${textSwitch}')?.getAttribute("aria-checked")`)) === value, 15_000);
  const textOverlayOpen = async () => (await targets()).find((t) => t.url.includes("#area-text"));
  // Ctrl, Shift, T.
  const pressTextShortcut = () => pressSystemWide(0x11, 0x10, 0x54);
  await main.run(`document.querySelector('${textSwitch}').click()`);
  await textSwitched("false");
  await click(main, "Capture");
  pressTextShortcut();
  await sleep(3_000);
  report.shortcutOff = !(await textOverlayOpen());
  await openSettings();
  await main.run(`document.querySelector('${textSwitch}').click()`);
  await textSwitched("true");
  await click(main, "Capture");
  pressTextShortcut();
  textOverlay = await attach(await until("the text overlay from its shortcut", textOverlayOpen, 30_000));
  report.shortcutOn = true;
  // The overlay hears Escape only once it has drawn.
  await settled(textOverlay, '[role="application"] img');
  await textOverlay.send("Input.dispatchKeyEvent",
    { type: "keyDown", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 })
    .catch(() => {});
  await until("the text overlay to close", async () => !(await textOverlayOpen()), 15_000);

  // Resetting one shortcut brings back only its default.
  await openSettings();
  await main.run(`(() => {
    const button = document.querySelector(${JSON.stringify(historyKeys)});
    button.focus();
    button.click();
  })()`);
  await until("recording for the reset", async () => (await label(historyKeys)) === "Type shortcut…");
  await main.send("Input.dispatchKeyEvent",
    { type: "rawKeyDown", modifiers: 7, key: "F9", code: "F9", windowsVirtualKeyCode: 120 });
  await until("the new keys", async () => (await label(historyKeys))?.includes("F9"));
  await until("Reset", () => main.run(`(() => {
    const reset = document.querySelector('[aria-label="Reset Open capture history"]');
    reset?.click();
    return Boolean(reset);
  })()`));
  report.shortcutReset = await until("the default back",
    async () => (await label(historyKeys)) === "Record shortcut", 15_000).catch(() => false);

  // Text read from the All-In-One bar.
  setClipboard();
  await click(main, "Capture");
  pressSystemWide(0x11, 0x10, 0x31);
  const barOverlay = await attach(await until("All-In-One overlay", async () =>
    (await targets()).find((t) => t.url.includes("#area-all")), 30_000));
  await settled(barOverlay, '[role="application"] img');
  await barOverlay.run(`[...document.querySelectorAll('[aria-label="Capture modes"] button')]
    .find((b) => b.textContent === "Text").click()`);
  const bar = await barOverlay.run("({ width: innerWidth, height: innerHeight })");
  const barPointer = (type, x, y, buttons) =>
    barOverlay.send("Input.dispatchMouseEvent", { type, x, y, button: "left", buttons, clickCount: 1 });
  await barPointer("mousePressed", 2, 2, 1);
  await barPointer("mouseMoved", bar.width - 3, bar.height - 3, 1);
  await barPointer("mouseReleased", bar.width - 3, bar.height - 3, 0);
  // What is on the screen now is Owl itself, so look for the read, not for words.
  report.barText = await until("text to be read from the bar", () => barOverlay.run(
    `[...document.querySelectorAll('[role="status"]')].map((e) => e.textContent)
      .find((t) => /^(Text |No text)/.test(t)) ?? null`), 30_000);
  await barOverlay.send("Input.dispatchKeyEvent",
    { type: "keyDown", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 })
    .catch(() => {});
  await until("the bar's overlay to close",
    async () => !(await targets()).some((t) => t.url.includes("#area-all")), 15_000);
  await click(main, "Settings");

  // A text setting is still changed after the page is left and read again.
  const detect = '[role="switch"][aria-label="Detect links"]';
  const detects = () => main.run(`document.querySelector('${detect}')?.getAttribute("aria-checked")`);
  const toggleDetect = () => main.run(`document.querySelector('${detect}').click()`);
  const becomes = (value) => until(`Detect links to be ${value}`, async () => (await detects()) === value, 15_000)
    .catch(() => false);
  report.textLanguages = await until("the text settings", () => main.run(
    `[...document.querySelectorAll('select[aria-label="Language"] option')].map((o) => o.value).join(" ")`));
  await toggleDetect();
  await becomes("false");
  await click(main, "Capture");
  await click(main, "Settings");
  report.textSettingKept = await becomes("false");
  await toggleDetect();
  report.textSettingRestored = await becomes("true");

  // All-In-One by its real shortcut: the bar, then Fullscreen from it.
  await click(main, "Capture");
  // Ctrl, Shift, 1.
  pressSystemWide(0x11, 0x10, 0x31);
  modeOverlay = await attach(await until("All-In-One overlay", async () =>
    (await targets()).find((t) => t.url.includes("#area-all")), 30_000));
  await settled(modeOverlay, '[role="application"] img');
  const display = await modeOverlay.run(`(() => {
    const image = document.querySelector('[role="application"] img');
    return image.naturalWidth + " × " + image.naturalHeight;
  })()`);
  report.modeBar = await modeOverlay.run(`[...document.querySelectorAll('[aria-label="Capture modes"] button')]
    .map((b) => b.textContent + (b.disabled ? " (off)" : "")).join(", ")`);
  await modeOverlay.run(`[...document.querySelectorAll('[aria-label="Capture modes"] button')]
    .find((b) => b.textContent === "Fullscreen").click()`).catch(() => {}); // the overlay closes
  report.modeBarCapture = await captureStatus(/^(Captured the selected area|Capture failed)/);
  report.modeBarSize = await until("the capture's size", () => main.run(
    `document.body.innerText.includes(${JSON.stringify("Saved locally · " + display)})`), 15_000)
    .catch(() => false);

  // A covered window of this script's own, picked by its real shortcut.
  staged = spawn("powershell", ["-NoProfile", "-STA", "-EncodedCommand", Buffer.from(`
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
foreach ($box in @(@('Owl smoke window', 'Red', 150), @('Owl smoke cover', 'Blue', 300))) {
  $form = New-Object Windows.Forms.Form
  $form.Text = $box[0]; $form.BackColor = [Drawing.Color]::FromName($box[1]); $form.TopMost = $true
  $form.StartPosition = 'Manual'; $form.Location = "$($box[2]),$($box[2])"; $form.Size = '480,340'
  $form.Show(); $form.Activate()
}
[Windows.Forms.Application]::Run()`, "utf16le").toString("base64")], { stdio: "ignore" });
  await sleep(5_000);
  const latest = 'document.querySelector(\'img[alt="Latest desktop capture"]\')';
  const before = await main.run(`${latest}?.src ?? ""`);
  // Ctrl, Shift, 2.
  pressSystemWide(0x11, 0x10, 0x32);
  const picker = await attach(await until("window picker", async () =>
    (await targets()).find((t) => t.url.includes("#area-window")), 30_000));
  await settled(picker, '[role="application"] img');
  await until("the picker's hint", () => picker.run('document.body.innerText.includes("Tab to cycle")'), 20_000);
  // Only whether the badge names our window is kept, never another title.
  report.windowFound = await until("our window to be offered", async () => {
    await picker.send("Input.dispatchKeyEvent", { type: "keyDown", key: "Tab", code: "Tab", windowsVirtualKeyCode: 9 });
    await sleep(250);
    return picker.run(`document.querySelector('[data-testid="window-badge"]')?.textContent.startsWith("Owl smoke window")`);
  }, 30_000).catch(() => false);
  if (report.windowFound) {
    await picker.send("Input.dispatchKeyEvent", { type: "keyDown", key: "Enter", code: "Enter", windowsVirtualKeyCode: 13 })
      .catch(() => {}); // the overlay closes itself
    // Its own colour where the other window lies over it, and out to the edges.
    report.windowPixels = await until("the window's picture", () => main.run(`(() => {
      const image = ${latest};
      if (!image?.complete || !image.naturalWidth || image.src === ${JSON.stringify(before)}) return null;
      const canvas = Object.assign(document.createElement("canvas"), { width: image.naturalWidth, height: image.naturalHeight });
      const pen = canvas.getContext("2d");
      pen.drawImage(image, 0, 0);
      const red = (x, y) => [...pen.getImageData(x, y, 1, 1).data].slice(0, 3).join() === "255,0,0";
      const { width, height } = canvas;
      return [[width * 0.75, height * 0.75], [0, height / 2], [width - 1, height / 2], [width / 2, height - 1]]
        .map(([x, y]) => red(Math.floor(x), Math.floor(y))).join();
    })()`), 30_000);
  }
  staged.kill();

  // 10. Delete the capture while an editor is on it, fit the narrowest window,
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
    text: document.body?.innerText.slice(0, 200),
    alerts: [...document.querySelectorAll('[role="alert"]')].map((e) => e.textContent.slice(0, 200))
  })`).catch((failure) => failure.message);
} finally {
  report.cspViolations ??= main ? await main.run("window.__violations").catch(() => null) : null;
  report.console = [...new Set([...(main?.log ?? []), ...(overlay?.log ?? []), ...(textOverlay?.log ?? []),
    ...(modeOverlay?.log ?? []),
    ...editorLogs, ...(editor?.log ?? [])])]
    .map((text) => text.slice(0, 200));
  report.appExitCode = child.exitCode;
  staged?.kill();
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
if (!(report.openedImage?.width === 640 && report.openedImage.height === 240)) failed.push("openedImage");
for (const name of ["captureText", "areaText"]) {
  const read = report[name];
  if (read?.title !== "Text copied to clipboard" || !read.found || !read.copied) failed.push(name);
}
if (!report.textOverlayClosed) failed.push("textOverlayClosed");
if (report.areaShortcut !== "Ctrl + Shift + 4") failed.push("areaShortcut");
if (report.editorText?.title !== "Text copied to clipboard" || !report.editorText.found || !report.editorText.copied) {
  failed.push("editorText");
}
if (report.coveredText?.title !== "No text found" || report.coveredText.copied) failed.push("coveredText");
if (!report.textLanguages?.startsWith("auto ")) failed.push("textLanguages");
if (!report.textSettingKept || !report.textSettingRestored) failed.push("textSetting");
if (report.modeBar !== "Area, Fullscreen, Window, Scrolling (off), Timer (off), Text, Record (off)") {
  failed.push("modeBar");
}
if (!report.modeBarCapture?.startsWith("Captured the selected area") || !report.modeBarSize) failed.push("modeBarCapture");
if (!report.windowFound || report.windowPixels !== "true,true,true,true") failed.push("windowCapture");
if (report.shortcutRecorded !== "Ctrl + Alt + Win + F9" || report.shortcutAlert !== "") failed.push("shortcutRecorded");
if (!report.shortcutOpenedHistory) failed.push("shortcutOpenedHistory");
if (!report.shortcutRestored) failed.push("shortcutRestored");
if (!report.shortcutConflict) failed.push("shortcutConflict");
if (!report.shortcutOff || !report.shortcutOn) failed.push("shortcutSwitch");
if (!report.shortcutReset) failed.push("shortcutReset");
if (report.barText !== "Text copied to clipboard") failed.push("barText");
if (!/not allowed|not found/i.test(report.editorRefused ?? "")) failed.push("editorRefused");
if (report.mainWindowClosed !== "True False" || !report.stayedForEditor) failed.push("mainWindowClosed");
if (!report.endedWithLastEditor) failed.push("endedWithLastEditor");
if (report.error) failed.push("error");

console.log(JSON.stringify(report, null, 2));
if (failed.length) {
  console.log(readFileSync(stderrFile, "utf8"));
  console.error(`FAILED: ${failed.join(", ")}`);
} else {
  console.log("All previews loaded; the editor, text reading, settings, All-In-One and window capture work.");
}
// Open debugger sockets would keep Node alive.
process.exit(failed.length ? 1 : 0);
