import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import ImageWorkbench, { AUTO_APPLY_STORAGE_KEY, BRAND_LIBRARY_STORAGE_KEY, BRAND_STORAGE_KEY, MAX_COLLAGE_INPUT_BYTES, MAX_COLLAGE_PROJECT_BYTES, RECENT_BACKGROUNDS_STORAGE_KEY, parseCollageProject, serializeCollageProject } from "./ImageWorkbench";
import { composeBackgroundPng, composeCollagePng, transformPng } from "../lib/bridge";

vi.mock("../lib/bridge", () => ({
  transformPng: vi.fn(),
  composeBackgroundPng: vi.fn(),
  composeCollagePng: vi.fn()
}));

const pixels = [137, 80, 78, 71, 13, 10, 26, 10];
function fakePng(name = "shot.png", type = "image/png", bytes = pixels): File {
  return {
    name,
    type,
    arrayBuffer: async () => new Uint8Array(bytes).buffer
  } as unknown as File;
}
function sizedPng(width: number, height: number): number[] {
  const bytes = new Uint8Array(24);
  bytes.set([137, 80, 78, 71, 13, 10, 26, 10]);
  const view = new DataView(bytes.buffer);
  view.setUint32(16, width, false);
  view.setUint32(20, height, false);
  return Array.from(bytes);
}

