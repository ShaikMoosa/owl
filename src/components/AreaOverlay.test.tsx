import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import AreaOverlay from "./AreaOverlay";
import { areaBackdrop, areaNotice, finishAreaCapture } from "../lib/bridge";

vi.mock("../lib/bridge", () => ({
  areaBackdrop: vi.fn(() => new Promise(() => {})),
  finishAreaCapture: vi.fn(),
  areaNotice: vi.fn(async () => null)
}));

const surface = () => screen.getByRole("application");
const at = (clientX: number, clientY: number) => ({ button: 0, clientX, clientY });

/** A 1920×1080 display shown at 150%, so 1280×720 CSS pixels. */
async function open() {
  vi.mocked(areaBackdrop).mockResolvedValueOnce(new ArrayBuffer(8));
  const view = render(<AreaOverlay />);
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
