import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import LiveCapture from "./LiveCapture";
import { captureAsset, readCapturePng, retryCapture, copyCapture, saveCapture, beginAreaCapture, capturePreviousArea, openEditor, beginTextCapture, readCaptureText, beginAllInOne, beginWindowCapture } from "../lib/bridge";

vi.mock("../lib/bridge", () => ({ captureAsset: vi.fn(), readCapturePng: vi.fn(), retryCapture: vi.fn(), copyCapture: vi.fn(), saveCapture: vi.fn(), onAction: async () => () => {}, onAreaResult: async () => () => {}, onHistoryFailed: async () => () => {}, beginAreaCapture: vi.fn(), beginAllInOne: vi.fn(async () => {}), beginWindowCapture: vi.fn(async () => {}), capturePreviousArea: vi.fn(), openEditor: vi.fn(), beginTextCapture: vi.fn(), readCaptureText: vi.fn(), copyText: vi.fn(), showWindow: vi.fn(async () => {}) }));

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

  it("opens the capture in the Annotate editor, and says when it cannot", async () => {
    vi.mocked(openEditor).mockReset().mockResolvedValueOnce(undefined).mockRejectedValueOnce("no window");
    render(<LiveCapture verifyImage={vi.fn().mockResolvedValue(undefined)} />);
    fireEvent.click(screen.getByRole("button", { name: "Capture fullscreen" }));
    fireEvent.click(await screen.findByRole("button", { name: "Annotate" }));
    expect(openEditor).toHaveBeenCalledWith("out");
    fireEvent.click(screen.getByRole("button", { name: "Annotate" }));
    await waitFor(() => expect(screen.getByText("Annotate failed: no window")).toBeInTheDocument());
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

  it("shows the window once a shortcut capture is taken, before drawing the preview", async () => {
    let fire: (id: string) => void = () => {};
    const subscribe = vi.fn(async (handler: (id: string) => void) => {
      fire = handler;
      return () => {};
    });
    const order: string[] = [];
    vi.mocked(captureAsset).mockImplementation(async () => {
      order.push("capture");
      return { assetId: "a", rawHash: "r", outputHash: "o", width: 3, height: 2, format: "image/png" };
    });
    const reveal = vi.fn(async () => void order.push("reveal"));
    const verifyImage = vi.fn(async () => void order.push("preview"));
    render(<LiveCapture subscribe={subscribe} reveal={reveal} verifyImage={verifyImage} />);
    await act(async () => {});
    await act(async () => fire("capture.fullscreen"));
    await waitFor(() => expect(order).toEqual(["capture", "reveal", "preview"]));
  });

  it("leaves the window alone for a capture started with the button", async () => {
    const reveal = vi.fn(async () => {});
    render(<LiveCapture reveal={reveal} verifyImage={vi.fn().mockResolvedValue(undefined)} />);
    fireEvent.click(screen.getByRole("button", { name: "Capture fullscreen" }));
    await screen.findByRole("img", { name: "Latest desktop capture" });
    expect(reveal).not.toHaveBeenCalled();
  });

  it("shows an area result that arrives while another capture is processing", async () => {
    let deliver: (asset: Awaited<ReturnType<typeof captureAsset>>) => void = () => {};
    const subscribeArea = vi.fn(async (captured: typeof deliver) => {
      deliver = captured;
      return () => {};
    });
    let finishPreview: () => void = () => {};
    const verifyImage = vi.fn()
      .mockImplementationOnce(() => new Promise<void>((resolve) => { finishPreview = resolve; }))
      .mockResolvedValue(undefined);
    render(<LiveCapture subscribeArea={subscribeArea} verifyImage={verifyImage} />);
    fireEvent.click(screen.getByRole("button", { name: "Capture fullscreen" }));
    await waitFor(() => expect(verifyImage).toHaveBeenCalledTimes(1));
    await act(async () => deliver({ assetId: "b", rawHash: "r2", outputHash: "o2", width: 300, height: 200, format: "image/png" }));
    await act(async () => finishPreview());
    await waitFor(() => expect(screen.getByText("Saved locally · 300 × 200")).toBeInTheDocument());
    expect(readCapturePng).toHaveBeenLastCalledWith("o2");
  });

  it("says when a capture could not be added to History", async () => {
    let report: (message: string) => void = () => {};
    const subscribeHistory = async (handler: (message: string) => void) => {
      report = handler;
      return () => {};
    };
    render(<LiveCapture subscribeHistory={subscribeHistory} verifyImage={async () => {}} />);
    await act(async () => report("the history database is damaged"));
    expect(screen.getByRole("alert")).toHaveTextContent("Not added to History: the history database is damaged");
    fireEvent.click(screen.getByRole("button", { name: "Capture fullscreen" }));
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    await act(async () => {});
  });
});


