import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import AnnotateWindow from "./AnnotateWindow";
import type { EditorHost } from "./host";

const hash = "ab".repeat(32);

function fakeHost(overrides: Partial<EditorHost> = {}) {
  let requestClose: () => boolean = () => false;
  const base = {
    load: vi.fn(async () => ({ url: "blob:capture", width: 400, height: 300 })),
    copy: vi.fn(async () => {}),
    save: vi.fn(async () => "C:\\Pictures\\Owl\\Overview.png"),
    minimize: vi.fn(async () => {}),
    toggleMaximize: vi.fn(async () => {}),
    close: vi.fn(async () => {}),
    destroy: vi.fn(async () => {}),
    keepOpen: vi.fn(async () => {}),
    onCloseRequested: vi.fn(async (handler: () => boolean) => {
      requestClose = handler;
      return () => {};
    })
  } satisfies EditorHost;
  const host = { ...base, ...overrides } as typeof base;
  return { host, requestClose: () => { let kept = false; act(() => { kept = requestClose(); }); return kept; } };
}

async function open(overrides: Partial<EditorHost> = {}) {
  localStorage.clear();
  const fake = fakeHost(overrides);
  render(<AnnotateWindow outputHash={hash} host={fake.host} />);
  await screen.findByRole("img", { name: "Capture being annotated" });
  return fake;
}

const surface = () => screen.getByTestId("annotate-surface");
const drawn = () => surface().querySelectorAll("[data-shape]");

function drag(from: [number, number], to: [number, number]) {
  fireEvent.pointerDown(surface(), { button: 0, clientX: from[0], clientY: from[1] });
  fireEvent.pointerMove(surface(), { clientX: to[0], clientY: to[1] });
  fireEvent.pointerUp(surface(), { clientX: to[0], clientY: to[1] });
}

const copy = () => userEvent.click(screen.getByRole("button", { name: "Copy" }));
type Sent = { kind: unknown; style: { stroke: { r: number; g: number; b: number } }; drag_start: object; drag_end: object };
const sent = (host: { copy: ReturnType<typeof vi.fn> }) => host.copy.mock.lastCall![1] as Sent[];

test("opens the capture and marks the tools this build lacks", async () => {
  const { host } = await open();
  expect(host.load).toHaveBeenCalledWith(hash);
  expect(screen.getByRole("button", { name: "Arrow" })).toHaveAttribute("aria-pressed", "true");
  for (const name of ["Crop", "Text", "Pixelate", "Highlighter", "Share", "Pin", "Upload", "Drag Me"]) {
    const tool = screen.getByRole("button", { name });
    expect(tool).toBeDisabled();
    expect(tool).toHaveAttribute("title", `${name} — not in this build yet`);
  }
});

test("a drag draws an arrow and Copy sends it to Rust", async () => {
  const { host } = await open();
  drag([20, 30], [120, 90]);
  expect(drawn()).toHaveLength(1);
  await copy();
  expect(host.copy).toHaveBeenCalledWith(hash, expect.anything());
  expect(sent(host)).toMatchObject([{ kind: { Arrow: { curved: false } }, drag_start: { x: 20, y: 30 }, drag_end: { x: 120, y: 90 } }]);
  expect(await screen.findByText("Copied to the clipboard.")).toBeInTheDocument();
});

test("undo and redo work from the keyboard", async () => {
  await open();
  drag([20, 30], [120, 90]);
  await userEvent.keyboard("{Control>}z{/Control}");
  expect(drawn()).toHaveLength(0);
  await userEvent.keyboard("{Control>}y{/Control}");
  expect(drawn()).toHaveLength(1);
});

test("a selected box can be dragged elsewhere and deleted", async () => {
  const { host } = await open();
  await userEvent.click(screen.getByRole("button", { name: "Box" }));
  drag([20, 30], [120, 90]);
  drag([60, 30], [80, 50]);
  await copy();
  expect(sent(host)).toMatchObject([{ drag_start: { x: 40, y: 50 }, drag_end: { x: 140, y: 110 } }]);
  await userEvent.keyboard("{Delete}");
  expect(drawn()).toHaveLength(0);
});

