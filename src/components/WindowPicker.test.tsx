import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import AreaOverlay from "./AreaOverlay";
import { areaBackdrop, areaWindows, captureAreaWindow, finishAreaCapture } from "../lib/bridge";
import type { WindowChoice } from "../lib/bridge";

vi.mock("../lib/bridge", () => ({
  areaBackdrop: vi.fn(() => new Promise(() => {})),
  finishAreaCapture: vi.fn(),
  readAreaText: vi.fn(),
  copyText: vi.fn(async () => {}),
  areaNotice: vi.fn(async () => null),
  areaWindows: vi.fn(),
  captureAreaWindow: vi.fn()
}));

const HINT = "Click to capture window · Space for area · Tab to cycle · Esc to cancel";

/** Front first, as the backend lists them. */
const WINDOWS: WindowChoice[] = [
  { id: 2, title: "Notes", x: 300, y: 300, width: 600, height: 450, icon: null },
  { id: 5, title: "Browser", x: 0, y: 0, width: 1920, height: 1032, icon: [137, 80, 78, 71] }
];

const surface = () => screen.getByRole("application");
const picker = () => screen.getByTestId("window-picker");
const badge = () => screen.queryByTestId("window-badge");
const at = (clientX: number, clientY: number) => ({ button: 0, clientX, clientY });
const key = (name: string, held: Partial<KeyboardEventInit> = {}) => fireEvent.keyDown(window, { key: name, ...held });
const captured = () => vi.mocked(captureAreaWindow).mock.calls.map(([id]) => id);

/** A 1920×1080 display shown at 150%, so 1280×720 CSS pixels. */
async function open(mode: "window" | "all" | "text" | "capture" = "window") {
  vi.mocked(areaBackdrop).mockResolvedValueOnce(new ArrayBuffer(8));
  const view = render(<AreaOverlay mode={mode} />);
  const image = await waitFor(() => {
    const found = view.container.querySelector("img[alt='']");
    expect(found).not.toBeNull();
    return found!;
  });
  for (const [name, value] of Object.entries({ naturalWidth: 1920, naturalHeight: 1080, clientWidth: 1280, clientHeight: 720 })) {
    Object.defineProperty(image, name, { value });
  }
  await act(async () => { fireEvent.load(image); });
  return view;
}

describe("picking a window", () => {
  beforeEach(() => {
    vi.mocked(areaWindows).mockReset().mockResolvedValue(WINDOWS);
    vi.mocked(captureAreaWindow).mockReset().mockResolvedValue(undefined);
    vi.mocked(finishAreaCapture).mockReset();
    URL.createObjectURL = vi.fn(() => "blob:test");
    URL.revokeObjectURL = vi.fn();
  });

  it("highlights the window under the pointer, with its name and size", async () => {
    await open();
    expect(screen.getByText(HINT)).toBeInTheDocument();
    expect(badge()).toBeNull();
    // (300, 300) on screen is (450, 450) in the display's pixels: inside Notes.
    fireEvent.pointerMove(picker(), at(300, 300));
    expect(badge()).toHaveTextContent("Notes");
    expect(badge()).toHaveTextContent("600 × 450");
    fireEvent.pointerMove(picker(), at(10, 10));
    expect(badge()).toHaveTextContent("Browser");
    // Below the front window's lower edge and the taller one's: nothing there.
    fireEvent.pointerMove(picker(), at(10, 710));
    expect(badge()).toBeNull();
  });

  it("captures the window that is clicked", async () => {
    await open();
    await act(async () => { fireEvent.click(picker(), at(300, 300)); });
    expect(captured()).toEqual([2]);
    expect(finishAreaCapture).not.toHaveBeenCalled();
  });

  it("takes one pick at a time", async () => {
    vi.mocked(captureAreaWindow).mockReturnValue(new Promise(() => {}));
    await open();
    fireEvent.click(picker(), at(300, 300));
    fireEvent.click(picker(), at(10, 10));
    expect(captured()).toEqual([2]);
  });

  it("cycles through every window with Tab and captures with Enter", async () => {
    await open();
    key("Tab");
    expect(badge()).toHaveTextContent("Notes");
    key("Tab");
    expect(badge()).toHaveTextContent("Browser");
    key("Tab");
    expect(badge()).toHaveTextContent("Notes");
    key("Tab", { shiftKey: true });
    expect(badge()).toHaveTextContent("Browser");
    await act(async () => { key("Enter"); });
    expect(captured()).toEqual([5]);
  });

  it("goes to area selection on Space, and back", async () => {
    await open();
    key(" ");
    expect(screen.queryByText(HINT)).toBeNull();
    fireEvent.pointerDown(surface(), at(10, 20));
    fireEvent.pointerMove(surface(), at(110, 70));
    fireEvent.pointerUp(surface(), at(110, 70));
    expect(screen.getByRole("spinbutton", { name: "Width" })).toHaveValue(150);
    key(" ");
    expect(screen.getByText(HINT)).toBeInTheDocument();
    expect(screen.queryByRole("spinbutton", { name: "Width" })).toBeNull();
  });

  it("keeps Space for text selection when the overlay reads text", async () => {
    await open("text");
    key(" ");
    expect(screen.queryByText(HINT)).toBeNull();
  });

  it("stays open and says so when the window has closed", async () => {
    vi.mocked(captureAreaWindow).mockRejectedValueOnce("That window has closed");
    await open();
    await act(async () => { fireEvent.click(picker(), at(300, 300)); });
    expect(screen.getByRole("alert")).toHaveTextContent("That window has closed");
    // It is no longer offered: the same point now finds the one behind.
    fireEvent.pointerMove(picker(), at(300, 300));
    expect(badge()).toHaveTextContent("Browser");
    await act(async () => { fireEvent.click(picker(), at(300, 300)); });
    expect(captured()).toEqual([2, 5]);
    expect(finishAreaCapture).not.toHaveBeenCalled();
  });

  it("cancels with Escape", async () => {
    await open();
    key("Escape");
    expect(finishAreaCapture).toHaveBeenCalledWith(null);
  });

  it("says when there is no window to pick", async () => {
    vi.mocked(areaWindows).mockResolvedValue([]);
    await open();
    expect(screen.getByRole("status")).toHaveTextContent("No windows to capture on this display");
  });

  it("says the list could not be read, not that it is empty", async () => {
    vi.mocked(areaWindows).mockRejectedValue("window list task failed");
    await open();
    expect(screen.getByRole("alert")).toHaveTextContent("Could not list the windows. Press Space to select an area.");
    expect(screen.queryByRole("status")).toBeNull();
  });

  it("is reached from the All-In-One bar, and left the same way", async () => {
    await open("all");
    const button = (name: string) => screen.getByRole("button", { name });
    await act(async () => { fireEvent.click(button("Window")); });
    expect(screen.getByText(HINT)).toBeInTheDocument();
    expect(button("Window")).toHaveAttribute("aria-pressed", "true");
    fireEvent.click(button("Area"));
    expect(screen.queryByText(HINT)).toBeNull();
    expect(button("Area")).toHaveAttribute("aria-pressed", "true");
  });
});