describe("ImageWorkbench", () => {
  beforeEach(() => {
    localStorage.clear();
    vi.mocked(transformPng).mockReset().mockResolvedValue([1, 2, 3, 4]);
    vi.mocked(composeBackgroundPng).mockReset().mockResolvedValue([5, 6, 7, 8]);
    vi.mocked(composeCollagePng).mockReset().mockResolvedValue([9, 8, 7, 6]);
  });

  it("starts with no capture and disables pixel operations", () => {
    render(<ImageWorkbench />);
    expect(screen.getByRole("heading", { name: "Polish a capture." })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Flip horizontal" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Download edited PNG" })).toBeDisabled();
    expect(screen.getByRole("status")).toHaveTextContent("Choose a PNG capture");
  });

  it("loads a PNG, applies a native transform, composes and undoes", async () => {
    render(<ImageWorkbench />);
    fireEvent.change(screen.getByLabelText("PNG file"), { target: { files: [fakePng()] } });
    await waitFor(() => expect(screen.getByRole("button", { name: "Flip horizontal" })).toBeEnabled());
    fireEvent.click(screen.getByRole("button", { name: "Flip horizontal" }));
    await waitFor(() => expect(transformPng).toHaveBeenCalledWith(pixels, "FlipHorizontal"));
    expect(screen.getByRole("status")).toHaveTextContent("Flip horizontal applied by the Rust image pipeline");

    fireEvent.click(screen.getByRole("button", { name: "Add padded background" }));
    await waitFor(() => expect(composeBackgroundPng).toHaveBeenCalledTimes(1));
    expect(screen.getByRole("status")).toHaveTextContent("24 px Midnight padded background");

    fireEvent.click(screen.getByRole("button", { name: "Undo" }));
    expect(screen.getByRole("status")).toHaveTextContent("Restored the previous image state");
  });

  it("rejects non-PNG files and exposes recoverable native errors", async () => {
    vi.mocked(transformPng).mockRejectedValueOnce(new Error("native transform unavailable"));
    render(<ImageWorkbench />);
    fireEvent.change(screen.getByLabelText("PNG file"), { target: { files: [fakePng("clip.gif", "image/gif")] } });
    expect(screen.getByRole("status")).toHaveTextContent("Only PNG captures are supported");

    fireEvent.change(screen.getByLabelText("PNG file"), { target: { files: [fakePng()] } });
    await waitFor(() => expect(screen.getByRole("button", { name: "Rotate 90°" })).toBeEnabled());
    fireEvent.click(screen.getByRole("button", { name: "Rotate 90°" }));
    await waitFor(() => expect(screen.getByRole("status")).toHaveTextContent("Transform failed: native transform unavailable"));
    expect(screen.getByRole("button", { name: "Flip horizontal" })).toBeEnabled();
  });

  it("sends the selected aspect preset to the native background composer", async () => {
    render(<ImageWorkbench />);
    const square = screen.getByRole("button", { name: "1:1" });
    expect(square).toHaveAttribute("aria-pressed", "false");
    fireEvent.click(square);
    expect(square).toHaveAttribute("aria-pressed", "true");
    fireEvent.change(screen.getByLabelText("PNG file"), { target: { files: [fakePng()] } });
    await waitFor(() => expect(screen.getByRole("button", { name: "Add padded background" })).toBeEnabled());
    fireEvent.click(screen.getByRole("button", { name: "Add padded background" }));
    await waitFor(() =>
      expect(composeBackgroundPng).toHaveBeenCalledWith(
        pixels,
        expect.objectContaining({ padding: 24, aspect: { width: 1, height: 1 } })
      )
    );
    expect(screen.getByRole("status")).toHaveTextContent("1:1 aspect");
  });

  it("validates, prepares and sends 2–9 PNGs to the native collage command", async () => {
    render(<ImageWorkbench />);
    expect(screen.getByRole("button", { name: "Compose collage" })).toBeDisabled();
    const input = screen.getByLabelText("Collage PNG files");
    expect(input).toHaveAttribute("multiple");
    fireEvent.change(input, { target: { files: [fakePng("one.png")] } });
    expect(screen.getByRole("status")).toHaveTextContent("between 2 and 9");
    Object.defineProperty(input, "value", { value: "C:\\fakepath\\one.png", writable: true, configurable: true });
    fireEvent.change(input, { target: { files: [fakePng("one.png"), fakePng("two.png")] } });
    expect(input).toHaveValue("");
    await waitFor(() => expect(screen.getByRole("status")).toHaveTextContent("Selected 2 captures"));

    fireEvent.change(input, { target: { files: [fakePng("a.png"), fakePng("b.png"), fakePng("c.png")] } });
    await waitFor(() => expect(screen.getByRole("button", { name: "Compose collage" })).toBeEnabled());
    expect(screen.getByRole("status")).toHaveTextContent("Selected 3 captures");
    fireEvent.click(screen.getByRole("button", { name: "Compose collage" }));
    await waitFor(() =>
      expect(composeCollagePng).toHaveBeenCalledWith(
        [pixels, pixels, pixels],
        expect.objectContaining({ width: 1200, height: 600, gap: 16, padding: 24 })
      )
    );
    expect(screen.getByRole("status")).toHaveTextContent("3-image collage (2×2)");
    expect(screen.getByRole("button", { name: "Download edited PNG" })).toBeEnabled();
    fireEvent.change(input, { target: { files: [fakePng("a.png"), Object.assign(fakePng("huge.png"), { size: MAX_COLLAGE_INPUT_BYTES + 1 })] } });
    await waitFor(() => expect(screen.getByRole("status")).toHaveTextContent("16 MB aggregate byte budget"));
  });

  it("reorders and removes named collage inputs before sending them to Rust", async () => {
    const a = [137, 80, 78, 71, 13, 10, 26, 10, 1];
    const b = [137, 80, 78, 71, 13, 10, 26, 10, 2];
    const c = [137, 80, 78, 71, 13, 10, 26, 10, 3];
    render(<ImageWorkbench />);
    fireEvent.change(screen.getByLabelText("Collage PNG files"), {
      target: { files: [fakePng("a.png", "image/png", a), fakePng("b.png", "image/png", b), fakePng("c.png", "image/png", c)] }
    });
    await waitFor(() => expect(screen.getByRole("button", { name: "Move c.png up" })).toBeEnabled());
    expect(screen.getByRole("list", { name: "Collage image order" })).toHaveTextContent("1. a.png");
    fireEvent.click(screen.getByRole("button", { name: "Move c.png up" }));
    expect(screen.getByRole("status")).toHaveTextContent("Moved c.png to position 2");
    fireEvent.click(screen.getByRole("button", { name: "Remove b.png" }));
    expect(screen.getByRole("status")).toHaveTextContent("Removed b.png");
    fireEvent.click(screen.getByRole("button", { name: "Compose collage" }));
    await waitFor(() => expect(composeCollagePng).toHaveBeenCalledWith([a, c], expect.any(Object)));
    fireEvent.click(screen.getByRole("button", { name: "Remove a.png" }));
    expect(screen.getByRole("button", { name: "Compose collage" })).toBeDisabled();
    expect(screen.getByRole("status")).toHaveTextContent("Removed a.png");
  });

  it("sends the selected gradient or solid background paint to Rust", async () => {
    render(<ImageWorkbench />);
    const ocean = screen.getByRole("button", { name: "Ocean gradient" });
    expect(ocean).toHaveAttribute("aria-pressed", "false");
    fireEvent.click(ocean);
    expect(ocean).toHaveAttribute("aria-pressed", "true");
    fireEvent.change(screen.getByLabelText("PNG file"), { target: { files: [fakePng()] } });
    await waitFor(() => expect(screen.getByRole("button", { name: "Add padded background" })).toBeEnabled());
    fireEvent.click(screen.getByRole("button", { name: "Add padded background" }));
    await waitFor(() =>
      expect(composeBackgroundPng).toHaveBeenCalledWith(
        pixels,
        expect.objectContaining({
          paint: {
            Gradient: {
              start: { r: 11, g: 35, b: 71, a: 255 },
              end: { r: 53, g: 104, b: 240, a: 255 },
              angle_degrees: 135
            }
          }
        })
      )
    );
    expect(screen.getByRole("status")).toHaveTextContent("24 px Ocean gradient padded background");
    fireEvent.click(screen.getByRole("button", { name: "Paper" }));
    fireEvent.click(screen.getByRole("button", { name: "Add padded background" }));
    await waitFor(() =>
      expect(composeBackgroundPng).toHaveBeenLastCalledWith(
        [5, 6, 7, 8],
        expect.objectContaining({ paint: { Solid: { r: 244, g: 240, b: 228, a: 255 } } })
      )
    );
  });

  it("passes the exact padding chosen by the range control to Rust", async () => {
    render(<ImageWorkbench />);
    fireEvent.change(screen.getByLabelText("PNG file"), { target: { files: [fakePng()] } });
    await waitFor(() => expect(screen.getByRole("button", { name: "Add padded background" })).toBeEnabled());
    fireEvent.change(screen.getByLabelText("Background padding"), { target: { value: "64" } });
    expect(screen.getByText("64 px")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Add padded background" }));
    await waitFor(() =>
      expect(composeBackgroundPng).toHaveBeenCalledWith(pixels, expect.objectContaining({ padding: 64 }))
    );
    expect(screen.getByRole("status")).toHaveTextContent("64 px Midnight padded background");
  });

  it("persists versioned brand presets across remount and supports style undo and reset", () => {
    const first = render(<ImageWorkbench />);
    fireEvent.click(screen.getByRole("button", { name: "Ocean gradient" }));
    fireEvent.click(screen.getByRole("button", { name: "16:9" }));
    fireEvent.change(screen.getByLabelText("Background padding"), { target: { value: "64" } });
    fireEvent.click(screen.getByRole("button", { name: "Save brand preset" }));
    expect(screen.getByRole("status")).toHaveTextContent("Saved brand preset v1");
    expect(screen.getByText("Preset v1")).toBeInTheDocument();
    expect(JSON.parse(localStorage.getItem(BRAND_STORAGE_KEY) ?? "{}")).toMatchObject({
      version: 1,
      aspectId: "wide",
      backgroundId: "ocean",
      padding: 64
    });
    first.unmount();

    render(<ImageWorkbench />);
    expect(screen.getByRole("status")).toHaveTextContent("Restored saved brand preset v1");
    expect(screen.getByRole("button", { name: "Ocean gradient" })).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByRole("button", { name: "16:9" })).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByLabelText("Background padding")).toHaveValue("64");
    fireEvent.click(screen.getByRole("button", { name: "Save brand preset" }));
    expect(screen.getByRole("status")).toHaveTextContent("Saved brand preset v2");
    fireEvent.click(screen.getByRole("button", { name: "Undo style" }));
    expect(screen.getByText("Preset v1")).toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveTextContent("Restored brand preset v1");
    fireEvent.click(screen.getByRole("button", { name: "Reset style" }));
    expect(screen.getByRole("status")).toHaveTextContent("built-in brand defaults");
    expect(screen.getByText("Preset v0")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Midnight" })).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByRole("button", { name: "Original" })).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByLabelText("Background padding")).toHaveValue("24");
    expect(localStorage.getItem(BRAND_STORAGE_KEY)).toBeNull();
  });

  it("does not claim a brand preset was saved when persistent storage rejects writes", () => {
    const setItem = vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new Error("quota exceeded");
    });
    render(<ImageWorkbench />);
    fireEvent.click(screen.getByRole("button", { name: "Save brand preset" }));
    expect(screen.getByRole("status")).toHaveTextContent("Could not save brand preset");
    expect(screen.getByText("Preset v0")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Undo style" })).toBeDisabled();
    expect(localStorage.getItem(BRAND_STORAGE_KEY)).toBeNull();
    setItem.mockRestore();
  });

  it("undoes collage reorder and removal edits step by step", async () => {
    render(<ImageWorkbench />);
    fireEvent.change(screen.getByLabelText("Collage PNG files"), {
      target: { files: [fakePng("a.png"), fakePng("b.png"), fakePng("c.png")] }
    });
    await waitFor(() => expect(screen.getByRole("button", { name: "Move c.png up" })).toBeEnabled());
    fireEvent.click(screen.getByRole("button", { name: "Move c.png up" }));
    fireEvent.click(screen.getByRole("button", { name: "Remove b.png" }));
    expect(screen.getByRole("list", { name: "Collage image order" })).toHaveTextContent("2. c.png");
    fireEvent.click(screen.getByRole("button", { name: "Undo collage edit" }));
    expect(screen.getByRole("status")).toHaveTextContent("previous collage input order");
    expect(screen.getByRole("list", { name: "Collage image order" })).toHaveTextContent("3. b.png");
    fireEvent.click(screen.getByRole("button", { name: "Undo collage edit" }));
    expect(screen.getByRole("list", { name: "Collage image order" })).toHaveTextContent("2. b.png");
    expect(screen.queryByRole("button", { name: "Undo collage edit" })).not.toBeInTheDocument();
  });

  it("validates, applies and persists custom aspect-ratio dimensions", async () => {
    const first = render(<ImageWorkbench />);
    fireEvent.change(screen.getByLabelText("PNG file"), { target: { files: [fakePng()] } });
    await waitFor(() => expect(screen.getByRole("button", { name: "Add padded background" })).toBeEnabled());
    fireEvent.change(screen.getByLabelText("Custom aspect width"), { target: { value: "0" } });
    fireEvent.click(screen.getByRole("button", { name: "Apply custom aspect" }));
    expect(screen.getByRole("status")).toHaveTextContent("whole numbers between 1 and 20,000");
    fireEvent.change(screen.getByLabelText("Custom aspect width"), { target: { value: "21" } });
    fireEvent.change(screen.getByLabelText("Custom aspect height"), { target: { value: "9" } });
    fireEvent.click(screen.getByRole("button", { name: "Apply custom aspect" }));
    expect(screen.getByRole("status")).toHaveTextContent("Custom aspect 21:9 selected");
    fireEvent.click(screen.getByRole("button", { name: "Add padded background" }));
    await waitFor(() =>
      expect(composeBackgroundPng).toHaveBeenCalledWith(pixels, expect.objectContaining({ aspect: { width: 21, height: 9 } }))
    );
    expect(screen.getByRole("status")).toHaveTextContent("21:9 aspect");
    fireEvent.click(screen.getByRole("button", { name: "Save brand preset" }));
    expect(JSON.parse(localStorage.getItem(BRAND_STORAGE_KEY) ?? "{}")).toMatchObject({
      aspectId: "custom",
      customAspect: { width: 21, height: 9 }
    });
    first.unmount();
    render(<ImageWorkbench />);
    expect(screen.getByLabelText("Custom aspect width")).toHaveValue(21);
    expect(screen.getByLabelText("Custom aspect height")).toHaveValue(9);
    expect(screen.getByText("Custom 21:9")).toBeInTheDocument();
  });

  it("saves, lists, applies, deletes and reloads multiple named brand presets", () => {
    const first = render(<ImageWorkbench />);
    fireEvent.click(screen.getByRole("button", { name: "Save named preset" }));
    expect(screen.getByRole("status")).toHaveTextContent("Enter a preset name");
    fireEvent.click(screen.getByRole("button", { name: "Paper" }));
    fireEvent.change(screen.getByLabelText("Background padding"), { target: { value: "64" } });
    fireEvent.change(screen.getByLabelText("Preset name"), { target: { value: "Report" } });
    fireEvent.click(screen.getByRole("button", { name: "Save named preset" }));
    expect(screen.getByRole("status")).toHaveTextContent("Saved named preset “Report” v1");
    expect(screen.getByRole("list", { name: "Named brand presets" })).toHaveTextContent("Report · v1 (active)");
    expect(screen.getByLabelText("Preview Report")).toHaveStyle({ background: "rgb(244, 240, 228)" });

    fireEvent.change(screen.getByLabelText("Preset name"), { target: { value: "Social" } });
    fireEvent.click(screen.getByRole("button", { name: "Ocean gradient" }));
    fireEvent.click(screen.getByRole("button", { name: "16:9" }));
    fireEvent.change(screen.getByLabelText("Background padding"), { target: { value: "32" } });
    fireEvent.click(screen.getByRole("button", { name: "Save named preset" }));
    expect(screen.getByRole("status")).toHaveTextContent("Saved named preset “Social” v2");
    expect(JSON.parse(localStorage.getItem(BRAND_LIBRARY_STORAGE_KEY) ?? "[]")).toHaveLength(2);
    expect(screen.getByLabelText("Preview Social").getAttribute("style")).toContain("225deg");

    fireEvent.click(screen.getByRole("button", { name: "Apply Report" }));
    expect(screen.getByRole("status")).toHaveTextContent("Applied named preset “Report” v1");
    expect(screen.getByRole("button", { name: "Paper" })).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByLabelText("Background padding")).toHaveValue("64");
    expect(screen.getByRole("list", { name: "Named brand presets" })).toHaveTextContent("Report · v1 (active)");
    fireEvent.click(screen.getByRole("button", { name: "Undo style" }));
    expect(screen.getByRole("status")).toHaveTextContent("Restored brand preset v2");
    expect(screen.getByRole("button", { name: "Ocean gradient" })).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByLabelText("Background padding")).toHaveValue("32");
    expect(screen.getByRole("list", { name: "Named brand presets" })).toHaveTextContent("Social · v2 (active)");
    fireEvent.click(screen.getByRole("button", { name: "Apply Report" }));
    expect(screen.getByRole("status")).toHaveTextContent("Applied named preset “Report” v1");

    fireEvent.click(screen.getByRole("button", { name: "Delete Social" }));
    expect(screen.getByRole("status")).toHaveTextContent("Deleted named preset “Social”");
    expect(screen.queryByRole("button", { name: "Apply Social" })).not.toBeInTheDocument();
    expect(JSON.parse(localStorage.getItem(BRAND_LIBRARY_STORAGE_KEY) ?? "[]")).toHaveLength(1);
    first.unmount();

    render(<ImageWorkbench />);
    expect(screen.getByRole("status")).toHaveTextContent("Restored saved brand preset v1");
    expect(screen.getByRole("list", { name: "Named brand presets" })).toHaveTextContent("Report · v1");
    expect(screen.queryByRole("button", { name: "Apply Social" })).not.toBeInTheDocument();
  });

  it("persists auto-apply and automatically composes the active style on a new PNG", async () => {
    const first = render(<ImageWorkbench />);
    const toggle = screen.getByRole("checkbox", { name: "Auto-apply saved style to new captures" });
    expect(toggle).not.toBeChecked();
    fireEvent.click(toggle);
    expect(toggle).toBeChecked();
    expect(localStorage.getItem(AUTO_APPLY_STORAGE_KEY)).toBe("true");
    expect(screen.getByRole("status")).toHaveTextContent("Auto-apply enabled");
    fireEvent.change(screen.getByLabelText("PNG file"), { target: { files: [fakePng()] } });
    await waitFor(() =>
      expect(composeBackgroundPng).toHaveBeenCalledWith(
        pixels,
        expect.objectContaining({ padding: 24, aspect: null, paint: { Solid: { r: 7, g: 12, b: 24, a: 255 } } })
      )
    );
    expect(screen.getByRole("status")).toHaveTextContent("auto-applied Midnight / Original / 24 px");
    expect(screen.getByRole("button", { name: "Undo" })).toBeEnabled();
    first.unmount();
    render(<ImageWorkbench />);
    expect(screen.getByRole("checkbox", { name: "Auto-apply saved style to new captures" })).toBeChecked();
  });

  it("previews planned output size and remembers recent backgrounds across remounts", async () => {
    const first = render(<ImageWorkbench />);
    fireEvent.change(screen.getByLabelText("PNG file"), { target: { files: [fakePng("big.png", "image/png", sizedPng(800, 600))] } });
    await waitFor(() => expect(screen.getByRole("button", { name: "Add padded background" })).toBeEnabled());
    expect(screen.getByLabelText("Output size preview")).toHaveTextContent("848×648 px");
    fireEvent.click(screen.getByRole("button", { name: "1:1" }));
    expect(screen.getByLabelText("Output size preview")).toHaveTextContent("848×848 px");
    fireEvent.click(screen.getByRole("button", { name: "Ocean gradient" }));
    fireEvent.click(screen.getByRole("button", { name: "Add padded background" }));
    await waitFor(() => expect(screen.getByRole("group", { name: "Recent backgrounds" })).toBeInTheDocument());
    expect(JSON.parse(localStorage.getItem(RECENT_BACKGROUNDS_STORAGE_KEY) ?? "[]")).toEqual(["ocean"]);
    first.unmount();
    render(<ImageWorkbench />);
    expect(screen.getByRole("button", { name: "Recent Ocean gradient" })).toBeInTheDocument();
  });

  it("sends the selected alignment preset to Rust and persists it in brand presets", async () => {
    const first = render(<ImageWorkbench />);
    const bottomRight = screen.getByRole("button", { name: "Bottom right" });
    expect(bottomRight).toHaveAttribute("aria-pressed", "false");
    fireEvent.click(bottomRight);
    expect(bottomRight).toHaveAttribute("aria-pressed", "true");
    fireEvent.change(screen.getByLabelText("PNG file"), { target: { files: [fakePng()] } });
    await waitFor(() => expect(screen.getByRole("button", { name: "Add padded background" })).toBeEnabled());
    fireEvent.click(screen.getByRole("button", { name: "Add padded background" }));
    await waitFor(() =>
      expect(composeBackgroundPng).toHaveBeenCalledWith(pixels, expect.objectContaining({ alignment: "bottom_right" }))
    );
    expect(screen.getByRole("status")).toHaveTextContent("Bottom right alignment");
    fireEvent.click(screen.getByRole("button", { name: "Save brand preset" }));
    expect(JSON.parse(localStorage.getItem(BRAND_STORAGE_KEY) ?? "{}")).toMatchObject({ alignment: "bottom_right" });
    first.unmount();
    render(<ImageWorkbench />);
    expect(screen.getByRole("button", { name: "Bottom right" })).toHaveAttribute("aria-pressed", "true");
  });

  it("keeps UI and storage consistent when preset-library write and rollback both fail", () => {
    render(<ImageWorkbench />);
    fireEvent.click(screen.getByRole("button", { name: "Paper" }));
    fireEvent.click(screen.getByRole("button", { name: "Save brand preset" }));
    expect(screen.getByText("Preset v1")).toBeInTheDocument();
    const originalSetItem = Storage.prototype.setItem;
    const setItem = vi.spyOn(Storage.prototype, "setItem");
    setItem.mockImplementationOnce((key, value) => originalSetItem.call(localStorage, key, value));
    setItem.mockImplementation(() => {
      throw new Error("quota exceeded");
    });
    fireEvent.click(screen.getByRole("button", { name: "Ocean gradient" }));
    fireEvent.change(screen.getByLabelText("Preset name"), { target: { value: "Partial" } });
    fireEvent.click(screen.getByRole("button", { name: "Save named preset" }));
    expect(screen.getByRole("status")).toHaveTextContent("Saved “Partial” as the active style v2, but could not write the preset library.");
    expect(screen.getByText("Preset v2")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Apply Partial" })).not.toBeInTheDocument();
    expect(JSON.parse(localStorage.getItem(BRAND_STORAGE_KEY) ?? "{}")).toMatchObject({ version: 2, backgroundId: "ocean" });
    expect(localStorage.getItem(BRAND_LIBRARY_STORAGE_KEY)).toBeNull();
    setItem.mockRestore();
  });

  it("appends dropped or chosen PNGs undoably and enforces the nine-image limit", async () => {
    render(<ImageWorkbench />);
    fireEvent.change(screen.getByLabelText("Collage PNG files"), {
      target: { files: [fakePng("a.png"), fakePng("b.png")] }
    });
    await waitFor(() => expect(screen.getByRole("button", { name: "Move b.png up" })).toBeEnabled());
    expect(screen.getByLabelText("Add more PNG captures to the current collage")).toBeInTheDocument();
    const dropZone = screen.getByRole("region", { name: "Collage drop zone" });
    fireEvent.dragOver(dropZone);
    fireEvent.drop(dropZone, { dataTransfer: { files: [fakePng("c.png")] } });
    await waitFor(() => expect(screen.getByRole("status")).toHaveTextContent("Added 1 capture to the collage (total 3)"));
    expect(screen.getByRole("list", { name: "Collage image order" })).toHaveTextContent("3. c.png");
    fireEvent.click(screen.getByRole("button", { name: "Undo collage edit" }));
    expect(screen.getByRole("status")).toHaveTextContent("previous collage input order");
    expect(screen.getByRole("list", { name: "Collage image order" })).not.toHaveTextContent("3. c.png");
    fireEvent.change(screen.getByLabelText("Add more PNG captures to the current collage"), { target: { files: [fakePng("c.png")] } });
    await waitFor(() => expect(screen.getByRole("list", { name: "Collage image order" })).toHaveTextContent("3. c.png"));
    const tooMany = Array.from({ length: 7 }, (_, index) => fakePng(`extra-${index}.png`));
    fireEvent.change(screen.getByLabelText("Add more PNG captures to the current collage"), { target: { files: tooMany } });
    expect(screen.getByRole("status")).toHaveTextContent("at most 9 images");
    expect(screen.getByRole("list", { name: "Collage image order" })).toHaveTextContent("3. c.png");
  });

  it("round-trips the editable collage project format and rejects invalid projects", () => {
    const first = { name: "first.png", bytes: [137, 80, 78, 71, 13, 10, 26, 10, 1, 2, 3] };
    const second = { name: "second.png", bytes: [137, 80, 78, 71, 13, 10, 26, 10, 4, 5, 6] };
    const text = serializeCollageProject([first, second]);
    expect(JSON.parse(text)).toMatchObject({ version: 1, canvas: { width: 1200, height: 600, gap: 16, padding: 24 } });
    expect(parseCollageProject(text)).toEqual([first, second]);
    expect(() => parseCollageProject('{"version":2}')).toThrow("unsupported collage project version");
    expect(() => parseCollageProject('{"version":1,"canvas":{"width":10}}')).toThrow("canvas settings are not supported");
    const corrupt = JSON.parse(text);
    corrupt.images[0].data = "***not-base64***";
    expect(() => parseCollageProject(JSON.stringify(corrupt))).toThrow("invalid base64");
    corrupt.images[0].data = "AA==";
    expect(() => parseCollageProject(JSON.stringify(corrupt))).toThrow("not a valid PNG");
    corrupt.images[0].data = btoa("12345678");
    expect(() => parseCollageProject(JSON.stringify(corrupt))).toThrow("not a valid PNG");
  });

  it("opens a saved collage project, keeps it editable and reports corrupt files", async () => {
    const first = [137, 80, 78, 71, 13, 10, 26, 10, 1];
    const second = [137, 80, 78, 71, 13, 10, 26, 10, 2];
    const text = serializeCollageProject([{ name: "first.png", bytes: first }, { name: "second.png", bytes: second }]);
    const projectFile = (contents: string) => ({ name: "demo.owl.json", type: "application/json", text: async () => contents }) as unknown as File;
    render(<ImageWorkbench />);
    fireEvent.change(screen.getByLabelText("Open an editable .owl.json collage project"), { target: { files: [projectFile(text)] } });
    await waitFor(() => expect(screen.getByRole("status")).toHaveTextContent("Opened collage project “demo.owl.json” with 2 editable captures"));
    expect(screen.getByRole("list", { name: "Collage image order" })).toHaveTextContent("1. first.png");
    expect(screen.getByRole("list", { name: "Collage image order" })).toHaveTextContent("2. second.png");
    fireEvent.click(screen.getByRole("button", { name: "Move second.png up" }));
    fireEvent.click(screen.getByRole("button", { name: "Compose collage" }));
    await waitFor(() => expect(composeCollagePng).toHaveBeenCalledWith([second, first], expect.any(Object)));
    fireEvent.change(screen.getByLabelText("Open an editable .owl.json collage project"), { target: { files: [projectFile('{"version":99}')] } });
    await waitFor(() => expect(screen.getByRole("status")).toHaveTextContent("unsupported collage project version"));
    expect(screen.getByRole("list", { name: "Collage image order" })).toHaveTextContent("1. second.png");
    const oversized = { name: "huge.owl.json", type: "application/json", size: MAX_COLLAGE_PROJECT_BYTES + 1, text: async () => { throw new Error("must not read oversized project"); } } as unknown as File;
    fireEvent.change(screen.getByLabelText("Open an editable .owl.json collage project"), { target: { files: [oversized] } });
    await waitFor(() => expect(screen.getByRole("status")).toHaveTextContent("24 MB project budget"));
    expect(screen.getByRole("list", { name: "Collage image order" })).toHaveTextContent("1. second.png");
  });

  it("downloads the current collage inputs as an editable project file", async () => {
    const originalCreate = URL.createObjectURL;
    const originalRevoke = URL.revokeObjectURL;
    const createObjectURL = vi.fn(() => "blob:collage-project");
    Object.defineProperty(URL, "createObjectURL", { value: createObjectURL, writable: true, configurable: true });
    Object.defineProperty(URL, "revokeObjectURL", { value: vi.fn(), writable: true, configurable: true });
    const clicked: HTMLAnchorElement[] = [];
    const click = vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(function (this: HTMLAnchorElement) {
      clicked.push(this);
    });
    try {
      render(<ImageWorkbench />);
      fireEvent.change(screen.getByLabelText("Collage PNG files"), {
        target: { files: [fakePng("one.png"), fakePng("two.png")] }
      });
      await waitFor(() => expect(screen.getByRole("button", { name: "Save collage project" })).toBeEnabled());
      fireEvent.click(screen.getByRole("button", { name: "Save collage project" }));
      expect(screen.getByRole("status")).toHaveTextContent("Saved collage project owl-collage.owl.json (2 images, editable)");
      expect(createObjectURL).toHaveBeenCalledTimes(1);
      expect(clicked[0]?.download).toBe("owl-collage.owl.json");
    } finally {
      click.mockRestore();
      Object.defineProperty(URL, "createObjectURL", { value: originalCreate, writable: true, configurable: true });
      Object.defineProperty(URL, "revokeObjectURL", { value: originalRevoke, writable: true, configurable: true });
    }
  });

  it("rejects overlapping collage loads so limits and undo history stay consistent", async () => {
    render(<ImageWorkbench />);
    fireEvent.change(screen.getByLabelText("Collage PNG files"), {
      target: { files: [fakePng("a.png"), fakePng("b.png")] }
    });
    await waitFor(() => expect(screen.getByRole("button", { name: "Move b.png up" })).toBeEnabled());
    let release!: () => void;
    const gate = new Promise<void>((resolve) => { release = resolve; });
    const slow = (name: string) => ({
      name,
      type: "image/png",
      arrayBuffer: async () => {
        await gate;
        return new Uint8Array([137, 80, 78, 71, 13, 10, 26, 10, 9, 9]).buffer;
      }
    }) as unknown as File;
    const dropZone = screen.getByRole("region", { name: "Collage drop zone" });
    fireEvent.drop(dropZone, { dataTransfer: { files: [slow("s1.png"), slow("s2.png"), slow("s3.png"), slow("s4.png")] } });
    fireEvent.drop(dropZone, { dataTransfer: { files: [fakePng("x1.png"), fakePng("x2.png"), fakePng("x3.png"), fakePng("x4.png")] } });
    release();
    await waitFor(() => expect(screen.getByRole("status")).toHaveTextContent("Added 4 captures to the collage (total 6)"));
    const list = screen.getByRole("list", { name: "Collage image order" });
    expect(list.querySelectorAll("li")).toHaveLength(6);
    expect(list).not.toHaveTextContent("x1.png");
    fireEvent.click(screen.getByRole("button", { name: "Undo collage edit" }));
    expect(screen.getByRole("list", { name: "Collage image order" }).querySelectorAll("li")).toHaveLength(2);
  });

  it("passes drop shadow and corner radius to Rust and persists both in brand presets", async () => {
    const first = render(<ImageWorkbench />);
    fireEvent.click(screen.getByRole("checkbox", { name: "Drop shadow" }));
    fireEvent.change(screen.getByLabelText("Corner radius"), { target: { value: "24" } });
    fireEvent.change(screen.getByLabelText("PNG file"), { target: { files: [fakePng()] } });
    await waitFor(() => expect(screen.getByRole("button", { name: "Add padded background" })).toBeEnabled());
    fireEvent.click(screen.getByRole("button", { name: "Add padded background" }));
    await waitFor(() =>
      expect(composeBackgroundPng).toHaveBeenCalledWith(pixels, expect.objectContaining({ shadow: true, corner_radius: 24 }))
    );
    fireEvent.click(screen.getByRole("button", { name: "Save brand preset" }));
    expect(JSON.parse(localStorage.getItem(BRAND_STORAGE_KEY) ?? "{}")).toMatchObject({ shadow: true, cornerRadius: 24 });
    first.unmount();
    render(<ImageWorkbench />);
    expect(screen.getByRole("checkbox", { name: "Drop shadow" })).toBeChecked();
    expect(screen.getByLabelText("Corner radius")).toHaveValue("24");
  });

  it("offers added wallpaper gradients and sends the blurred-capture paint to Rust", async () => {
    render(<ImageWorkbench />);
    expect(screen.getByRole("button", { name: "Sunset" })).toHaveAttribute("aria-pressed", "false");
    expect(screen.getByRole("button", { name: "Aurora" })).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Sunset" }));
    expect(screen.getByRole("button", { name: "Sunset" })).toHaveAttribute("aria-pressed", "true");
    fireEvent.change(screen.getByLabelText("PNG file"), { target: { files: [fakePng()] } });
    await waitFor(() => expect(screen.getByRole("button", { name: "Add padded background" })).toBeEnabled());
    fireEvent.click(screen.getByRole("button", { name: "Add padded background" }));
    await waitFor(() =>
      expect(composeBackgroundPng).toHaveBeenLastCalledWith(
        pixels,
        expect.objectContaining({ paint: { Gradient: { start: { r: 245, g: 128, b: 80, a: 255 }, end: { r: 120, g: 48, b: 140, a: 255 }, angle_degrees: 135 } } })
      )
    );
    fireEvent.click(screen.getByRole("button", { name: "Blurred capture" }));
    fireEvent.click(screen.getByRole("button", { name: "Add padded background" }));
    await waitFor(() =>
      expect(composeBackgroundPng).toHaveBeenLastCalledWith(
        [5, 6, 7, 8],
        expect.objectContaining({ paint: { BlurredSource: { radius: 24 } } })
      )
    );
    expect(screen.getByRole("status")).toHaveTextContent("Blurred capture padded background");
  });

  it("validates, applies and persists a custom solid background color", async () => {
    const first = render(<ImageWorkbench />);
    const colorInput = screen.getByLabelText("Custom background color");
    fireEvent.change(colorInput, { target: { value: "red" } });
    fireEvent.click(screen.getByRole("button", { name: "Apply custom color" }));
    expect(screen.getByRole("status")).toHaveTextContent("six-digit hex color");
    fireEvent.change(colorInput, { target: { value: "#123abc" } });
    fireEvent.click(screen.getByRole("button", { name: "Apply custom color" }));
    expect(screen.getByRole("status")).toHaveTextContent("Custom background #123abc selected");
    expect(screen.getByLabelText("Custom background swatch")).toHaveStyle({ background: "rgb(18, 58, 188)" });
    fireEvent.change(screen.getByLabelText("PNG file"), { target: { files: [fakePng()] } });
    await waitFor(() => expect(screen.getByRole("button", { name: "Add padded background" })).toBeEnabled());
    fireEvent.click(screen.getByRole("button", { name: "Add padded background" }));
    await waitFor(() =>
      expect(composeBackgroundPng).toHaveBeenCalledWith(pixels, expect.objectContaining({ paint: { Solid: { r: 18, g: 58, b: 188, a: 255 } } }))
    );
    expect(screen.queryByRole("group", { name: "Recent backgrounds" })).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Save brand preset" }));
    expect(JSON.parse(localStorage.getItem(BRAND_STORAGE_KEY) ?? "{}")).toMatchObject({
      backgroundId: "custom",
      customBackground: { r: 18, g: 58, b: 188, a: 255 }
    });
    first.unmount();
    render(<ImageWorkbench />);
    expect(screen.getByLabelText("Custom background color")).toHaveValue("#123abc");
    expect(screen.getByLabelText("Custom background swatch")).toHaveStyle({ background: "rgb(18, 58, 188)" });
  });

  it("uploads a background PNG, sends it through native composition and refuses preset persistence", async () => {
    render(<ImageWorkbench />);
    const upload = screen.getByLabelText("Upload background PNG");
    fireEvent.change(upload, { target: { files: [fakePng("bad.gif", "image/gif")] } });
    expect(screen.getByRole("status")).toHaveTextContent("Uploaded backgrounds must be PNG captures");
    fireEvent.change(upload, { target: { files: [fakePng("wall.png")] } });
    await waitFor(() => expect(screen.getByRole("status")).toHaveTextContent("Uploaded background “wall.png” selected"));
    expect(screen.getByRole("button", { name: "Uploaded background" })).toHaveAttribute("aria-pressed", "true");
    fireEvent.change(screen.getByLabelText("PNG file"), { target: { files: [fakePng("shot.png")] } });
    await waitFor(() => expect(screen.getByRole("button", { name: "Add padded background" })).toBeEnabled());
    fireEvent.click(screen.getByRole("button", { name: "Add padded background" }));
    await waitFor(() =>
      expect(composeBackgroundPng).toHaveBeenCalledWith(pixels, expect.objectContaining({ paint: "UploadedBackground" }), pixels)
    );
    expect(screen.getByRole("status")).toHaveTextContent("24 px Uploaded wall.png padded background");
    expect(screen.queryByRole("group", { name: "Recent backgrounds" })).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Save brand preset" }));
    expect(screen.getByRole("status")).toHaveTextContent("Uploaded backgrounds are not stored in brand presets");
    expect(localStorage.getItem(BRAND_STORAGE_KEY)).toBeNull();
  });
});