test("a colour applies to the selected shape and to the next one", async () => {
  const { host } = await open();
  drag([20, 30], [120, 90]);
  await userEvent.click(screen.getByRole("button", { name: "Color" }));
  await userEvent.click(screen.getByRole("button", { name: "Blue" }));
  drag([200, 30], [300, 90]);
  await copy();
  expect(sent(host).map((shape) => shape.style.stroke)).toMatchObject([
    { r: 47, g: 107, b: 242 }, { r: 47, g: 107, b: 242 }
  ]);
});

test("undo between two colour changes keeps them as separate steps", async () => {
  const { host } = await open();
  drag([20, 30], [120, 90]);
  await userEvent.click(screen.getByRole("button", { name: "Color" }));
  const hue = screen.getByRole("slider", { name: "Hue" });
  fireEvent.change(hue, { target: { value: "120" } });
  await userEvent.keyboard("{Control>}z{/Control}");
  fireEvent.change(hue, { target: { value: "240" } });
  await userEvent.keyboard("{Control>}z{/Control}");
  await copy();
  expect(sent(host)).toMatchObject([{ style: { stroke: { r: 245, g: 36, b: 95 } } }]);
});

test("Ctrl+C leaves selected text to the system", async () => {
  const { host } = await open();
  vi.spyOn(window, "getSelection").mockReturnValue({ toString: () => "C:\\Pictures" } as Selection);
  await userEvent.keyboard("{Control>}c{/Control}");
  expect(host.copy).not.toHaveBeenCalled();
});

test("Save as writes the annotated capture under the typed name", async () => {
  const { host } = await open();
  drag([20, 30], [120, 90]);
  await userEvent.click(screen.getByRole("button", { name: "Save as…" }));
  const dialog = screen.getByRole("dialog", { name: "Save as" });
  const name = within(dialog).getByRole("textbox", { name: "Name" });
  await userEvent.clear(name);
  await userEvent.type(name, "Overview");
  await userEvent.click(within(dialog).getByRole("button", { name: "Save" }));
  expect(host.save).toHaveBeenCalledWith(hash, expect.arrayContaining([expect.anything()]), "Overview");
  expect(await screen.findByText("Saved to C:\\Pictures\\Owl\\Overview.png")).toBeInTheDocument();
  expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
});

test("a failed save keeps the dialog open and says why", async () => {
  await open({ save: vi.fn(async () => { throw "disk full"; }) });
  await userEvent.click(screen.getByRole("button", { name: "Save as…" }));
  await userEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Save" }));
  expect(await within(screen.getByRole("dialog")).findByRole("alert")).toHaveTextContent("Save failed: disk full");
});

test("closing with unsaved shapes asks first", async () => {
  const { host, requestClose } = await open();
  expect(requestClose()).toBe(false);
  drag([20, 30], [120, 90]);
  expect(requestClose()).toBe(true);
  const dialog = screen.getByRole("dialog", { name: "Keep your changes?" });
  expect(dialog).toHaveTextContent("You've added 1 annotation since the last save.");
  await userEvent.click(within(dialog).getByRole("button", { name: "Revert to original" }));
  expect(host.destroy).toHaveBeenCalled();
});

test("saving from that question saves and then closes", async () => {
  const { host, requestClose } = await open();
  drag([20, 30], [120, 90]);
  requestClose();
  await userEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Save" }));
  await userEvent.click(within(screen.getByRole("dialog", { name: "Save as" })).getByRole("button", { name: "Save" }));
  await waitFor(() => expect(host.destroy).toHaveBeenCalled());
});

test("the window buttons drive the window", async () => {
  const { host } = await open();
  await userEvent.click(screen.getByRole("button", { name: "Minimize" }));
  await userEvent.click(screen.getByRole("button", { name: "Maximize" }));
  await userEvent.click(screen.getByRole("button", { name: "Close" }));
  expect([host.minimize, host.toggleMaximize, host.close].map((spy) => spy.mock.calls.length)).toEqual([1, 1, 1]);
});