describe("LiveCapture previous area", () => {
  beforeEach(() => vi.mocked(capturePreviousArea).mockReset().mockResolvedValue(undefined));

  it("repeats the last area from the button, with the same options", async () => {
    render(<LiveCapture mode="area" />);
    fireEvent.click(screen.getByRole("button", { name: "Previous area" }));
    await waitFor(() => expect(capturePreviousArea).toHaveBeenCalledWith(false, false));
  });

  it("repeats it when the tray asks, and reports a failure", async () => {
    let ask: (id: string) => void = () => {};
    const subscribe = vi.fn(async (handler: (id: string) => void) => {
      ask = handler;
      return () => {};
    });
    vi.mocked(capturePreviousArea).mockRejectedValueOnce(new Error("no display is under the cursor"));
    render(<LiveCapture subscribe={subscribe} />);
    await act(async () => ask("capture.previous_area"));
    expect(screen.getByText("Capture failed: no display is under the cursor")).toBeInTheDocument();
  });

  it("captures text from the button, or by shortcut without changing the screen shown", async () => {
    let act_: (id: string) => void = () => {};
    const subscribe = vi.fn(async (handler: (id: string) => void) => {
      act_ = handler;
      return () => {};
    });
    const onRequested = vi.fn();
    render(<LiveCapture mode="text" subscribe={subscribe} onRequested={onRequested} />);
    fireEvent.click(screen.getByRole("button", { name: "Capture text" }));
    expect(beginTextCapture).toHaveBeenCalledTimes(1);
    act(() => act_("capture.text"));
    expect(beginTextCapture).toHaveBeenCalledTimes(2);
    expect(onRequested).not.toHaveBeenCalled();
  });

  it("copies the text of a finished capture", async () => {
    URL.createObjectURL = vi.fn(() => "blob:test");
    vi.mocked(readCaptureText).mockResolvedValue({
      text: "Priya Nair", lines: [{ text: "Priya Nair", bounds: { x: 0, y: 0, width: 9, height: 9 }, confidence: null }],
      language: "en-GB", links: [], copyError: null
    });
    render(<LiveCapture verifyImage={vi.fn().mockResolvedValue(undefined)} />);
    fireEvent.click(screen.getByRole("button", { name: "Capture fullscreen" }));
    fireEvent.click(await screen.findByRole("button", { name: "Copy text" }));
    expect(await screen.findByText("Text copied to clipboard")).toBeInTheDocument();
    expect(readCaptureText).toHaveBeenCalledWith("out");
    fireEvent.click(screen.getByRole("button", { name: "Close" }));
    expect(screen.queryByText("Text copied to clipboard")).not.toBeInTheDocument();
  });
});

describe("LiveCapture All-In-One", () => {
  it("opens the overlay with the mode bar when it is asked for", async () => {
    let ask: (id: string) => void = () => {};
    const subscribe = vi.fn(async (handler: (id: string) => void) => {
      ask = handler;
      return () => {};
    });
    const onRequested = vi.fn();
    render(<LiveCapture subscribe={subscribe} onRequested={onRequested} />);
    await waitFor(() => expect(subscribe).toHaveBeenCalled());
    act(() => ask("capture.all_in_one"));
    expect(beginAllInOne).toHaveBeenCalledWith(false, false);
    expect(onRequested).toHaveBeenCalled();
  });
});

describe("LiveCapture window", () => {
  it("opens the window picker from its button and from a shortcut", async () => {
    let ask: (id: string) => void = () => {};
    const subscribe = vi.fn(async (handler: (id: string) => void) => {
      ask = handler;
      return () => {};
    });
    const onRequested = vi.fn();
    vi.mocked(beginWindowCapture).mockClear();
    render(<LiveCapture mode="window" subscribe={subscribe} onRequested={onRequested} />);
    fireEvent.click(screen.getByRole("button", { name: "Capture window" }));
    expect(beginWindowCapture).toHaveBeenCalledWith(false, false);
    await waitFor(() => expect(subscribe).toHaveBeenCalled());
    act(() => ask("capture.window"));
    expect(beginWindowCapture).toHaveBeenCalledTimes(2);
    expect(onRequested).toHaveBeenCalled();
    expect(captureAsset).not.toHaveBeenCalled();
  });
});

describe("LiveCapture window options", () => {
  it("does not offer the cursor, which a window's own picture never has", () => {
    vi.mocked(beginWindowCapture).mockClear();
    const view = render(<LiveCapture mode="fullscreen" />);
    fireEvent.click(screen.getByRole("checkbox", { name: "Include mouse cursor" }));
    view.rerender(<LiveCapture mode="window" />);
    expect(screen.getByRole("checkbox", { name: "Include mouse cursor" })).toBeDisabled();
    fireEvent.click(screen.getByRole("button", { name: "Capture window" }));
    expect(beginWindowCapture).toHaveBeenCalledWith(false, false);
  });
});
