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
  for (const name of ["Crop", "Text", "Pixelate", "Highlighter", "Layers", "Share", "Pin", "Upload", "Drag Me"]) {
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
