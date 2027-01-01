import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import AreaOverlay from "./AreaOverlay";
import { areaBackdrop, areaNotice, copyText, finishAreaCapture, readAreaText } from "../lib/bridge";
import type { TextResult } from "../lib/bridge";

vi.mock("../lib/bridge", () => ({
  areaBackdrop: vi.fn(() => new Promise(() => {})),
  finishAreaCapture: vi.fn(),
  readAreaText: vi.fn(),
  copyText: vi.fn(async () => {}),
  areaNotice: vi.fn(async () => null)
}));

const surface = () => screen.getByRole("application");
const at = (clientX: number, clientY: number) => ({ button: 0, clientX, clientY });

const found = (text: string, extra: Partial<TextResult> = {}): TextResult => ({
  text,
  lines: text.split("\n").filter(Boolean).map((line, index) =>
    ({ text: line, bounds: { x: 0, y: index * 30, width: 75, height: 15 }, confidence: null })),
  language: "en-GB",
  links: [],
  copyError: null,
  ...extra
});

/** A 1920×1080 display shown at 150%, so 1280×720 CSS pixels. */
async function open(mode?: "text" | "all") {
  vi.mocked(areaBackdrop).mockResolvedValueOnce(new ArrayBuffer(8));
  const view = render(<AreaOverlay mode={mode} />);
  const image = await waitFor(() => {
    const found = view.container.querySelector("img");
    expect(found).not.toBeNull();
    return found!;
  });
  for (const [name, value] of Object.entries({ naturalWidth: 1920, naturalHeight: 1080, clientWidth: 1280, clientHeight: 720 })) {
    Object.defineProperty(image, name, { value });
  }
  fireEvent.load(image);
  return view;
}

function drag(from: [number, number], to: [number, number], target: Element = surface()) {
  fireEvent.pointerDown(target, at(...from));
  fireEvent.pointerMove(surface(), at(...to));
  fireEvent.pointerUp(surface(), at(...to));
}

const key = (name: string, held: Partial<KeyboardEventInit> = {}) => fireEvent.keyDown(window, { key: name, ...held });
const chosen = () => vi.mocked(finishAreaCapture).mock.calls.at(-1)?.[0];

describe("AreaOverlay", () => {
  beforeEach(() => {
    vi.mocked(finishAreaCapture).mockReset();
    URL.createObjectURL = vi.fn(() => "blob:test");
    URL.revokeObjectURL = vi.fn();
    HTMLCanvasElement.prototype.getContext = vi.fn(() => ({
      clearRect: vi.fn(),
      drawImage: vi.fn(),
      getImageData: () => ({ data: new Uint8ClampedArray([47, 107, 242, 255]) })
    })) as unknown as HTMLCanvasElement["getContext"];
  });

  it("cancels on Escape and on right-click", () => {
    render(<AreaOverlay />);
    key("Escape");
    fireEvent.contextMenu(surface());
    expect(vi.mocked(finishAreaCapture).mock.calls).toEqual([[null], [null]]);
  });

  it("says why the previous area could not be repeated", async () => {
    vi.mocked(areaNotice).mockResolvedValueOnce("Your last area was on a display that is no longer connected");
    render(<AreaOverlay />);
    expect(await screen.findByRole("status")).toHaveTextContent("no longer connected");
    expect(screen.getByRole("status")).toHaveTextContent("Drag to choose a new area, or press Esc to cancel.");
  });

  it("ignores a click that was not dragged", async () => {
    await open();
    drag([10, 10], [10, 10]);
    key("Enter");
    // Enter with nothing chosen offers an area rather than capturing.
    expect(finishAreaCapture).not.toHaveBeenCalled();
  });

  it("keeps the dragged area until Enter, in the display's own pixels", async () => {
    await open();
    drag([10, 20], [110, 70]);
    expect(finishAreaCapture).not.toHaveBeenCalled();
    expect(screen.getByText("Press Enter to capture · Esc to cancel")).toBeInTheDocument();
    expect(screen.getByRole("spinbutton", { name: "Width" })).toHaveValue(150);
    expect(screen.getByRole("spinbutton", { name: "Height" })).toHaveValue(75);
    key("Enter");
    expect(chosen()).toEqual({ x: 15, y: 30, width: 150, height: 75 });
  });

  it("captures on a double-click inside the area", async () => {
    await open();
    drag([100, 100], [300, 200]);
    fireEvent.doubleClick(surface(), at(150, 150));
    expect(chosen()).toEqual({ x: 150, y: 150, width: 300, height: 150 });
  });

  it("moves the area from inside and resizes it from a handle", async () => {
    const { container } = await open();
    drag([100, 100], [300, 200]);
    drag([200, 150], [210, 160]);
    drag([310, 210], [410, 310], container.querySelector('[data-handle="se"]')!);
    key("Enter");
    expect(chosen()).toEqual({ x: 165, y: 165, width: 450, height: 300 });
  });

  it("can be done with the keyboard alone", async () => {
    await open();
    key("ArrowRight");
    key("ArrowRight", { shiftKey: true });
    key("ArrowDown");
    key("ArrowRight", { ctrlKey: true });
    key("Enter");
    expect(chosen()).toEqual({ x: 490, y: 271, width: 961, height: 540 });
  });

  it("holds a chosen aspect ratio and takes typed sizes", async () => {
    await open();
    fireEvent.change(screen.getByRole("combobox", { name: "Aspect ratio" }), { target: { value: "1" } });
    drag([100, 100], [300, 150]);
    expect(screen.getByRole("spinbutton", { name: "Height" })).toHaveValue(300);
    expect(screen.getByRole("button", { name: "Lock aspect ratio" })).toHaveAttribute("aria-pressed", "true");
    const width = screen.getByRole("spinbutton", { name: "Width" });
    fireEvent.change(width, { target: { value: "400" } });
    fireEvent.keyDown(width, { key: "Enter" });
    expect(finishAreaCapture).not.toHaveBeenCalled();
    key("Enter");
    expect(chosen()).toEqual({ x: 150, y: 150, width: 400, height: 400 });
  });

  it("still captures on Enter after the lock or the ratio list was used", async () => {
    await open();
    drag([100, 100], [400, 300]);
    const lock = screen.getByRole("button", { name: "Lock aspect ratio" });
    lock.focus();
    // Pressed from the keyboard, the button keeps the focus.
    fireEvent.click(lock, { detail: 0 });
    expect(document.activeElement).toBe(lock);
    fireEvent.click(lock, { detail: 1 });
    expect(document.activeElement).toBe(document.body);

    fireEvent.keyDown(screen.getByRole("combobox", { name: "Aspect ratio" }), { key: "Enter" });
    expect(finishAreaCapture).toHaveBeenCalledTimes(1);
  });

  it("magnifies the pixels under the pointer with their position and colour", async () => {
    await open();
    await act(async () => void fireEvent.pointerMove(surface(), at(592, 360)));
    expect(screen.getByText("X 888 Y 540")).toBeInTheDocument();
    expect(screen.getByText("#2F6BF2")).toBeInTheDocument();
    expect(screen.getByText("RGB 47 107 242")).toBeInTheDocument();
    drag([10, 10], [200, 200]);
    expect(screen.queryByText("#2F6BF2")).not.toBeInTheDocument();
  });
});