test("says so when the capture cannot be read", async () => {
  const { host } = fakeHost({ load: vi.fn(async () => { throw "asset not found"; }) });
  render(<AnnotateWindow outputHash={hash} host={host} />);
  expect(await screen.findByRole("alert")).toHaveTextContent("asset not found");
});

const shade = () => document.querySelector(".annotate-shade") as HTMLElement;
const copiedStroke = async (host: { copy: ReturnType<typeof vi.fn> }) => { await copy(); return sent(host)[0]?.style.stroke; };

test("each pick in the colour square is its own undo step", async () => {
  const { host } = await open();
  drag([20, 30], [120, 90]);
  await userEvent.click(screen.getByRole("button", { name: "Color" }));
  const pickAt = (x: number, y: number) => {
    fireEvent.pointerDown(shade(), { clientX: x, clientY: y });
    fireEvent.pointerUp(shade(), { clientX: x, clientY: y });
  };
  pickAt(0.5, 0.5);
  const first = await copiedStroke(host);
  pickAt(1, 0);
  await userEvent.keyboard("{Control>}z{/Control}");
  expect(await copiedStroke(host)).toEqual(first);
});

test("a pick that changes nothing does not swallow the step before it", async () => {
  const { host } = await open();
  drag([20, 30], [120, 90]);
  await userEvent.click(screen.getByRole("button", { name: "Color" }));
  fireEvent.change(screen.getByRole("textbox", { name: "Hex color" }), { target: { value: "#FF0000" } });
  fireEvent.pointerDown(shade(), { clientX: 1, clientY: 0 });
  fireEvent.pointerMove(shade(), { buttons: 1, clientX: 0.5, clientY: 0.5 });
  await userEvent.keyboard("{Control>}z{/Control}");
  expect(await copiedStroke(host)).toMatchObject({ r: 255, g: 0, b: 0 });
});

test("moving a saved shape is reported as a change, not as a new one", async () => {
  const { requestClose } = await open();
  drag([20, 30], [120, 90]);
  await userEvent.click(screen.getByRole("button", { name: "Save as…" }));
  await userEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Save" }));
  await screen.findByText(/^Saved to/);
  drag([70, 60], [90, 80]);
  requestClose();
  expect(screen.getByRole("dialog")).toHaveTextContent("You've changed the annotations since the last save.");
});

test("backing out of the unsaved question calls off a pending quit", async () => {
  const { host, requestClose } = await open();
  drag([20, 30], [120, 90]);
  requestClose();
  await userEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Cancel" }));
  expect(host.keepOpen).toHaveBeenCalledTimes(1);
  requestClose();
  await userEvent.keyboard("{Escape}");
  expect(host.keepOpen).toHaveBeenCalledTimes(2);
  requestClose();
  await userEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Save" }));
  await userEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Cancel" }));
  expect(host.keepOpen).toHaveBeenCalledTimes(3);
});

type Full = Sent & { rotation_degrees: number; control?: object; arrow_style?: string; shadow?: boolean };
const exported = async (host: { copy: ReturnType<typeof vi.fn> }) => { await copy(); return sent(host) as Full[]; };
const canvas = () => screen.getByRole("group", { name: "Canvas" });
const layer = (name: string) => screen.getByRole("button", { name });
const layerNames = () => within(screen.getByRole("list", { name: "Layers" }))
  .getAllByRole("listitem").map((item) => item.textContent);
const press = (keys: string) => userEvent.keyboard(keys);
const pick = (name: string) => userEvent.click(screen.getByRole("button", { name }));

test("R turns the selected box, and the turning handle drags it round", async () => {
  const { host } = await open();
  await pick("Box");
  drag([100, 100], [200, 140]);
  await press("r");
  expect((await exported(host))[0].rotation_degrees).toBe(15);
  await press("{Shift>}r{/Shift}{Shift>}r{/Shift}");
  expect((await exported(host))[0].rotation_degrees).toBe(-15);
  await press("r");
  // The handle stands 24 above the middle of the top edge.
  drag([150, 76], [250, 120]);
  expect((await exported(host))[0].rotation_degrees).toBe(90);
});

