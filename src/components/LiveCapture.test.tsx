import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import LiveCapture from "./LiveCapture";
import { captureDisplayPng } from "../lib/bridge";

vi.mock("../lib/bridge", () => ({ captureDisplayPng: vi.fn() }));

describe("LiveCapture", () => {
  beforeEach(() => {
    vi.mocked(captureDisplayPng).mockReset().mockResolvedValue(new Uint8Array([137, 80, 78, 71, 13, 10, 26, 10]).buffer);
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
    expect(captureDisplayPng).toHaveBeenLastCalledWith(undefined, false, false);
    expect(screen.getByText("Measured locally: 80 ms")).toBeInTheDocument();
    expect(screen.getByRole("img", { name: "Latest desktop capture" })).toBeInTheDocument();
    expect(screen.getByRole("checkbox", { name: "Include mouse cursor" })).toBeEnabled();
    fireEvent.click(screen.getByRole("checkbox", { name: "Include mouse cursor" }));
    fireEvent.click(screen.getByRole("button", { name: "Capture fullscreen" }));
    await waitFor(() => expect(captureDisplayPng).toHaveBeenLastCalledWith(undefined, true, false));
    expect(captureDisplayPng).toHaveBeenCalledTimes(2);
  });

  it("reports capture failures without claiming success", async () => {
    vi.mocked(captureDisplayPng).mockRejectedValueOnce(new Error("device unavailable"));
    render(<LiveCapture />);
    fireEvent.click(screen.getByRole("button", { name: "Capture fullscreen" }));
    await waitFor(() => expect(screen.getByText("Capture failed: device unavailable")).toBeInTheDocument());
    expect(screen.getByText("No real capture loaded yet.")).toBeInTheDocument();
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
    await waitFor(() => expect(screen.getByText("Capture failed: captured image could not be decoded")).toBeInTheDocument());
    expect(screen.queryByRole("img", { name: "Latest desktop capture" })).not.toBeInTheDocument();
    expect(screen.queryByText(/Measured locally/)).not.toBeInTheDocument();
    expect(screen.getByText("No real capture loaded yet.")).toBeInTheDocument();
  });

  it("forwards the hide desktop icons choice to the real capture command", async () => {
    render(<LiveCapture verifyImage={vi.fn().mockResolvedValue(undefined)} />);
    const hideIcons = screen.getByRole("checkbox", { name: "Hide desktop icons" });
    expect(hideIcons).not.toBeChecked();
    fireEvent.click(hideIcons);
    fireEvent.click(screen.getByRole("button", { name: "Capture fullscreen" }));
    await waitFor(() => expect(captureDisplayPng).toHaveBeenLastCalledWith(undefined, false, true));
  });
});
