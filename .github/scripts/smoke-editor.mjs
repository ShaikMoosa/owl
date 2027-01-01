// Built-app check of the editor (SMO-381 to 386, 391, 450, and autosave):
// opening PNG, JPEG and WebP by choosing, dropping and pasting; how the editor
// looks, with its pencil, text, spotlight and ready-made styles; keeping the
// editor when a capture is already up; drawing at 150 % scaling; the saved
// palette after a restart; work kept through a forced end; and a project opened
// again from its file, also when its stored original is damaged. It also times
// the editor with a hundred layers.
//
//   node .github/scripts/smoke-editor.mjs target/release/owl-desktop.exe [--update]
//
// --update rewrites the reference pictures in smoke-editor/. It ends the Owl it
// starts by force, adds images to that build's history and deletes the files it
// saves. Outside CI it needs OWL_SMOKE_LOCAL=1 and a build with an identifier
// of its own, so nobody's history or unsaved work is touched:
//
//   npm run tauri -- build --no-bundle --config '{"identifier":"sh.owl.desktop.smoke"}'
//
// The app's WebView2 must listen on cdp.mjs's PORT. See the built-app job in ci.yml.
import { execFileSync, spawn } from "node:child_process";
import { existsSync, mkdirSync, openSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { PORT, attach, click, sleep, targets, until } from "./cdp.mjs";

if (!process.env.CI && !process.env.OWL_SMOKE_LOCAL) throw new Error("see the top of this file before running it here");
const [exe, flag] = process.argv.slice(2);
if (!exe) throw new Error("usage: smoke-editor.mjs <path to owl-desktop.exe> [--update]");
const update = flag === "--update";
const references = fileURLToPath(new URL("./smoke-editor/", import.meta.url));
const output = join(process.env.RUNNER_TEMP ?? tmpdir(), "owl-smoke-editor");
mkdirSync(references, { recursive: true });
mkdirSync(output, { recursive: true });

const report = { screens: {} };
const saved = [];
let child;
let main;

function start(args = []) {
  return spawn(resolve(exe), args, {
    stdio: ["ignore", "ignore", openSync(join(output, "stderr.log"), "a")],
    env: { ...process.env, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${PORT}` }
  });
}

/** End the app and its WebView2 processes the way a crash would. */
async function end() {
  try {
    execFileSync("taskkill", ["/F", "/T", "/PID", String(child.pid)], { stdio: "ignore" });
  } catch {
    // it had ended already
  }
  await until("the app to be gone", async () => {
    try {
      await targets();
      return false;
    } catch {
      return true;
    }
  });
  await sleep(2_000);
}

const target = (part) => async () => (await targets()).find((t) => t.url.includes(part));
const editorTarget = target("#annotate=");

/** End the app after its browser has closed as on a quit, writing what it holds. */
async function quit() {
  const { webSocketDebuggerUrl } = await (await fetch(`http://127.0.0.1:${PORT}/json/version`)).json();
  const socket = new WebSocket(webSocketDebuggerUrl);
  await new Promise((done, fail) => {
    socket.onopen = done;
    socket.onerror = () => fail(new Error("debugger socket failed"));
  });
  socket.send(JSON.stringify({ id: 1, method: "Browser.close" }));
  await sleep(3_000);
  await end();
}

async function startAtMain() {
  child = start();
  main = await attach(await until("main window", async () =>
    (await targets()).find((t) => t.url.includes("tauri.localhost") && !t.url.includes("#")), 90_000));
  await until("the app to render", () => main.run('document.querySelector("nav button") !== null'));
  await click(main, "Annotate");
  await until("the open screen", () => main.run('document.querySelector(\'input[aria-label="Image file"]\') !== null'));
}

/** Made in the page, of flat colour only, so it is the same on every machine. */
const picture = (type) => `new Promise((done) => {
  const canvas = Object.assign(document.createElement("canvas"), { width: 800, height: 500 });
  const pen = canvas.getContext("2d");
  const fill = (colour, ...box) => { pen.fillStyle = colour; pen.fillRect(...box); };
  fill("#ffffff", 0, 0, 800, 500);
  fill("#0b1330", 0, 0, 800, 60);
  for (let i = 0; i < 6; i++) fill(i % 2 ? "#4ac6ff" : "#ffb199", 40 + i * 125, 100, 100, 70);
  for (let i = 0; i < 8; i++) fill("#1d2433", 40, 220 + i * 30, 300 + ((i * 97) % 400), 12);
  canvas.toBlob(done, ${JSON.stringify(type)}, 0.95);
})`;

/** Give the open screen a file by choosing, dropping or pasting it. */
async function open(how, type, name) {
  if (how === "choose") {
    const base64 = await main.run(`${picture(type)}.then((blob) => new Promise((done) => {
      const reader = new FileReader();
      reader.onload = () => done(reader.result.split(",")[1]);
      reader.readAsDataURL(blob);
    }))`);
    const file = join(output, name);
    writeFileSync(file, Buffer.from(base64, "base64"));
    const { result } = await main.send("Runtime.evaluate",
      { expression: 'document.querySelector(\'input[aria-label="Image file"]\')' });
    await main.send("DOM.setFileInputFiles", { files: [file], objectId: result.objectId });
  } else {
    await main.run(`${picture(type)}.then((blob) => {
      const data = new DataTransfer();
      data.items.add(new File([blob], ${JSON.stringify(name)}, { type: blob.type }));
      ${how === "drop"
        ? `document.querySelector('section[aria-label="Open an image"]').dispatchEvent(
             new DragEvent("drop", { dataTransfer: data, bubbles: true, cancelable: true }));`
        : `window.dispatchEvent(new ClipboardEvent("paste", { clipboardData: data }));`}
    })`);
  }
  return editorWindow();
}

const SURFACE = '[data-testid="annotate-surface"]';

/** The editor that is open, laid out at a fixed size, with what drives it. */
async function editorWindow(scale = 1) {
  const page = await attach(await until("an editor window", editorTarget, 30_000));
  await page.send("Emulation.setDeviceMetricsOverride",
    { width: 1240, height: 780, deviceScaleFactor: scale, mobile: false });
  await until("the editor to show its picture", () => page.run(
    `document.querySelector('img[alt="Capture being annotated"]')?.complete === true`));
  await sleep(500);
  const box = (selector) => page.run(`(() => {
    const { x, y, width, height } = document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect();
    return { x, y, width, height };
  })()`);
  const mouse = (type, { x, y }) => page.send("Input.dispatchMouseEvent",
    { type, x, y, button: "left", buttons: type === "mouseReleased" ? 0 : 1, clickCount: 1 });
  const press = async (selector) => {
    await until(selector, () => page.run(`document.querySelector(${JSON.stringify(selector)}) !== null`));
    const b = await box(selector);
    const centre = { x: b.x + b.width / 2, y: b.y + b.height / 2 };
    await mouse("mousePressed", centre);
    await mouse("mouseReleased", centre).catch(() => {}); // some presses close the window
  };
  const tool = (name) => press(`.annotate-toolbar [aria-label="${name}"]`);
  /** Drag across the surface; the corners are fractions of it. */
  const draw = async (left, top, right = left, bottom = top) => {
    const b = await box(SURFACE);
    const from = { x: b.x + b.width * left, y: b.y + b.height * top };
    const to = { x: b.x + b.width * right, y: b.y + b.height * bottom };
    await mouse("mousePressed", from);
    await mouse("mouseMoved", to);
    await mouse("mouseReleased", to);
    await sleep(150);
  };
  /** One stroke through several points, each a pair of fractions of the surface. */
  const stroke = async (points) => {
    const b = await box(SURFACE);
    const at = points.map(([x, y]) => ({ x: b.x + b.width * x, y: b.y + b.height * y }));
    await mouse("mousePressed", at[0]);
    for (const point of at.slice(1)) await mouse("mouseMoved", point);
    await mouse("mouseReleased", at.at(-1));
    await sleep(150);
  };
  const key = (name, code, virtual) => page.send("Input.dispatchKeyEvent",
    { type: "keyDown", key: name, code, windowsVirtualKeyCode: virtual });
  const escape = () => key("Escape", "Escape", 27);
  const shapes = () => page.run(`document.querySelectorAll("[data-shape]").length`);
  const gone = () => until("the editor to close", async () => !(await editorTarget()), 15_000);
  /** Close it, giving up whatever is unsaved. */
  const close = async () => {
    await press('[aria-label="Close"]');
    const asked = await until("the editor to close or ask", async () => !(await editorTarget())
      || page.run(`document.querySelector('[role="dialog"] .annotate-danger') !== null`), 10_000);
    if (asked && await editorTarget()) await press('[role="dialog"] .annotate-danger');
    await gone();
  };
  /** Save as `format` and give back the file's bytes. */
  const save = async (format) => {
    await press(".annotate-toolbar .annotate-primary");
    await until("the save dialog", () => page.run(`document.querySelector('[role="dialog"]') !== null`));
    await page.run(`(() => {
      const select = [...document.querySelectorAll('[role="dialog"] select')]
        .find((s) => [...s.options].some((o) => o.value === "owl" && /project/i.test(o.textContent)));
      Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, "value").set.call(select, ${JSON.stringify(format)});
      select.dispatchEvent(new Event("change", { bubbles: true }));
    })()`);
    await press('[role="dialog"] [type="submit"]');
    // The status may still name the file saved before this one.
    const said = await until("the save result", () => page.run(`(
      document.querySelector('[role="dialog"] [role="alert"]')?.textContent
      ?? [document.querySelector(".annotate-status").textContent].find((t) =>
        t.startsWith("Saved") && t.includes(".${format}")))`));
    if (!said.startsWith("Saved to ")) throw new Error(said);
    const path = said.slice("Saved to ".length).replace(/\. The project has not been saved\.$/, "");
    saved.push(path);
    return { path, bytes: readFileSync(path) };
  };
  return { page, box, press, tool, draw, stroke, key, escape, shapes, close, save, gone };
}

const size = (page) => page.run(`(() => {
  const image = document.querySelector('img[alt="Capture being annotated"]');
  return image.naturalWidth + " x " + image.naturalHeight;
})()`);

/** Compare the editor with its reference at a quarter of the size, where the
 * difference between two machines' smoothing of edges mostly averages out. */
async function screen(editor, name) {
  await sleep(600);
  const { data } = await editor.page.send("Page.captureScreenshot", { format: "png" });
  writeFileSync(join(output, `${name}.png`), Buffer.from(data, "base64"));
  const reference = join(references, `${name}.png`);
  const small = (base64) => `(async () => {
    const image = new Image();
    image.src = "data:image/png;base64,${base64}";
    await image.decode();
    const canvas = Object.assign(document.createElement("canvas"), { width: 310, height: 195 });
    const pen = canvas.getContext("2d");
    pen.imageSmoothingQuality = "high";
    pen.drawImage(image, 0, 0, 310, 195);
    return canvas;
  })()`;
  if (update) {
    const made = await editor.page.run(`${small(data)}.then((c) => c.toDataURL("image/png").split(",")[1])`);
    writeFileSync(reference, Buffer.from(made, "base64"));
    report.screens[name] = "written";
    return;
  }
  if (!existsSync(reference)) throw new Error(`no reference picture for ${name}`);
  const differing = await editor.page.run(`(async () => {
    const pixels = (canvas) => canvas.getContext("2d").getImageData(0, 0, 310, 195).data;
    const now = pixels(await ${small(data)});
    const then = pixels(await ${small(readFileSync(reference).toString("base64"))});
    let differing = 0;
    for (let at = 0; at < now.length; at += 4) {
      if ([0, 1, 2].some((i) => Math.abs(now[at + i] - then[at + i]) > 40)) differing++;
    }
    return differing / (310 * 195);
  })()`);
  report.screens[name] = Number(differing.toFixed(4));
}

/** The same marks from the same drags, every time. */
async function markUp(editor) {
  await editor.tool("Box");
  await editor.draw(0.08, 0.15, 0.4, 0.4);
  await editor.tool("Arrow");
  await editor.draw(0.75, 0.75, 0.5, 0.45);
}

/** The longest wait, in milliseconds, from an input to the frame showing it,
 * for each thing done among the marks. Where the input changes the picture, the
 * wait is for that change; one that never comes counts as two seconds. */
async function workAmong(editor, cell) {
  const { page } = editor;
  const surface = await editor.box(SURFACE);
  const at = ([x, y]) => ({ x: surface.x + surface.width * x, y: surface.y + surface.height * y });
  const slowest = {};
  const frame = "requestAnimationFrame(() => setTimeout(done, 0))";
  const timed = async (what, send, changes = false) => {
    if (changes) await page.run(`window.__changed = new Promise((done) => {
      const seen = new MutationObserver(() => { seen.disconnect(); ${frame}; });
      seen.observe(document.querySelector(".annotate-sheet"), { subtree: true, childList: true, attributes: true });
      setTimeout(done, 2000);
    }); true`);
    const from = performance.now();
    await send();
    await page.run(changes ? "window.__changed" : `new Promise((done) => ${frame})`);
    slowest[what] = Math.max(slowest[what] ?? 0, Math.round(performance.now() - from));
  };
  const mouse = (type, point) => page.send("Input.dispatchMouseEvent",
    { type, ...point, button: "left", buttons: type === "mouseReleased" ? 0 : 1, clickCount: 1 });
  const drag = async (what, from, to) => {
    await timed(`${what}Press`, () => mouse("mousePressed", at(from)));
    for (let step = 1; step <= 10; step++) {
      const point = [from[0] + (to[0] - from[0]) * step / 10, from[1] + (to[1] - from[1]) * step / 10];
      await timed(`${what}Move`, () => mouse("mouseMoved", at(point)), true);
    }
    await timed(`${what}Release`, () => mouse("mouseReleased", at(to)));
  };
  // Draw one more, then select a filled box, move it, and undo both.
  await editor.tool("Box");
  await drag("draw", [0.3, 0.1], [0.6, 0.5]);
  await editor.tool("Select");
  const [x, y] = cell(1, 2);
  await drag("move", [x + 0.035, y + 0.03], [x + 0.2, y + 0.2]);
  for (let i = 0; i < 2; i++) {
    await timed("undo", () => page.send("Input.dispatchKeyEvent",
      { type: "keyDown", key: "z", code: "KeyZ", windowsVirtualKeyCode: 90, modifiers: 2 }), true);
  }
  slowest.layersAfterUndo = await editor.shapes();
  return slowest;
}

const PALETTE_COLOUR = "#3A7BD5";

/** Draw with the default colour and style again, keeping the saved palette. */
const defaultStyle = () => main.run(`Object.keys(localStorage)
  .filter((key) => key !== "owl.annotate.palette")
  .forEach((key) => localStorage.removeItem(key))`);

try {
  await startAtMain();
  // No remembered colour, style or palette from an earlier run.
  await main.run("localStorage.clear()");

  // 1. Every way of opening, every kind of picture.
  let editor = await open("drop", "image/jpeg", "smoke.jpg");
  report.droppedJpeg = await size(editor.page);

  // "Capture area" pressed while a capture is already up leaves the editor be.
  await main.run('window.__TAURI_INTERNALS__.invoke("begin_area_capture", {})');
  const overlay = await attach(await until("the capture overlay", target("#area"), 30_000));
  await until("the overlay to render", () => overlay.run(`document.querySelector('[role="application"]') !== null`));
  await editor.page.run('window.__TAURI_INTERNALS__.invoke("capture_for_editor")');
  await sleep(1_000);
  report.editorStaysWhileCapturing = await editor.page.run(`window.__TAURI_INTERNALS__.invoke(
    "plugin:window|is_visible", { label: window.__TAURI_INTERNALS__.metadata.currentWindow.label })`);
  await overlay.run('window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }))');
  await until("the overlay to close", async () => !(await target("#area")()), 15_000);

  await editor.close();
  editor = await open("paste", "image/webp", "smoke.webp");
  report.pastedWebp = await size(editor.page);
  await editor.close();

  // 2. How the editor looks.
  editor = await open("choose", "image/png", "smoke.png");
  report.chosenPng = await size(editor.page);
  await screen(editor, "empty");
  await markUp(editor);
  await editor.tool("Filled box");
  await editor.draw(0.55, 0.12, 0.7, 0.28);
  await editor.tool("Highlighter");
  await editor.draw(0.08, 0.5, 0.45, 0.58);
  await editor.tool("Pixelate");
  await editor.draw(0.08, 0.65, 0.4, 0.8);
  await editor.tool("Counter");
  await editor.draw(0.85, 0.2);
  await editor.draw(0.92, 0.2);
  report.drawn = await editor.shapes();
  await screen(editor, "counter-selected");
  await editor.press('[aria-label="Numbering"]');
  await screen(editor, "numbering");
  await editor.press('[aria-label="Numbering"]');
  await editor.escape();
  await editor.escape();
  await screen(editor, "marks");
  await editor.press('[aria-label="Color"]');
  await screen(editor, "colour");
  // The palette should be here after a restart.
  await editor.page.run(`(() => {
    const field = document.querySelector('[aria-label="Hex color"]');
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(field, "${PALETTE_COLOUR}");
    field.dispatchEvent(new Event("input", { bubbles: true }));
  })()`);
  await editor.press('[aria-label="Save this color"]');
  report.eyedropperOffered = await editor.page.run(
    `!document.querySelector('[aria-label="Pick a color from the screen"]').disabled`);
  await editor.press('[aria-label="Color"]');
  await editor.press(".annotate-toolbar .annotate-primary");
  await screen(editor, "save-as");
  await editor.escape();
  await editor.close();

  // The saved colour is still there in a new run of the app.
  await quit();
  await startAtMain();
  editor = await open("choose", "image/png", "smoke.png");
  await editor.press('[aria-label="Color"]');
  report.paletteAfterRestart = await editor.page.run(
    `document.querySelector('[aria-label="Saved palette"] [aria-label="${PALETTE_COLOUR}"]') !== null`);
  await editor.close();

  // Pencil, text and spotlight (SMO-384), and a ready-made style (SMO-385).
  await defaultStyle();
  editor = await open("choose", "image/png", "smoke.png");
  await editor.tool("Box");
  await editor.press('[aria-label="Style"]');
  await editor.page.run(`[...document.querySelectorAll('[aria-label="Presets"] button')]
    .find((button) => button.textContent === "Bold").click()`);
  report.presetWidth = await editor.page.run(`document.querySelector('[aria-label="Width"]').textContent.trim()`);
  await screen(editor, "presets");
  await editor.escape();
  await editor.tool("Pencil");
  await editor.stroke([[0.1, 0.35], [0.18, 0.24], [0.27, 0.38], [0.36, 0.26], [0.45, 0.34]]);
  await editor.tool("Text");
  await editor.draw(0.08, 0.55, 0.62, 0.7);
  await until("the text box", () => editor.page.run(`document.querySelector("textarea") !== null`));
  await editor.page.send("Input.insertText", { text: "Owl 0123 — Grüße" });
  await editor.escape();
  await editor.escape();
  await screen(editor, "pencil-text");
  await editor.tool("Spotlight");
  await editor.draw(0.55, 0.2, 0.92, 0.6);
  await screen(editor, "spotlight");
  report.markedTools = await editor.shapes();
  await editor.close();

  // 3. 150 % scaling: a box lands where it was dragged, and nothing is cut off.
  editor = await open("choose", "image/png", "smoke.png");
  await editor.page.send("Emulation.setDeviceMetricsOverride",
    { width: 1240, height: 780, deviceScaleFactor: 1.5, mobile: false });
  await sleep(500);
  await editor.tool("Filled box");
  await editor.draw(0.25, 0.25, 0.75, 0.75);
  const surface = await editor.box(SURFACE);
  const shape = await editor.box("[data-shape]");
  report.offAt150 = Math.round(Math.max(
    Math.abs(shape.x - (surface.x + surface.width * 0.25)),
    Math.abs(shape.y - (surface.y + surface.height * 0.25)),
    Math.abs(shape.width - surface.width * 0.5),
    Math.abs(shape.height - surface.height * 0.5)));
  const close = await editor.box('[aria-label="Close"]');
  report.fitsAt150 = close.x + close.width <= 1240;
  await editor.close();

  // A hundred layers stay responsive (SMO-381): ten each of ten kinds of mark,
  // then the time from input to the next frame while working among them.
  await defaultStyle();
  editor = await open("choose", "image/png", "smoke.png");
  const kinds = ["Box", "Filled box", "Ellipse", "Line", "Arrow", "Pixelate", "Counter", "Highlighter", "Pencil", "Spotlight"];
  const cell = (row, column) => [0.02 + column * 0.097, 0.02 + row * 0.097];
  for (const [row, kind] of kinds.entries()) {
    await editor.tool(kind);
    for (let column = 0; column < 10; column++) {
      const [x, y] = cell(row, column);
      if (kind === "Counter") await editor.draw(x + 0.03, y + 0.03);
      else if (kind === "Pencil") await editor.stroke([[x, y], [x + 0.03, y + 0.05], [x + 0.06, y + 0.01]]);
      else await editor.draw(x, y, x + 0.07, y + 0.06);
    }
  }
  report.layers = await editor.shapes();
  report.slowest = await workAmong(editor, cell);
  await editor.close();

  // 4. Work not saved survives the app being ended.
  await defaultStyle();
  editor = await open("choose", "image/png", "smoke.png");
  await markUp(editor);
  await sleep(3_000); // autosave waits for a pause
  await end();
  child = start();
  const recovery = await attach(await until("the recovery window", target("#recovery"), 90_000));
  await until("the drawing to be listed", () => recovery.run(`document.querySelector("li") !== null`));
  // At the size Owl gave the window, nothing is cut off or needs scrolling to.
  report.recoveryFits = await recovery.run(`[...document.querySelectorAll("button, h1, li")].every((e) => {
    const r = e.getBoundingClientRect();
    return r.bottom <= innerHeight && r.right <= innerWidth;
  }) && document.documentElement.scrollWidth <= innerWidth`);
  await recovery.send("Emulation.setDeviceMetricsOverride",
    { width: 460, height: 234, deviceScaleFactor: 1, mobile: false });
  await screen({ page: recovery }, "recovery");
  await click(recovery, "Reopen");
  editor = await editorWindow();
  report.recoveredShapes = await editor.shapes();
  const recovered = await editor.save("png");

  // 5. A project opens again from its file.
  const project = await editor.save("owl");
  await editor.close();
  start([project.path]); // a second start hands the file to the first
  editor = await editorWindow();
  report.projectShapes = await editor.shapes();
  report.projectExportsTheSame = (await editor.save("png")).bytes.equals(recovered.bytes);
  const hash = await editor.page.run(`location.hash.split("=")[1]`);
  const data = await editor.page.run('window.__TAURI_INTERNALS__.invoke("plugin:path|resolve_directory", { directory: 14 })');
  await editor.close();

  // A damaged original: the project still opens, and locating the picture it
  // was drawn on mends the stored capture.
  const stored = join(data, "assets", "blobs", hash.slice(0, 2), hash);
  const intact = readFileSync(stored);
  writeFileSync(stored, "rotted");
  start([project.path]);
  const lost = await attach(await until("the missing original screen", target("#annotate=missing"), 30_000));
  await until("the offer to locate it", () => lost.run(
    `document.querySelector('input[aria-label="Original image"]') !== null`));
  const { result } = await lost.send("Runtime.evaluate",
    { expression: 'document.querySelector(\'input[aria-label="Original image"]\')' });
  await lost.send("DOM.setFileInputFiles", { files: [join(output, "smoke.png")], objectId: result.objectId });
  await until("only the found picture's editor", async () =>
    !(await target("#annotate=missing")()) && Boolean(await editorTarget()), 30_000);
  editor = await editorWindow();
  report.damagedOriginalRepaired = readFileSync(stored).equals(intact)
    && await editor.shapes() === 2
    && (await editor.save("png")).bytes.equals(recovered.bytes);
  await editor.close();

  // The recovered drawing exports what a drawing made afresh does.
  await end();
  await startAtMain();
  report.offeredAgain = Boolean(await target("#recovery")());
  await defaultStyle();
  editor = await open("choose", "image/png", "smoke.png");
  await markUp(editor);
  report.recoveredExportsTheSame = (await editor.save("png")).bytes.equals(recovered.bytes);
  await editor.close();
} catch (error) {
  report.error = error.message;
} finally {
  if (child) {
    try {
      execFileSync("taskkill", ["/F", "/T", "/PID", String(child.pid)], { stdio: "ignore" });
    } catch {
      // already gone
    }
  }
  for (const path of saved) rmSync(path, { force: true });
}

console.log(JSON.stringify(report, null, 2));
const expected = {
  droppedJpeg: "800 x 500", pastedWebp: "800 x 500", chosenPng: "800 x 500",
  drawn: 7, presetWidth: "8 px", markedTools: 3, layers: 100, recoveredShapes: 2, projectShapes: 2,
  eyedropperOffered: true, editorStaysWhileCapturing: true, fitsAt150: true, recoveryFits: true, paletteAfterRestart: true,
  projectExportsTheSame: true, damagedOriginalRepaired: true, recoveredExportsTheSame: true, offeredAgain: false
};
const wrong = Object.entries(expected).filter(([name, value]) => report[name] !== value).map(([name]) => name);
if (!(report.offAt150 <= 4)) wrong.push("offAt150");
// A tenth of a second feels immediate; twice that allows for a slow machine.
const { layersAfterUndo, ...waits } = report.slowest ?? {};
if (layersAfterUndo !== 100) wrong.push("layersAfterUndo");
wrong.push(...Object.entries(waits).filter(([, ms]) => ms > 200).map(([name]) => `slowest ${name}`));
// A changed control moves far more than this; smoothing of edges moves less.
wrong.push(...Object.entries(report.screens).filter(([, value]) => value !== "written" && value > 0.02).map(([name]) => name));
if (report.error || wrong.length) {
  console.error(`editor check failed: ${report.error ?? wrong.join(", ")}`);
  process.exit(1);
}