test("the style popover chooses the arrow and its shadow", async () => {
  const { host } = await open();
  drag([20, 30], [220, 30]);
  await pick("Style");
  await pick("Curved arrow");
  await userEvent.click(screen.getByRole("switch", { name: "Draw shadow" }));
  expect(await exported(host)).toMatchObject([{ kind: { Arrow: { curved: true } }, control: expect.anything(), shadow: true }]);
  // The popover is still open.
  await pick("Double arrow");
  expect(await exported(host)).toMatchObject([{ arrow_style: "Double" }]);
});

test("a box style change does not give boxes an arrow style", async () => {
  const { host } = await open();
  await pick("Box");
  drag([20, 30], [120, 90]);
  await pick("Style");
  await pick("Tapered arrow");
  expect((await exported(host))[0]).not.toHaveProperty("arrow_style");
});

test("a moved shape lines up with another, unless Alt is held", async () => {
  const { host } = await open();
  await pick("Box");
  drag([20, 20], [80, 80]);
  drag([120, 130], [180, 190]);
  // Take the second box by its left edge to 3 short of the first one's.
  fireEvent.pointerDown(surface(), { button: 0, clientX: 120, clientY: 160 });
  fireEvent.pointerMove(surface(), { clientX: 23, clientY: 160 });
  expect(surface().querySelector("[data-guide='x']")).not.toBeNull();
  fireEvent.pointerUp(surface(), { clientX: 23, clientY: 160 });
  expect(surface().querySelector("[data-guide]")).toBeNull();
  expect((await exported(host))[1].drag_start).toEqual({ x: 20, y: 130 });
  fireEvent.pointerDown(surface(), { button: 0, clientX: 20, clientY: 160 });
  fireEvent.pointerMove(surface(), { clientX: 23, clientY: 160, altKey: true });
  fireEvent.pointerUp(surface(), { clientX: 23, clientY: 160, altKey: true });
  expect((await exported(host))[1].drag_start).toEqual({ x: 23, y: 130 });
});

test("arrows nudge, Ctrl+arrows resize, and Ctrl+D copies", async () => {
  const { host } = await open();
  await pick("Box");
  drag([20, 30], [120, 90]);
  await press("{ArrowRight}{Shift>}{ArrowDown}{/Shift}{Control>}{ArrowRight}{/Control}");
  expect((await exported(host))[0]).toMatchObject({ drag_start: { x: 21, y: 40 }, drag_end: { x: 122, y: 100 } });
  await press("{Control>}d{/Control}");
  expect((await exported(host))[1]).toMatchObject({ drag_start: { x: 33, y: 52 } });
});

test("Enter on the canvas draws with the current tool", async () => {
  const { host } = await open();
  await pick("Ellipse");
  canvas().focus();
  await press("{Enter}");
  expect(await exported(host)).toMatchObject([{ kind: "Ellipse", drag_start: { x: 150, y: 120 }, drag_end: { x: 250, y: 180 } }]);
});

test("Ctrl with brackets moves the selected shape through the pile", async () => {
  await open();
  await pick("Box");
  drag([20, 30], [120, 90]);
  // A click that draws nothing must not use up a number.
  drag([350, 250], [350, 250]);
  drag([200, 30], [300, 90]);
  await pick("Layers");
  expect(layerNames()).toEqual(["Box 2", "Box 1", "Screenshot"]);
  await press("{Control>}[BracketLeft]{/Control}");
  expect(layerNames()).toEqual(["Box 1", "Box 2", "Screenshot"]);
});

test("the layers panel selects, reorders, hides and leaves hidden shapes out", async () => {
  const { host } = await open();
  await pick("Box");
  drag([20, 30], [120, 90]);
  await pick("Ellipse");
  drag([200, 30], [300, 90]);
  await pick("Layers");
  expect(layerNames()).toEqual(["Ellipse 2", "Box 1", "Screenshot"]);
  await userEvent.click(layer("Box 1"));
  await press("{Alt>}{ArrowUp}{/Alt}");
  expect(layerNames()).toEqual(["Box 1", "Ellipse 2", "Screenshot"]);
  layer("Move Box 1").focus();
  await press("{ArrowDown}");
  expect(layerNames()).toEqual(["Ellipse 2", "Box 1", "Screenshot"]);
  await pick("Hide Ellipse 2");
  expect(drawn()).toHaveLength(1);
  expect(await exported(host)).toHaveLength(1);
  await pick("Show Ellipse 2");
  expect(drawn()).toHaveLength(2);
});

