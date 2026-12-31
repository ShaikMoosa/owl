import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import AreaOverlay from "./AreaOverlay";
import { areaNotice, finishAreaCapture } from "../lib/bridge";

vi.mock("../lib/bridge", () => ({
  areaBackdrop: vi.fn(() => new Promise(() => {})),
  finishAreaCapture: vi.fn(),
  areaNotice: vi.fn(async () => null)
}));

describe("AreaOverlay", () => {
  beforeEach(() => vi.mocked(finishAreaCapture).mockReset());

  it("cancels on Escape and on right-click", () => {
    render(<AreaOverlay />);
    fireEvent.keyDown(window, { key: "Escape" });
    fireEvent.contextMenu(screen.getByRole("application"));
    expect(vi.mocked(finishAreaCapture).mock.calls).toEqual([[null], [null]]);
  });

  it("says why the previous area could not be repeated", async () => {
    vi.mocked(areaNotice).mockResolvedValueOnce("Your last area was on a display that is no longer connected");
    render(<AreaOverlay />);
    expect(await screen.findByRole("status")).toHaveTextContent("no longer connected");
    expect(screen.getByRole("status")).toHaveTextContent("Drag to choose a new area, or press Esc to cancel.");
  });

  it("ignores a click that was not dragged", () => {
    render(<AreaOverlay />);
    const surface = screen.getByRole("application");
    fireEvent.pointerDown(surface, { button: 0, clientX: 10, clientY: 10 });
    fireEvent.pointerUp(surface, { clientX: 10, clientY: 10 });
    expect(finishAreaCapture).not.toHaveBeenCalled();
  });
});
