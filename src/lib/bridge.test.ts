import { describe, expect, it } from "vitest";
import { captureDisplayPng, composeBackgroundPng, composeCollagePng, describeAction, isTauriRuntime, listActions, transformPng } from "./bridge";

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

  it("keeps native media commands out of the browser fallback", async () => {
    await expect(transformPng([137, 80, 78, 71], "FlipHorizontal")).rejects.toThrow(
      "require the Owl desktop runtime"
    );
    await expect(
      composeBackgroundPng([137, 80, 78, 71], {
        paint: { Solid: { r: 7, g: 12, b: 24, a: 255 } },
        padding: 16,
        shadow: false,
        corner_radius: 0,
        aspect: null
      })
    ).rejects.toThrow(/requires? the Owl desktop runtime/);
    await expect(
      composeCollagePng(
        [[137, 80, 78, 71], [137, 80, 78, 71]],
        { width: 1200, height: 600, gap: 16, padding: 24, background: { r: 7, g: 12, b: 24, a: 255 } }
      )
    ).rejects.toThrow("collage composition requires the Owl desktop runtime");
    await expect(captureDisplayPng()).rejects.toThrow("display capture requires the Owl desktop runtime");
  });
});