describe("AreaOverlay reading text", () => {
  beforeEach(() => {
    vi.mocked(finishAreaCapture).mockReset();
    vi.mocked(readAreaText).mockReset().mockResolvedValue(found("Priya Nair\nupgraded to Team"));
    vi.mocked(copyText).mockClear();
    URL.createObjectURL = vi.fn(() => "blob:test");
    URL.revokeObjectURL = vi.fn();
  });

  it("reads the area as soon as it is dragged and shows where the lines are", async () => {
    const { container } = await open("text");
    expect(screen.getByText("Select the text to copy")).toBeInTheDocument();
    drag([10, 20], [110, 70]);
    expect(readAreaText).toHaveBeenCalledWith({ x: 15, y: 30, width: 150, height: 75 });
    expect(await screen.findByText("Text copied to clipboard")).toBeInTheDocument();
    expect(screen.getByLabelText("Text found")).toHaveTextContent("Priya Nair upgraded to Team");
    expect(screen.getByText("English")).toBeInTheDocument();
    expect(container.querySelectorAll("[data-line]")).toHaveLength(2);
    expect(finishAreaCapture).not.toHaveBeenCalled();
  });

  it("reads again when another area is dragged, ignoring a slower earlier answer", async () => {
    let first: (value: TextResult) => void = () => {};
    vi.mocked(readAreaText)
      .mockImplementationOnce(() => new Promise((resolve) => { first = resolve; }))
      .mockResolvedValueOnce(found("second"));
    await open("text");
    drag([10, 10], [100, 100]);
    expect(screen.getByText("Reading text…")).toBeInTheDocument();
    drag([300, 300], [400, 400]);
    expect(await screen.findByLabelText("Text found")).toHaveTextContent("second");
    await act(async () => first(found("first")));
    expect(screen.getByLabelText("Text found")).toHaveTextContent("second");
  });

  it("copies again, with the user's edits", async () => {
    await open("text");
    drag([10, 10], [100, 100]);
    fireEvent.click(await screen.findByRole("button", { name: "Edit" }));
    fireEvent.change(screen.getByRole("textbox", { name: "Text found" }), { target: { value: "Priya" } });
    fireEvent.click(screen.getByRole("button", { name: "Copy again" }));
    await waitFor(() => expect(copyText).toHaveBeenCalledWith("Priya"));
    expect(await screen.findByText("Copied again")).toBeInTheDocument();
  });

  it("copies with Ctrl+C and closes with Escape or the close button", async () => {
    await open("text");
    drag([10, 10], [100, 100]);
    await screen.findByText("Text copied to clipboard");
    key("c", { ctrlKey: true });
    await waitFor(() => expect(copyText).toHaveBeenCalledWith("Priya Nair\nupgraded to Team"));
    fireEvent.click(screen.getByRole("button", { name: "Close" }));
    key("Escape");
    expect(vi.mocked(finishAreaCapture).mock.calls).toEqual([[null], [null]]);
  });

  it("says when there is no text, or why it could not be read", async () => {
    vi.mocked(readAreaText)
      .mockResolvedValueOnce(found(""))
      .mockRejectedValueOnce("Windows cannot read text in fr. Installed: en-GB.");
    await open("text");
    drag([10, 10], [100, 100]);
    expect(await screen.findByText("No text found")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Copy again" })).not.toBeInTheDocument();
    drag([200, 200], [300, 300]);
    expect(await screen.findByRole("alert")).toHaveTextContent("Installed: en-GB.");
  });

  it("lists the links it found", async () => {
    vi.mocked(readAreaText).mockResolvedValueOnce(found("see www.example.org", { links: ["www.example.org"] }));
    await open("text");
    drag([10, 10], [100, 100]);
    fireEvent.click(await screen.findByRole("button", { name: "Copy link www.example.org" }));
    await waitFor(() => expect(copyText).toHaveBeenCalledWith("www.example.org"));
  });

  it("can be driven from the keyboard", async () => {
    await open("text");
    key("ArrowRight");
    expect(readAreaText).not.toHaveBeenCalled();
    key("Enter");
    expect(readAreaText).toHaveBeenCalledWith({ x: 480, y: 270, width: 960, height: 540 });
    expect(await screen.findByText("Text copied to clipboard")).toBeInTheDocument();
  });
});

describe("AreaOverlay All-In-One bar", () => {
  beforeEach(() => {
    vi.mocked(finishAreaCapture).mockReset();
    vi.mocked(readAreaText).mockReset().mockResolvedValue(found("Owl"));
    URL.createObjectURL = vi.fn(() => "blob:test");
    URL.revokeObjectURL = vi.fn();
    HTMLCanvasElement.prototype.getContext = vi.fn(() => ({
      clearRect: vi.fn(),
      drawImage: vi.fn(),
      getImageData: () => ({ data: new Uint8ClampedArray([47, 107, 242, 255]) })
    })) as unknown as HTMLCanvasElement["getContext"];
  });

  const mode = (name: string) => screen.getByRole("button", { name });
  const click = (name: string) => {
    fireEvent.pointerDown(mode(name), at(0, 0));
    fireEvent.click(mode(name), { detail: 1 });
  };

  it("offers the design's modes, with those this build lacks switched off", async () => {
    await open("all");
    const bar = screen.getByRole("group", { name: "Capture modes" });
    expect([...bar.querySelectorAll("button")].map((button) => button.textContent))
      .toEqual(["Area", "Fullscreen", "Window", "Scrolling", "Timer", "Text", "Record"]);
    expect(mode("Area")).toHaveAttribute("aria-pressed", "true");
    for (const name of ["Window", "Scrolling", "Timer", "Record"]) expect(mode(name)).toBeDisabled();
  });

  it("is not shown by a plain area capture", async () => {
    await open();
    expect(screen.queryByRole("group", { name: "Capture modes" })).not.toBeInTheDocument();
  });

  it("keeps an area chosen by dragging, and Enter captures it", async () => {
    await open("all");
    drag([100, 100], [300, 200]);
    key("Enter");
    expect(vi.mocked(finishAreaCapture).mock.calls).toEqual([[{ x: 150, y: 150, width: 300, height: 150 }]]);
  });

  it("captures the whole display without making it the previous area", async () => {
    await open("all");
    drag([100, 100], [300, 200]);
    click("Fullscreen");
    expect(vi.mocked(finishAreaCapture).mock.calls).toEqual([[{ x: 0, y: 0, width: 1920, height: 1080 }, false]]);
  });

  it("reads the chosen area when Text is picked", async () => {
    await open("all");
    drag([100, 100], [300, 200]);
    click("Text");
    expect(readAreaText).toHaveBeenCalledWith({ x: 150, y: 150, width: 300, height: 150 });
    expect(await screen.findByText("Text copied to clipboard")).toBeInTheDocument();
    expect(finishAreaCapture).not.toHaveBeenCalled();
  });

  it("reads on release after Text is picked first, and goes back to Area", async () => {
    await open("all");
    click("Text");
    expect(mode("Text")).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByText("Select the text to copy")).toBeInTheDocument();
    click("Area");
    drag([100, 100], [300, 200]);
    expect(readAreaText).not.toHaveBeenCalled();
    click("Text");
    expect(readAreaText).toHaveBeenCalledTimes(1);
  });
});
