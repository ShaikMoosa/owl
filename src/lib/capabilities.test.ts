/**
 * Which window may call which command (SMO-449). Tauri refuses a command that a
 * window is not granted; these keep the grants small and complete.
 */
import { describe, expect, it } from "vitest";
import area from "../../src-tauri/capabilities/area.json";
import recovery from "../../src-tauri/capabilities/recovery.json";
import editor from "../../src-tauri/capabilities/editor.json";
import main from "../../src-tauri/capabilities/default.json";
import config from "../../src-tauri/tauri.conf.json";
import buildScript from "../../src-tauri/build.rs?raw";
import host from "../../src-tauri/src/lib.rs?raw";
import bridge from "./bridge.ts?raw";

const granted = (capability: { permissions: string[] }) =>
  capability.permissions
    .filter((permission) => permission.startsWith("allow-"))
    .map((permission) => permission.slice("allow-".length).replaceAll("-", "_"));

const handlers = /generate_handler!\[([\s\S]*?)\]/.exec(host)![1]
  .split(",")
  .map((entry) => entry.trim().split("::").pop()!)
  .filter(Boolean);
const declared = [...buildScript.matchAll(/"([a-z_0-9]+)"/g)].map((found) => found[1]);
const invoked = [...bridge.matchAll(/invoke(?:<[^(]*>)?\(\s*"([a-z_0-9]+)"/g)].map((found) => found[1]);

describe("command allowlist", () => {
  it("declares every command the app registers, and no other", () => {
    expect([...declared].sort()).toEqual([...handlers].sort());
  });

  it("grants only declared commands", () => {
    for (const capability of [main, area, editor, recovery]) {
      expect(declared).toEqual(expect.arrayContaining(granted(capability)));
    }
  });

  it("grants every command the screens call to some window", () => {
    const anywhere = [main, area, editor, recovery].flatMap(granted);
    expect(invoked.length).toBeGreaterThan(30);
    // Registry lookups with no caller on screen yet.
    expect(invoked.filter((name) => name !== "describe_action" && !anywhere.includes(name))).toEqual([]);
  });

  it("gives the overlay only what an overlay does", () => {
    expect(area.windows).toEqual(["area"]);
    expect(granted(area).sort()).toEqual(
      ["area_backdrop", "area_notice", "area_windows", "capture_area_window", "copy_text", "finish_area_capture", "read_area_text"]
    );
  });

  it("gives an editor only what an editor does", () => {
    expect(editor.windows).toEqual(["editor-*"]);
    expect(granted(editor).sort()).toEqual(
      [
        "capture_for_editor", "copy_annotated", "copy_text", "discard_draft", "editor_session", "keep_open",
        "locate_original", "open_file", "open_recent", "project_preview", "read_annotated_text", "read_capture_png",
        "save_annotated", "save_draft", "save_project"
      ]
    );
  });

  it("gives the recovery window only recovery", () => {
    expect(recovery.windows).toEqual(["recovery"]);
    expect(granted(recovery).sort()).toEqual(["recovery_list", "recovery_reopen"]);
  });

  it("keeps the main window's grants to itself", () => {
    expect(main.windows).toEqual(["main"]);
  });

  it("never grants the updater or a shell to a page", () => {
    for (const capability of [main, area, editor, recovery]) {
      expect(capability.permissions.filter((name) => /^(updater|shell|fs|process|http):/.test(name))).toEqual([]);
    }
  });
});

describe("content security policy", () => {
  const policy = new Map(config.app.security.csp.split(";").map((directive) => {
    const [name, ...values] = directive.trim().split(/\s+/);
    return [name, values.join(" ")] as const;
  }));

  it("runs only the app's own scripts and reaches only the app", () => {
    expect(policy.get("default-src")).toBe("'self'");
    expect(policy.get("script-src")).toBe("'self'");
    expect(policy.get("connect-src")).toBe("ipc: http://ipc.localhost");
  });

  it("allows no plugins, frames, form posts or a changed base address", () => {
    for (const name of ["object-src", "frame-src", "form-action", "base-uri"]) {
      expect(policy.get(name), name).toBe("'none'");
    }
  });
});
