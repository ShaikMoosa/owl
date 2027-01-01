import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import OpenImage from "./OpenImage";
import { beginAreaCapture, openFile } from "../lib/bridge";

vi.mock("../lib/bridge", () => ({ openFile: vi.fn(), beginAreaCapture: vi.fn(async () => {}) }));

const picture = () => new File([new Uint8Array([137, 80, 78, 71])], "shot.png", { type: "image/png" });
const zone = () => screen.getByRole("region", { name: "Open an image" });

describe("OpenImage", () => {
  beforeEach(() => {
    vi.mocked(openFile).mockReset().mockResolvedValue(undefined);
  });

  it("opens a chosen, dropped or pasted file in Annotate", async () => {
    render(<OpenImage />);
    fireEvent.change(screen.getByLabelText("Image file"), { target: { files: [picture()] } });
    await waitFor(() => expect(openFile).toHaveBeenCalledTimes(1));
    fireEvent.drop(zone(), { dataTransfer: { files: [picture()] } });
    await waitFor(() => expect(openFile).toHaveBeenCalledTimes(2));
    fireEvent.paste(window, { clipboardData: { files: [picture()] } });
    await waitFor(() => expect(openFile).toHaveBeenCalledTimes(3));
    const [bytes, name] = vi.mocked(openFile).mock.calls[0];
    expect([bytes.byteLength, name]).toEqual([4, "shot.png"]);
  });

  it("says why something could not be opened", async () => {
    vi.mocked(openFile).mockRejectedValueOnce("Owl can open PNG, JPEG and WebP images.");
    render(<OpenImage />);
    fireEvent.drop(zone(), { dataTransfer: { files: [picture()] } });
    expect(await screen.findByRole("alert")).toHaveTextContent("PNG, JPEG and WebP");
  });

  it("ignores a paste that has no file in it", () => {
    render(<OpenImage />);
    fireEvent.paste(window, { clipboardData: { files: [] } });
    expect(openFile).not.toHaveBeenCalled();
  });

  it("can start an area capture instead", () => {
    render(<OpenImage />);
    fireEvent.click(screen.getByRole("button", { name: "Capture area" }));
    expect(beginAreaCapture).toHaveBeenCalled();
  });
});
