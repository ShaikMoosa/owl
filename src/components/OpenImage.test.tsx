import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import OpenImage from "./OpenImage";
import { beginAreaCapture, importImage, openEditor } from "../lib/bridge";

vi.mock("../lib/bridge", () => ({ importImage: vi.fn(), openEditor: vi.fn(async () => {}), beginAreaCapture: vi.fn(async () => {}) }));

const picture = () => new File([new Uint8Array([137, 80, 78, 71])], "shot.png", { type: "image/png" });
const zone = () => screen.getByRole("region", { name: "Open an image" });

describe("OpenImage", () => {
  beforeEach(() => {
    vi.mocked(openEditor).mockClear();
    vi.mocked(importImage).mockReset().mockResolvedValue({
      assetId: "cap-1", rawHash: "raw", outputHash: "out", width: 3, height: 2, format: "image/png"
    });
  });

  it("opens a chosen, dropped or pasted picture in Annotate", async () => {
    render(<OpenImage />);
    fireEvent.change(screen.getByLabelText("Image file"), { target: { files: [picture()] } });
    await waitFor(() => expect(openEditor).toHaveBeenCalledWith("out"));
    fireEvent.drop(zone(), { dataTransfer: { files: [picture()] } });
    await waitFor(() => expect(openEditor).toHaveBeenCalledTimes(2));
    fireEvent.paste(window, { clipboardData: { files: [picture()] } });
    await waitFor(() => expect(openEditor).toHaveBeenCalledTimes(3));
    expect(vi.mocked(importImage).mock.calls[0][0].byteLength).toBe(4);
  });

  it("says why something could not be opened", async () => {
    vi.mocked(importImage).mockRejectedValueOnce("Owl can open PNG, JPEG and WebP images.");
    render(<OpenImage />);
    fireEvent.drop(zone(), { dataTransfer: { files: [picture()] } });
    expect(await screen.findByRole("alert")).toHaveTextContent("PNG, JPEG and WebP");
    expect(openEditor).not.toHaveBeenCalled();
  });

  it("ignores a paste that has no file in it", () => {
    render(<OpenImage />);
    fireEvent.paste(window, { clipboardData: { files: [] } });
    expect(importImage).not.toHaveBeenCalled();
  });

  it("can start an area capture instead", () => {
    render(<OpenImage />);
    fireEvent.click(screen.getByRole("button", { name: "Capture area" }));
    expect(beginAreaCapture).toHaveBeenCalled();
  });
});
