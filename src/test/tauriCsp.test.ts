import config from "../../src-tauri/tauri.conf.json";

const directives = new Map(
  config.app.security.csp
    .split(";")
    .map((directive) => directive.trim().split(/\s+/))
    .map(([name, ...sources]) => [name, sources])
);

// Built apps apply this policy; `tauri dev` does not. If it blocks the IPC
// protocol, Tauri falls back to postMessage and raw responses reach the page as
// number arrays instead of ArrayBuffers, so every image preview breaks.
test("the production CSP lets the app reach Tauri IPC", () => {
  expect(directives.get("connect-src")).toEqual(expect.arrayContaining(["ipc:", "http://ipc.localhost"]));
});
