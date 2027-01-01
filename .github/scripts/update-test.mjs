// Installs an Owl build, updates it to the next one from inside the app, then
// uninstalls it (SMO-456, SMO-457).
//
//   node .github/scripts/update-test.mjs <old-setup.exe> <new-setup.exe>
//
// Both are built with the same throwaway signing key and look for updates at
// http://127.0.0.1:8765/latest.json, and the new one has a .sig beside it. See
// installer.yml. For CI runners only: it installs and removes Owl.
import { spawn, execFileSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import { createServer } from "node:http";
import { join, resolve } from "node:path";
import { attach, click, powershell, sleep, targets, until } from "./cdp.mjs";
import { manifest } from "./latest-json.mjs";

const FEED = 8765;

if (!process.env.CI) throw new Error("this installs and removes Owl; run it on a CI runner");
const [oldSetup, newSetup] = process.argv.slice(2).map((path) => resolve(path));
if (!newSetup) throw new Error("usage: update-test.mjs <old-setup.exe> <new-setup.exe>");

const versionOfSetup = (path) => /_(\d+\.\d+\.\d+)_/.exec(path)[1];
const [oldVersion, newVersion] = [oldSetup, newSetup].map(versionOfSetup);

const installDir = join(process.env.LOCALAPPDATA, "Owl");
const exe = join(installDir, "owl-desktop.exe");
const settingsFile = join(process.env.APPDATA, "sh.owl.desktop", "settings.json");
const exists = (path) => powershell(`Test-Path '${path}'`) === "True";
const installedVersion = () => powershell(`(Get-Item '${exe}').VersionInfo.ProductVersion`);
const registry = {
  uninstall: "HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Owl",
  protocol: "HKCU:\\Software\\Classes\\owl"
};
const shortcut = join(process.env.APPDATA, "Microsoft", "Windows", "Start Menu", "Programs", "Owl.lnk");
const running = () => powershell("@(Get-Process owl-desktop -ErrorAction SilentlyContinue).Count") !== "0";

// The feed the installed app looks at. It is not listening until asked to, which
// is what being offline looks like to the app.
let tampered = false;
const artifact = readFileSync(newSetup);
const server = createServer((request, response) => {
  if (request.url === "/latest.json") {
    response.setHeader("content-type", "application/json");
    response.end(JSON.stringify(manifest({
      setup: newSetup,
      version: newVersion,
      url: `http://127.0.0.1:${FEED}/setup.exe`,
      notes: "A test release."
    })));
  } else if (request.url === "/setup.exe") {
    // One changed byte: the signature no longer matches what arrives.
    const body = Buffer.from(artifact);
    if (tampered) body[body.length - 1] ^= 1;
    response.end(body);
  } else {
    response.statusCode = 404;
    response.end();
  }
});

const report = { oldVersion, newVersion };
let main;

const mainWindow = () => until("Owl's window", async () =>
  (await targets()).find((t) => t.url.includes("tauri.localhost") && !t.url.includes("#")), 90_000);

const open = async () => {
  const page = await attach(await mainWindow());
  await until("the app to render", () => page.run(
    'location.hostname === "tauri.localhost" && document.querySelector("nav button") !== null'));
  return page;
};

const updatesText = () => main.run(`document.querySelector('section[aria-label="Updates"]')?.innerText ?? ""`);
const alerts = () => main.run(
  `[...document.querySelectorAll('section[aria-label="Updates"] [role="alert"]')].map((e) => e.textContent).join(" ")`);
const detect = '[role="switch"][aria-label="Detect links"]';
const detects = () => main.run(`document.querySelector('${detect}')?.getAttribute("aria-checked")`);
const historyCount = () => main.run('window.__TAURI_INTERNALS__.invoke("history_list").then((all) => all.length)');

try {
  // 1. A clean install.
  execFileSync(oldSetup, ["/S"], { stdio: "inherit" });
  report.installed = await until("the install", async () => exists(exe) && installedVersion() === oldVersion, 120_000);
  report.registered = exists(registry.uninstall) && exists(registry.protocol) && exists(shortcut);

  // 2. Started with no way to reach the feed: nothing is said about it.
  const app = spawn(exe, [], { stdio: "ignore", detached: true });
  app.unref();
  main = await open();
  await click(main, "Settings");
  await until("the Updates section", async () => (await updatesText()).includes(`You have Owl ${oldVersion}.`));
  await sleep(5_000); // the start-up check has failed by now
  report.offlineQuiet = (await alerts()) === "";
  // Asked for, the same failure is explained.
  await click(main, "Check for updates");
  report.offlineExplained = await until("the offline message",
    async () => (await alerts()).includes("Could not check for updates"), 60_000);

  // 3. Something to keep across the update: a setting and a capture.
  await main.run(`document.querySelector('${detect}').click()`);
  await until("Detect links off", async () => (await detects()) === "false");
  await click(main, "Capture");
  await click(main, "Capture fullscreen");
  report.captured = await until("a capture in History", async () => (await historyCount()) >= 1);
  // Left open in Annotate, where unsaved work would be.
  await until("the capture's Annotate button", () => main.run(`(() => {
    const button = [...document.querySelectorAll('section[aria-label="Fullscreen capture"] button')]
      .find((b) => b.textContent.trim() === "Annotate" && b.checkVisibility());
    button?.click();
    return Boolean(button);
  })()`));
  const editorTarget = async () => (await targets()).find((t) => t.url.includes("#annotate="));
  const editor = await attach(await until("an editor window", editorTarget, 30_000));
  await until("the editor to render", () => editor.run('document.querySelector(\'[aria-label="Close"]\') !== null'));
  await click(main, "Settings");

  // 4. An installer that was changed on the way is refused.
  await new Promise((listening) => server.listen(FEED, "127.0.0.1", listening));
  tampered = true;
  await click(main, "Check for updates");
  await until("the new version to be offered",
    async () => (await updatesText()).includes(`Owl ${newVersion} is available.`));
  // Not while an editor is open.
  await click(main, "Install and restart");
  report.editorKept = await until("the refusal for the open editor",
    async () => (await alerts()).includes("Close the Annotate windows first"), 60_000);
  await editor.run('document.querySelector(\'[aria-label="Close"]\').click()').catch(() => {});
  await until("the editor to close", async () => !(await editorTarget()), 30_000);

  await click(main, "Install and restart");
  report.tamperedRefusal = await until("the refusal", async () => {
    const said = await alerts();
    return said.includes("Could not install") ? said : null;
  }, 120_000);
  report.tamperedRefused = report.tamperedRefusal.includes("Could not install the update")
    && installedVersion() === oldVersion && running();

  // 5. The real one installs and starts the new version.
  tampered = false;
  await click(main, "Install and restart").catch(() => {}); // Owl ends mid-reply
  report.updated = await until("the new version to be installed",
    async () => installedVersion() === newVersion, 180_000);
  main = await until("the new Owl", async () => {
    const page = await open();
    const version = await page.run('window.__TAURI_INTERNALS__.invoke("update_settings").then((s) => s.currentVersion)');
    return version === newVersion ? page : null;
  }, 120_000);
  report.restarted = true;

  // 6. The setting and the capture came with it.
  await click(main, "Settings");
  report.settingKept = await until("the settings", async () => (await detects()) === "false", 30_000);
  report.historyKept = (await historyCount()) >= 1;

  // 7. Uninstall.
  execFileSync("taskkill", ["/im", "owl-desktop.exe", "/t", "/f"], { stdio: "ignore" });
  await until("Owl to end", async () => !running(), 30_000);
  // The silent uninstaller copies itself elsewhere and returns before it ends.
  execFileSync(join(installDir, "uninstall.exe"), ["/S"], { stdio: "inherit" });
  report.removed = await until("the uninstall", async () =>
    !existsSync(exe) && !exists(registry.uninstall) && !exists(registry.protocol) && !exists(shortcut), 120_000);
  report.settingsLeft = existsSync(settingsFile);
} catch (error) {
  report.error = error.message;
  report.page = await main?.run(`({
    text: document.body?.innerText.slice(0, 600),
    alerts: [...document.querySelectorAll('[role="alert"]')].map((e) => e.textContent.slice(0, 200))
  })`).catch((failure) => failure.message);
} finally {
  server.close();
  try {
    execFileSync("taskkill", ["/im", "owl-desktop.exe", "/t", "/f"], { stdio: "ignore" });
  } catch {
    // Already gone.
  }
}

const expected = [
  "installed", "registered", "offlineQuiet", "offlineExplained", "captured", "editorKept",
  "tamperedRefused", "updated", "restarted", "settingKept", "historyKept", "removed", "settingsLeft"
];
const failed = expected.filter((name) => !report[name]);
if (report.error) failed.push("error");
console.log(JSON.stringify(report, null, 2));
if (failed.length) console.error(`FAILED: ${failed.join(", ")}`);
else console.log("Owl installed, updated itself, refused a changed installer and uninstalled.");
process.exit(failed.length ? 1 : 0);
