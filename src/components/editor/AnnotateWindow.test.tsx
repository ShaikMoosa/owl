import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import AnnotateWindow from "./AnnotateWindow";
import type { EditorHost } from "./host";
import type { Shape } from "../../lib/annotate";

const hash = "ab".repeat(32);

function fakeHost(overrides: Partial<EditorHost> = {}) {
  let requestClose: () => boolean = () => false;
  const base = {
    load: vi.fn(async () => ({ url: "blob:capture", width: 400, height: 300 })),
    copy: vi.fn(async () => {}),
    readText: vi.fn(async () => ({ text: "", lines: [], language: "en-GB", links: [] as string[], copyError: null })),
    save: vi.fn(async () => "C:\\Pictures\\Owl\\Overview.png"),
    minimize: vi.fn(async () => {}),
    toggleMaximize: vi.fn(async () => {}),
    close: vi.fn(async () => {}),
    destroy: vi.fn(async () => {}),
    keepOpen: vi.fn(async () => {}),
    // jsdom has no canvas, so text is a stand-in picture of its box.
    drawText: vi.fn((shape: Shape) => ({
      url: "data:image/png;base64,AA==",
      png: [1],
      width: Math.abs(shape.end.x - shape.start.x) + 1,
      height: 32
    })),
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
  for (const name of ["Combine", "Background", "Share", "Pin", "Upload", "Drag Me"]) {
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
  expect(host.copy).toHaveBeenCalledWith(hash, expect.anything(), { angle: 0 });
  expect(sent(host)).toMatchObject([{ kind: { Arrow: { curved: false } }, drag_start: { x: 20, y: 30 }, drag_end: { x: 120, y: 90 } }]);
  expect(await screen.findByText("Copied to the clipboard.")).toBeInTheDocument();
});

test("what is exported does not depend on the zoom it was looked at", async () => {
  const { host } = await open();
  drag([20, 30], [120, 90]);
  await copy();
  const atFit = host.copy.mock.lastCall;
  for (const zoom of ["0.25", "2"]) {
    fireEvent.change(screen.getByRole("combobox", { name: "Zoom" }), { target: { value: zoom } });
    await copy();
    expect(host.copy.mock.lastCall).toEqual(atFit);
  }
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
  expect(host.save).toHaveBeenCalledWith(
    hash, expect.arrayContaining([expect.anything()]), "Overview", { angle: 0 }, { format: "png" }
  );
  expect(await screen.findByText("Saved to C:\\Pictures\\Owl\\Overview.png")).toBeInTheDocument();
  expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
});

test.each([
  ["JPEG image", "70", { format: "jpeg", quality: 70 }],
  ["WebP image", null, { format: "webp" }]
])("Save as can write a %s", async (label, quality, output) => {
  const { host } = await open();
  await userEvent.click(screen.getByRole("button", { name: "Save as…" }));
  const dialog = screen.getByRole("dialog", { name: "Save as" });
  await userEvent.selectOptions(within(dialog).getByRole("combobox", { name: "Format" }), label);
  if (quality) fireEvent.change(within(dialog).getByRole("slider", { name: "Quality" }), { target: { value: quality } });
  await userEvent.click(within(dialog).getByRole("button", { name: "Save" }));
  expect(host.save).toHaveBeenCalledWith(hash, [], expect.any(String), { angle: 0 }, output);
});

test("quality is only asked for where it changes the file", async () => {
  await open();
  await userEvent.click(screen.getByRole("button", { name: "Save as…" }));
  const dialog = screen.getByRole("dialog", { name: "Save as" });
  const format = within(dialog).getByRole("combobox", { name: "Format" });
  const quality = () => within(dialog).getByRole("slider", { name: "Quality" });
  expect(quality()).toBeDisabled();
  await userEvent.selectOptions(format, "JPEG image");
  expect(quality()).toBeEnabled();
  expect(quality()).toHaveValue("90");
  await userEvent.selectOptions(format, "WebP image");
  expect(quality()).toBeDisabled();
  expect(quality()).toHaveValue("100");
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

test("a box is not offered arrow styles", async () => {
  const { host } = await open();
  await pick("Box");
  drag([20, 30], [120, 90]);
  await pick("Style");
  expect(screen.queryByRole("button", { name: "Tapered arrow" })).toBeNull();
  expect((await exported(host))[0]).not.toHaveProperty("arrow_style");
});

test("other tools draw inside a spotlight instead of grabbing it", async () => {
  const { host } = await open();
  await pick("Spotlight");
  drag([10, 10], [300, 200]);
  await pick("Counter");
  drag([50, 50], [50, 50]);
  expect((await exported(host)).map((shape) => (shape as { kind: unknown }).kind)).toContain("Ellipse");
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

const click = (name: string) => userEvent.click(screen.getByRole("button", { name }));
const kinds = (host: { copy: ReturnType<typeof vi.fn> }) => sent(host).map((shape) => shape.kind);
const tap = (x: number, y: number) => drag([x, y], [x, y]);

test("Pixelate hides an area and says how many regions are protected", async () => {
  const { host } = await open();
  await click("Pixelate");
  drag([10, 10], [110, 60]);
  await click("Redaction");
  const panel = screen.getByRole("region", { name: "Redaction" });
  expect(panel).toHaveTextContent("1 protected region. Original pixels are removed on export.");
  await userEvent.click(within(panel).getByRole("button", { name: "Solid" }));
  await copy();
  expect(kinds(host)).toEqual([{ Redaction: { mode: "solid", strength: 70 } }]);
  expect(screen.getByRole("button", { name: "Color" })).toBeDisabled();
});

test("the redaction strength is kept for the next one", async () => {
  const { host } = await open();
  await click("Pixelate");
  drag([10, 10], [110, 60]);
  await click("Redaction");
  fireEvent.change(screen.getByRole("slider", { name: "Strength" }), { target: { value: "30" } });
  drag([150, 10], [250, 60]);
  await copy();
  expect(kinds(host)).toEqual([
    { Redaction: { mode: "pixelate", strength: 30 } },
    { Redaction: { mode: "pixelate", strength: 30 } }
  ]);
});

test("the highlighter draws in yellow and leaves the drawing colour alone", async () => {
  const { host } = await open();
  await click("Highlighter");
  drag([10, 10], [110, 30]);
  await copy();
  expect(kinds(host)).toEqual(["Highlight"]);
  expect(sent(host)[0].style.stroke).toMatchObject({ r: 255, g: 216, b: 77 });
  await click("Arrow");
  drag([10, 80], [110, 120]);
  await copy();
  expect(sent(host)[1].style.stroke).toMatchObject({ r: 245, g: 36, b: 95 });
});

test("the spotlight dims by the chosen amount", async () => {
  const { host } = await open();
  await click("Spotlight");
  drag([10, 10], [110, 60]);
  await click("Dim");
  await click("80%");
  await copy();
  expect(kinds(host)).toEqual([{ Spotlight: { dim: 80 } }]);
  expect(surface().querySelector("mask")).not.toBeNull();
});

test("counters number themselves and close up when one is deleted", async () => {
  await open();
  await click("Counter");
  tap(50, 50);
  tap(150, 50);
  tap(250, 50);
  const numbers = () => Array.from(drawn(), (mark) => mark.getAttribute("data-number"));
  expect(numbers()).toEqual(["1", "2", "3"]);
  await click("Select");
  tap(150, 50);
  fireEvent.keyDown(window, { key: "Delete" });
  expect(numbers()).toEqual(["1", "2"]);
});

test("the pencil follows the pointer", async () => {
  const { host } = await open();
  await click("Pencil");
  fireEvent.pointerDown(surface(), { button: 0, clientX: 10, clientY: 10 });
  fireEvent.pointerMove(surface(), { clientX: 60, clientY: 10 });
  fireEvent.pointerMove(surface(), { clientX: 60, clientY: 90 });
  fireEvent.pointerUp(surface(), { clientX: 60, clientY: 90 });
  await copy();
  const [{ kind }] = sent(host) as unknown as [{ kind: { Pencil: { points: { x: number; y: number }[] } } }];
  expect(kind.Pencil.points[0]).toEqual({ x: 10, y: 10 });
  expect(kind.Pencil.points.at(-1)).toEqual({ x: 60, y: 90 });
});

const textBox = () => screen.queryByRole("textbox", { name: "Text" });

test("text is typed on the capture, drawn as a picture and edited again", async () => {
  const { host } = await open();
  await click("Text");
  tap(20, 20);
  await userEvent.type(textBox()!, "Holiday peak 🎉");
  fireEvent.blur(textBox()!);
  expect(textBox()).toBeNull();
  await copy();
  expect(kinds(host)).toEqual([{ Bitmap: { png: [1] } }]);
  fireEvent.doubleClick(surface(), { clientX: 25, clientY: 25 });
  expect(textBox()).toHaveValue("Holiday peak 🎉");
  await userEvent.clear(textBox()!);
  fireEvent.blur(textBox()!);
  await copy();
  expect(sent(host)).toEqual([]);
});

test("a text box left empty leaves nothing behind", async () => {
  const { requestClose } = await open();
  await click("Text");
  tap(20, 20);
  fireEvent.keyDown(textBox()!, { key: "Escape" });
  expect(textBox()).toBeNull();
  expect(drawn()).toHaveLength(0);
  expect(requestClose()).toBe(false);
});

test("closing while typing still asks to keep the words", async () => {
  const { requestClose } = await open();
  await click("Text");
  tap(20, 20);
  await userEvent.type(textBox()!, "Unsaved");
  expect(requestClose()).toBe(true);
  expect(drawn()).toHaveLength(1);
});

test("the colour can be typed as red, green and blue", async () => {
  const { host } = await open();
  drag([10, 10], [110, 60]);
  await click("Color");
  const red = screen.getByRole("spinbutton", { name: "Red channel" });
  fireEvent.change(red, { target: { value: "10" } });
  fireEvent.change(screen.getByRole("spinbutton", { name: "Green channel" }), { target: { value: "300" } });
  await copy();
  expect(sent(host)[0].style.stroke).toMatchObject({ r: 10, g: 36, b: 95 });
});

test("colours drawn with are offered again, and saved ones can be removed", async () => {
  await open();
  drag([10, 10], [110, 60]);
  await click("Color");
  const recent = screen.getByRole("group", { name: "Recent colors" });
  expect(within(recent).getByRole("button", { name: "#F5245F" })).toBeInTheDocument();
  const saved = screen.getByRole("group", { name: "Saved palette" });
  fireEvent.keyDown(within(saved).getByRole("button", { name: "#0B1330" }), { key: "Delete" });
  expect(within(saved).queryByRole("button", { name: "#0B1330" })).toBeNull();
  expect(localStorage.getItem("owl.annotate.palette")).not.toContain("#0B1330");
});

test("controls a tool ignores are off", async () => {
  await open();
  const enabled = (name: string) => !screen.getByRole<HTMLButtonElement>("button", { name }).disabled;
  await click("Highlighter");
  expect([enabled("Color"), enabled("Width"), enabled("Style")]).toEqual([true, false, false]);
  await click("Spotlight");
  expect([enabled("Color"), enabled("Dim"), enabled("Style")]).toEqual([false, true, false]);
  await click("Box");
  await click("Style");
  expect(screen.queryByRole("button", { name: "Curved arrow" })).toBeNull();
});

const handleDrag = (from: [number, number], to: [number, number]) => drag(from, to);
const framed = (host: { copy: ReturnType<typeof vi.fn> }) => host.copy.mock.lastCall![2];

test("cropping is kept apart from the shapes and can be undone", async () => {
  const { host } = await open();
  await click("Crop");
  // The bottom right corner of a 400 by 300 capture, dragged in.
  handleDrag([400, 300], [200, 150]);
  expect(screen.getByTestId("crop-size")).toHaveTextContent("200 × 150");
  await userEvent.click(within(screen.getByRole("group", { name: "Crop" })).getByRole("button", { name: "Apply crop" }));
  await copy();
  expect(framed(host)).toMatchObject({ crop: { x: 0, y: 0, width: 200, height: 150 } });
  fireEvent.keyDown(window, { key: "z", ctrlKey: true });
  await copy();
  expect(framed(host)).toEqual({ angle: 0 });
});

test("Escape leaves the crop as it was", async () => {
  const { host } = await open();
  await click("Crop");
  handleDrag([400, 300], [200, 150]);
  fireEvent.keyDown(window, { key: "Escape" });
  expect(screen.queryByRole("group", { name: "Crop" })).toBeNull();
  await copy();
  expect(framed(host)).toEqual({ angle: 0 });
});

test("turning, flipping and resizing are applied to the copy", async () => {
  const { host } = await open();
  await click("Crop");
  await click("Resize & rotate");
  const panel = screen.getByRole("region", { name: "Resize and rotate" });
  await userEvent.click(within(panel).getByRole("button", { name: "Rotate right" }));
  await userEvent.click(within(panel).getByRole("button", { name: "Flip horizontal" }));
  expect(within(panel).getByRole("spinbutton", { name: "Width" })).toHaveValue(300);
  fireEvent.change(within(panel).getByRole("spinbutton", { name: "Width" }), { target: { value: "150" } });
  expect(within(panel).getByRole("spinbutton", { name: "Height" })).toHaveValue(200);
  await userEvent.click(within(panel).getByRole("button", { name: "Apply" }));
  await copy();
  // Flipping what is seen: the same as flipping first and turning the other way.
  expect(framed(host)).toEqual({ angle: -90, flipH: true, size: { width: 150, height: 200 } });
});

test("drawing on a turned capture lands where it was pressed", async () => {
  const { host } = await open();
  await click("Crop");
  await click("Resize & rotate");
  await userEvent.click(screen.getByRole("button", { name: "Rotate right" }));
  await userEvent.click(within(screen.getByRole("region", { name: "Resize and rotate" })).getByRole("button", { name: "Apply" }));
  await click("Box");
  // The top right of the turned picture is the capture's top left.
  drag([290, 10], [250, 60]);
  await copy();
  const [box] = sent(host) as unknown as [{ drag_start: { x: number; y: number }; drag_end: { x: number; y: number } }];
  expect(box.drag_start.x).toBeLessThan(20);
  expect(box.drag_start.y).toBeLessThan(20);
});

test("closing after only a crop still asks", async () => {
  const { requestClose } = await open();
  await click("Crop");
  handleDrag([400, 300], [200, 150]);
  fireEvent.keyDown(window, { key: "Enter" });
  expect(drawn()).toHaveLength(0);
  expect(requestClose()).toBe(true);
});

test("a solid redaction offers no strength", async () => {
  await open();
  await pick("Pixelate");
  await pick("Redaction");
  await pick("Solid");
  expect(screen.getByRole("button", { name: "Strength" })).toBeDisabled();
});

test("changing the dim changes it for every spotlight, not only the top one", async () => {
  const { host } = await open();
  await click("Spotlight");
  drag([10, 10], [100, 100]);
  drag([150, 150], [250, 250]);
  // Pick up the first one, which the second lies over in the layers.
  tap(50, 50);
  await click("Dim");
  await click("80%");
  expect((await exported(host)).map((shape) => (shape as unknown as { kind: unknown }).kind))
    .toEqual([{ Spotlight: { dim: 80 } }, { Spotlight: { dim: 80 } }]);
});

test("a size too large to export cannot be applied", async () => {
  await open();
  await click("Crop");
  await click("Resize & rotate");
  const panel = screen.getByRole("region", { name: "Resize and rotate" });
  fireEvent.change(within(panel).getByRole("spinbutton", { name: "Width" }), { target: { value: "16000" } });
  expect(within(panel).getByRole("alert")).toHaveTextContent("too large");
  expect(within(panel).getByRole("button", { name: "Apply" })).toBeDisabled();
});

test("text narrowed from the keyboard gets a box as tall as it now is", async () => {
  // Narrow text wraps, so it is taller.
  await open({
    drawText: vi.fn((shape: Shape) => {
      const width = shape.end.x - shape.start.x + 1;
      return { url: "data:image/png;base64,AA==", png: [1], width, height: width < 200 ? 64 : 32 };
    })
  });
  await click("Text");
  drag([20, 20], [225, 20]);
  fireEvent.change(textBox()!, { target: { value: "Holiday peak" } });
  fireEvent.blur(textBox()!);
  const outline = () => surface().querySelector('rect[stroke="#2F6BF2"]');
  expect(outline()).toHaveAttribute("height", "32");
  fireEvent.keyDown(window, { key: "ArrowLeft", ctrlKey: true, shiftKey: true });
  expect(outline()).toHaveAttribute("height", "64");
});

test("moving things about does not draw the text again", async () => {
  const { host } = await open();
  await click("Text");
  drag([20, 20], [225, 20]);
  fireEvent.change(textBox()!, { target: { value: "Holiday peak" } });
  fireEvent.blur(textBox()!);
  await click("Box");
  drag([20, 100], [90, 160]);
  host.drawText.mockClear();
  drag([20, 130], [60, 180]);
  await click("Select");
  drag([100, 30], [130, 60]);
  await copy();
  expect(host.drawText).not.toHaveBeenCalled();
});

test("a locked crop can be made larger by a side handle and from the keyboard", async () => {
  await open();
  await click("Crop");
  await userEvent.selectOptions(screen.getByRole("combobox", { name: "Aspect ratio" }), "1:1");
  // In from the bottom right corner, leaving room to grow.
  drag([350, 300], [250, 200]);
  expect(screen.getByTestId("crop-size")).toHaveTextContent("200 × 200");
  // The handle in the middle of the bottom side.
  drag([150, 200], [150, 230]);
  expect(screen.getByTestId("crop-size")).toHaveTextContent("230 × 230");
  fireEvent.keyDown(window, { key: "ArrowRight", ctrlKey: true, shiftKey: true });
  expect(screen.getByTestId("crop-size")).toHaveTextContent("240 × 240");
});

test("a crop handle is grabbed by the square as it is drawn, without jumping", async () => {
  await open();
  await click("Crop");
  const size = () => screen.getByTestId("crop-size");
  // On a whole capture the corner square is drawn inside the corner.
  tap(395, 295);
  expect(size()).toHaveTextContent("400 × 300");
  drag([395, 295], [295, 195]);
  expect(size()).toHaveTextContent("300 × 200");
});

test("a channel value typed digit by digit is one step to undo", async () => {
  const { host } = await open();
  await click("Box");
  drag([10, 10], [100, 100]);
  const green = async () => { await copy(); return sent(host)[0].style.stroke.g; };
  const before = await green();
  await click("Color");
  const field = screen.getByRole("spinbutton", { name: "Green channel" });
  await userEvent.clear(field);
  await userEvent.type(field, "255");
  fireEvent.blur(field);
  expect(await green()).toBe(255);
  fireEvent.keyDown(window, { key: "z", ctrlKey: true });
  expect(await green()).toBe(before);
});

const found = { text: "Owl words", lines: [], language: "en-GB", links: [], copyError: null };
const copyText = () => userEvent.click(screen.getByRole("button", { name: "Copy text" }));

test("Copy text reads the picture as drawn, not the capture under it", async () => {
  const { host } = await open({ readText: vi.fn(async () => found) });
  await userEvent.click(screen.getByRole("button", { name: "Box" }));
  drag([20, 30], [120, 90]);
  await copyText();
  expect(host.readText).toHaveBeenCalledWith(hash, [expect.objectContaining({ drag_start: { x: 20, y: 30 } })], { angle: 0 });
  expect(await screen.findByText("Text copied to clipboard")).toBeInTheDocument();
  expect(screen.getByText("Owl words")).toBeInTheDocument();
});

test("with the text card open, Ctrl+C is for the text and Escape closes the card", async () => {
  const { host } = await open({ readText: vi.fn(async () => found) });
  await copyText();
  await screen.findByText("Owl words");
  await userEvent.keyboard("{Control>}c{/Control}");
  expect(host.copy).not.toHaveBeenCalled();
  await userEvent.keyboard("{Escape}");
  expect(screen.queryByText("Owl words")).not.toBeInTheDocument();
});

test("a change to the picture puts away text read from it before", async () => {
  await open({ readText: vi.fn(async () => found) });
  await copyText();
  await screen.findByText("Owl words");
  drag([20, 30], [120, 90]);
  expect(screen.queryByText("Owl words")).not.toBeInTheDocument();
});

test("a failed read says why", async () => {
  await open({ readText: vi.fn(async () => { throw "No language is installed"; }) });
  await copyText();
  expect(await screen.findByRole("alert")).toHaveTextContent("No language is installed");
});
