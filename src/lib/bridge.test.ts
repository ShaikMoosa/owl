import { describe, expect, it } from "vitest";
import { describeAction, isTauriRuntime, listActions } from "./bridge";

describe("renderer bridge fallback", () => {
  it("is a browser outside Tauri", () => expect(isTauriRuntime()).toBe(false));

  it("returns the versioned snapshot in deterministic order", async () => {
    const actions = await listActions();
    expect(actions.map((action) => action.id)).toContain("capture.all_in_one");
    expect(actions).toHaveLength(22);
    expect(new Set(actions.map((action) => action.id)).size).toBe(actions.length);
  });

  it("describes known actions and rejects unknown ids", async () => {
    await expect(describeAction("capture.window")).resolves.toMatchObject({
      label: "Capture window",
      category: "capture"
    });
    await expect(describeAction("shell.exec")).rejects.toThrow("unknown action: shell.exec");
  });
});