test("dragging a layer by its grip reorders in one undo step", async () => {
  await open();
  await pick("Box");
  drag([20, 30], [120, 90]);
  drag([200, 30], [300, 90]);
  drag([20, 130], [120, 190]);
  await pick("Layers");
  const grip = layer("Move Box 3");
  fireEvent.pointerDown(grip, { button: 0, clientY: 10 });
  fireEvent.pointerMove(grip, { buttons: 1, clientY: 50 });
  fireEvent.pointerMove(grip, { buttons: 1, clientY: 90 });
  fireEvent.pointerUp(grip, { clientY: 90 });
  expect(layerNames()).toEqual(["Box 2", "Box 1", "Box 3", "Screenshot"]);
  await press("{Control>}z{/Control}");
  expect(layerNames()).toEqual(["Box 3", "Box 2", "Box 1", "Screenshot"]);
});

test("the keys that reload a page are stopped, so a drawing is not lost", async () => {
  await open();
  for (const init of [{ key: "F5" }, { key: "r", ctrlKey: true }, { key: "R", ctrlKey: true, shiftKey: true }]) {
    expect(fireEvent.keyDown(window, init)).toBe(false);
  }
});

test("Shift holds a line to steps of 45 degrees, drawing or dragging an end", async () => {
  const { host } = await open();
  const shifted = (from: [number, number], to: [number, number]) => {
    fireEvent.pointerDown(surface(), { button: 0, clientX: from[0], clientY: from[1] });
    fireEvent.pointerMove(surface(), { clientX: to[0], clientY: to[1], shiftKey: true });
    fireEvent.pointerUp(surface(), { clientX: to[0], clientY: to[1], shiftKey: true });
  };
  shifted([20, 130], [120, 138]);
  expect((await exported(host))[0]).toMatchObject({ drag_start: { x: 20, y: 130 }, drag_end: { x: 120, y: 130 } });
  // The end handle pivots about the other end.
  shifted([120, 130], [96, 50]);
  expect((await exported(host))[0].drag_end).toEqual({ x: 98, y: 52 });
});

test("Enter on a capture too small for a shape draws nothing", async () => {
  await open({ load: vi.fn(async () => ({ url: "blob:capture", width: 1, height: 1 })) });
  canvas().focus();
  await press("{Enter}");
  expect(drawn()).toHaveLength(0);
  expect(screen.getByRole("group", { name: "Canvas" })).toBeInTheDocument();
});

test("a style that changes nothing leaves nothing to save or undo", async () => {
  const { requestClose } = await open();
  drag([20, 30], [220, 30]);
  await userEvent.click(screen.getByRole("button", { name: "Save as\u2026" }));
  await userEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Save" }));
  await screen.findByText(/^Saved to/);
  await pick("Style");
  await pick("Straight arrow");
  expect(requestClose()).toBe(false);
  // Nor does switching the shadow on and off again.
  const shadow = screen.getByRole("switch", { name: "Draw shadow" });
  await userEvent.click(shadow);
  await userEvent.click(shadow);
  expect(requestClose()).toBe(false);
});

test("a hidden shape looks hidden even when selected, and cannot be changed unseen", async () => {
  const { host } = await open();
  await pick("Box");
  drag([20, 30], [120, 90]);
  await pick("Layers");
  await pick("Hide Box 1");
  expect(layer("Box 1").closest("li")).toHaveClass("is-selected", "is-hidden");
  await press("{ArrowRight}{Control>}{ArrowDown}{/Control}r{Control>}d{/Control}{Delete}");
  await pick("Color");
  await pick("Blue");
  await pick("Show Box 1");
  expect(await exported(host)).toMatchObject([
    { rotation_degrees: 0, drag_start: { x: 20, y: 30 }, drag_end: { x: 120, y: 90 }, style: { stroke: { r: 245, g: 36, b: 95 } } }
  ]);
});
