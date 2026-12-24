import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import LiveCapture from "./LiveCapture";
import { captureAsset, readCapturePng, retryCapture, copyCapture, saveCapture, beginAreaCapture } from "../lib/bridge";

vi.mock("../lib/bridge", () => ({ captureAsset: vi.fn(), readCapturePng: vi.fn(), retryCapture: vi.fn(), copyCapture: vi.fn(), saveCapture: vi.fn(), onAction: async () => () => {}, onAreaResult: async () => () => {}, beginAreaCapture: vi.fn() }));

describe("LiveCapture", () => {
  beforeEach(() => {
    vi.mocked(captureAsset).mockReset().mockResolvedValue({
      assetId: "cap-1", rawHash: "raw", outputHash: "out", width: 1920, height: 1080, format: "image/png"
    });
    vi.mocked(readCapturePng).mockReset().mockResolvedValue(new Uint8Array([137, 80, 78, 71, 13, 10, 26, 10]).buffer);
  });

  it("captures the real display, forwards cursor choice and records latency locally", async () => {
    const clock = vi.fn().mockReturnValueOnce(100).mockReturnValueOnce(180)
      .mockReturnValueOnce(200).mockReturnValueOnce(220);
    const verifyImage = vi.fn().mockResolvedValue(undefined);
    render(<LiveCapture clock={clock} verifyImage={verifyImage} />);
    expect(screen.getByRole("checkbox", { name: "Include mouse cursor" })).not.toBeChecked();
    fireEvent.click(screen.getByRole("button", { name: "Capture fullscreen" }));
    expect(screen.getByRole("checkbox", { name: "Include mouse cursor" })).toBeDisabled();
    await waitFor(() => expect(screen.getByText("Captured in 80 ms.")).toBeInTheDocument());
    expect(captureAsset).toHaveBeenLastCalledWith(undefined, false, false);
    expect(screen.getByRole("img", { name: "Latest desktop capture" })).toBeInTheDocument();
    expect(readCapturePng).toHaveBeenLastCalledWith("out");
    expect(screen.getByText("Saved locally · 1920 × 1080")).toBeInTheDocument();
    expect(screen.getByRole("checkbox", { name: "Include mouse cursor" })).toBeEnabled();
    fireEvent.click(screen.getByRole("checkbox", { name: "Include mouse cursor" }));
    fireEvent.click(screen.getByRole("button", { name: "Capture fullscreen" }));
    await waitFor(() => expect(captureAsset).toHaveBeenLastCalledWith(undefined, true, false));
    expect(captureAsset).toHaveBeenCalledTimes(2);
  });

  it("reports capture failures without claiming success", async () => {
    vi.mocked(captureAsset).mockRejectedValueOnce(new Error("device unavailable"));
    render(<LiveCapture />);
    fireEvent.click(screen.getByRole("button", { name: "Capture fullscreen" }));
    await waitFor(() => expect(screen.getByText("Capture failed: device unavailable")).toBeInTheDocument());
    expect(screen.getByText("No capture yet.")).toBeInTheDocument();
    expect(screen.queryByText(/Measured locally/)).not.toBeInTheDocument();
  });

  it("warns when capture exceeds the latency target", async () => {
    const clock = vi.fn().mockReturnValueOnce(1000).mockReturnValueOnce(2600);
    render(<LiveCapture clock={clock} verifyImage={vi.fn().mockResolvedValue(undefined)} />);
    fireEvent.click(screen.getByRole("button", { name: "Capture fullscreen" }));
    await waitFor(() => expect(screen.getByText(/above the 1500 ms target/)).toBeInTheDocument());
  });

  it("does not report success when the captured PNG cannot be decoded and shown", async () => {
    const verifyImage = vi.fn().mockRejectedValue(new Error("captured image could not be decoded"));
    render(<LiveCapture verifyImage={verifyImage} />);
    fireEvent.click(screen.getByRole("button", { name: "Capture fullscreen" }));
    await waitFor(() => expect(screen.getByText("Capture saved, but the preview failed: captured image could not be decoded")).toBeInTheDocument());
    expect(screen.queryByText(/Capture failed/)).not.toBeInTheDocument();
    expect(screen.getByText("Saved locally · 1920 × 1080")).toBeInTheDocument();
    expect(screen.queryByRole("img", { name: "Latest desktop capture" })).not.toBeInTheDocument();
    expect(screen.queryByText(/Measured locally/)).not.toBeInTheDocument();
    expect(screen.getByText("No capture yet.")).toBeInTheDocument();
  });

  it("forwards the hide desktop icons choice to the real capture command", async () => {
    render(<LiveCapture verifyImage={vi.fn().mockResolvedValue(undefined)} />);
    const hideIcons = screen.getByRole("checkbox", { name: "Hide desktop icons" });
    expect(hideIcons).not.toBeChecked();
    fireEvent.click(hideIcons);
    fireEvent.click(screen.getByRole("button", { name: "Capture fullscreen" }));
    await waitFor(() => expect(captureAsset).toHaveBeenLastCalledWith(undefined, false, true));
  });

  it("captures when the shortcut or tray asks for a fullscreen capture", async () => {
    let fire: (id: string) => void = () => {};
    const subscribe = vi.fn(async (handler: (id: string) => void) => {
      fire = handler;
      return () => {};
    });
    render(<LiveCapture subscribe={subscribe} verifyImage={vi.fn().mockResolvedValue(undefined)} />);
    await act(async () => {});
    await act(async () => fire("settings.open"));
    expect(captureAsset).not.toHaveBeenCalled();
    await act(async () => fire("capture.fullscreen"));
    expect(captureAsset).toHaveBeenCalledTimes(1);
  });

  it("offers to retry processing when the pixels were saved", async () => {
    const raw = { rawHash: "raw", width: 1920, height: 1080 };
    vi.mocked(captureAsset).mockRejectedValueOnce({ message: "disk full", raw });
    vi.mocked(retryCapture).mockResolvedValue({
      assetId: "cap-2", rawHash: "raw", outputHash: "out", width: 1920, height: 1080, format: "image/png"
    });
    render(<LiveCapture verifyImage={vi.fn().mockResolvedValue(undefined)} />);
    fireEvent.click(screen.getByRole("button", { name: "Capture fullscreen" }));
    await waitFor(() => expect(screen.getByText(/disk full/)).toBeInTheDocument());
    fireEvent.click(screen.getByRole("button", { name: "Retry processing" }));
    await waitFor(() => expect(screen.getByRole("img", { name: "Latest desktop capture" })).toBeInTheDocument());
    expect(retryCapture).toHaveBeenCalledWith(raw);
    expect(captureAsset).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole("button", { name: "Retry processing" })).not.toBeInTheDocument();
  });

  it("copies and saves the capture, reporting each result", async () => {
    vi.mocked(copyCapture).mockResolvedValue(undefined);
    vi.mocked(saveCapture).mockRejectedValueOnce("folder is read-only").mockResolvedValue("C:/Pictures/Owl/Owl.png");
    render(<LiveCapture verifyImage={vi.fn().mockResolvedValue(undefined)} />);
    expect(screen.queryByRole("button", { name: "Copy" })).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Capture fullscreen" }));
    fireEvent.click(await screen.findByRole("button", { name: "Copy" }));
    await waitFor(() => expect(screen.getByText("Copied to the clipboard.")).toBeInTheDocument());
    expect(copyCapture).toHaveBeenCalledWith("out");
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(screen.getByText("Save failed: folder is read-only")).toBeInTheDocument());
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(screen.getByText("Saved to C:/Pictures/Owl/Owl.png")).toBeInTheDocument());
  });

  it("opens area selection and shows the result when it arrives", async () => {
    let deliver: (asset: Awaited<ReturnType<typeof captureAsset>>) => void = () => {};
    const subscribeArea = vi.fn(async (captured: typeof deliver) => {
      deliver = captured;
      return () => {};
    });
    render(<LiveCapture mode="area" subscribeArea={subscribeArea} verifyImage={vi.fn().mockResolvedValue(undefined)} />);
    fireEvent.click(screen.getByRole("button", { name: "Capture area" }));
    expect(beginAreaCapture).toHaveBeenCalledWith(false, false);
    await act(async () => deliver({ assetId: "a", rawHash: "r", outputHash: "o", width: 300, height: 200, format: "image/png" }));
    await waitFor(() => expect(screen.getByText("Saved locally · 300 × 200")).toBeInTheDocument());
    expect(captureAsset).not.toHaveBeenCalled();
  });
});
