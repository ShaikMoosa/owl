import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import ImageWorkbench from "./ImageWorkbench";
import { composeBackgroundPng, transformPng } from "../lib/bridge";

vi.mock("../lib/bridge", () => ({
  transformPng: vi.fn(),
  composeBackgroundPng: vi.fn()
}));

const pixels = [137, 80, 78, 71, 13, 10, 26, 10];
function fakePng(name = "shot.png", type = "image/png"): File {
  return {
    name,
    type,
    arrayBuffer: async () => new Uint8Array(pixels).buffer
  } as unknown as File;
}

describe("ImageWorkbench", () => {
  beforeEach(() => {
    vi.mocked(transformPng).mockReset().mockResolvedValue([1, 2, 3, 4]);
    vi.mocked(composeBackgroundPng).mockReset().mockResolvedValue([5, 6, 7, 8]);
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
});
