import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import EditorWindow from "./EditorWindow";
import { fakeHost, session, drag, drawn, hash } from "./testHost";
import type { Scene, Shape } from "../../lib/annotate";

const box: Shape = {
  id: "s7", kind: "box", start: { x: 10, y: 10 }, end: { x: 60, y: 40 }, color: "#F5245F", width: 4, opacity: 100
};
const scene: Scene = { shapes: [box], frame: { angle: 0 } };
const opened = session({ outputHash: hash, name: "Launch notes", scene, zoom: 1, hasFile: true });

async function editor(overrides: Parameters<typeof fakeHost>[0] = {}, address = hash) {
  localStorage.clear();
  const fake = fakeHost(overrides);
  render(<EditorWindow address={address} host={fake.host} />);
  if (address === hash) await screen.findByRole("img", { name: "Capture being annotated" });
  return fake;
}

const saveAs = () => userEvent.click(screen.getByRole("button", { name: "Save as…" }));
const ctrlS = () => fireEvent.keyDown(window, { key: "s", ctrlKey: true });
const png = () => new File([new Uint8Array([137, 80, 78, 71])], "shot.png", { type: "image/png" });

test("a reopened project exports the same drawing it was saved with", async () => {
  const { host } = await editor({ session: vi.fn(async () => opened) });
  expect(drawn()).toHaveLength(1);
  await userEvent.click(screen.getByRole("button", { name: "Copy" }));
  const [, shapes, frame] = host.copy.mock.lastCall!;
  expect(shapes).toMatchObject([{ id: "s7", drag_start: { x: 10, y: 10 }, drag_end: { x: 60, y: 40 } }]);
  expect(frame).toEqual({ angle: 0 });
});

test("a reopened project keeps new shapes' names apart from the old ones", async () => {
  const { host } = await editor({ session: vi.fn(async () => opened) });
  drag([100, 100], [200, 180]);
  await userEvent.click(screen.getByRole("button", { name: "Copy" }));
  expect(host.copy.mock.lastCall![1].map((shape: { id: string }) => shape.id)).toEqual(["s7", "s8"]);
});

test("Ctrl+S saves the open project to its file without asking", async () => {
  const { host, requestClose } = await editor({ session: vi.fn(async () => opened) });
  drag([100, 100], [200, 180]);
  ctrlS();
  await waitFor(() => expect(host.saveProject).toHaveBeenCalledTimes(1));
  const [sent, zoom, shapes, name] = host.saveProject.mock.lastCall!;
  expect(sent.shapes.map((shape: Shape) => shape.id)).toEqual(["s7", "s8"]);
  expect(zoom).toBe(1);
  expect(shapes).toHaveLength(2);
  expect(name).toBeUndefined();
  expect(await screen.findByText(/^Saved to /)).toBeInTheDocument();
  expect(requestClose()).toBe(false);
});

test("Save as offers a project, and Ctrl+S then saves to it", async () => {
  const { host } = await editor();
  drag([20, 30], [120, 90]);
  await saveAs();
  await userEvent.selectOptions(screen.getByRole("combobox", { name: "Format" }), "owl");
  expect(screen.getByRole("slider", { name: "Quality" })).toBeDisabled();
  // A project holds none of the original's pixels, so it must not claim to.
  expect(screen.getByRole("slider", { name: "Quality" })).toHaveAttribute("title", "A project has no quality setting");
  await userEvent.clear(screen.getByRole("textbox", { name: "Name" }));
  await userEvent.type(screen.getByRole("textbox", { name: "Name" }), "Notes");
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(host.saveProject).toHaveBeenCalledTimes(1));
  expect(host.saveProject.mock.lastCall![3]).toBe("Notes");
  expect(host.save).not.toHaveBeenCalled();
  ctrlS();
  await waitFor(() => expect(host.saveProject).toHaveBeenCalledTimes(2));
  expect(host.saveProject.mock.lastCall![3]).toBeUndefined();
});

test("closing a changed project asks; reverting leaves the file alone", async () => {
  const { host, requestClose } = await editor({ session: vi.fn(async () => opened) });
  expect(requestClose()).toBe(false);
  drag([100, 100], [200, 180]);
  expect(requestClose()).toBe(true);
  expect(host.saveProject).not.toHaveBeenCalled();
  await userEvent.click(screen.getByRole("button", { name: "Revert to original" }));
  expect(host.saveProject).not.toHaveBeenCalled();
  expect(host.destroy).toHaveBeenCalled();
});

test("Save while closing writes the project, then closes", async () => {
  const { host, requestClose } = await editor({ session: vi.fn(async () => opened) });
  drag([100, 100], [200, 180]);
  requestClose();
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(host.destroy).toHaveBeenCalled());
  expect(host.saveProject).toHaveBeenCalledTimes(1);
});

test("a picture exported from a project does not count as saving the project", async () => {
  const { host, requestClose } = await editor({ session: vi.fn(async () => opened) });
  drag([100, 100], [200, 180]);
  await saveAs();
  await userEvent.selectOptions(screen.getByRole("combobox", { name: "Format" }), "png");
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(host.save).toHaveBeenCalled());
  expect(requestClose()).toBe(true);
});

test("a recovered drawing counts as unsaved until it is saved", async () => {
  const { requestClose } = await editor({ session: vi.fn(async () => session({ ...opened, unsaved: true })) });
  expect(requestClose()).toBe(true);
});

test("a save that fails says why and keeps the window open", async () => {
  const { host, requestClose } = await editor({
    session: vi.fn(async () => opened),
    saveProject: vi.fn(async () => { throw "the disk is full"; })
  });
  drag([100, 100], [200, 180]);
  requestClose();
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  expect(await screen.findByText(/the disk is full/)).toBeInTheDocument();
  expect(host.destroy).not.toHaveBeenCalled();
});

test("the empty editor opens a dropped, chosen or pasted file, and lists recent projects", async () => {
  const { host } = await editor({ session: vi.fn(async () => session({ recent: ["Launch notes", "Bug"] })) }, "empty");
  const card = await screen.findByRole("region", { name: "Open an image or project" });
  fireEvent.change(screen.getByLabelText("File"), { target: { files: [png()] } });
  await waitFor(() => expect(host.openFile).toHaveBeenCalledWith(expect.anything(), "shot.png"));
  fireEvent.drop(card, { dataTransfer: { files: [png()] } });
  await waitFor(() => expect(host.openFile).toHaveBeenCalledTimes(2));
  fireEvent.paste(window, { clipboardData: { files: [png()] } });
  await waitFor(() => expect(host.openFile).toHaveBeenCalledTimes(3));
  await userEvent.click(screen.getByRole("button", { name: "Bug" }));
  expect(host.openRecent).toHaveBeenCalledWith(1);
  await userEvent.click(screen.getByRole("button", { name: "Capture area" }));
  expect(host.captureForEditor).toHaveBeenCalled();
  // Nothing to draw on or save yet.
  expect(screen.getByRole("button", { name: "Box" })).toBeDisabled();
  expect(screen.getByRole("button", { name: "Save as…" })).toBeDisabled();
  expect(screen.getByRole("button", { name: "Close" })).toBeEnabled();
});

test("the empty editor says why a file did not open", async () => {
  await editor({
    session: vi.fn(async () => session()),
    openFile: vi.fn(async () => { throw "This project was saved by a newer version of Owl."; })
  }, "empty");
  fireEvent.change(await screen.findByLabelText("File"), { target: { files: [png()] } });
  expect(await screen.findByRole("alert")).toHaveTextContent("newer version");
});

test("a project whose original is gone can show its preview or be given it again", async () => {
  const locate = vi.fn()
    .mockRejectedValueOnce("That is a different picture. Choose the project's original.")
    .mockResolvedValue(undefined);
  const { host } = await editor({
    session: vi.fn(async () => session({ name: "Launch notes", missing: true })),
    locate
  }, "missing");
  expect(await screen.findByText("This project’s original image is missing")).toBeInTheDocument();
  expect(screen.getByText(/“Launch notes\.owl” points to a capture/)).toBeInTheDocument();
  await userEvent.click(screen.getByRole("button", { name: "Locate image…" }));
  fireEvent.change(screen.getByLabelText("Original image"), { target: { files: [png()] } });
  expect(await screen.findByRole("alert")).toHaveTextContent("different picture");
  fireEvent.change(screen.getByLabelText("Original image"), { target: { files: [png()] } });
  await waitFor(() => expect(locate).toHaveBeenCalledTimes(2));
  await userEvent.click(screen.getByRole("button", { name: "Open preview only" }));
  expect(await screen.findByRole("img", { name: "Preview of Launch notes" })).toHaveAttribute("src", "blob:preview");
  expect(host.save).not.toHaveBeenCalled();
});

test("a project that cannot be read says why", async () => {
  await editor({ session: vi.fn(async () => session({ error: "This project is damaged." })) }, "error");
  expect(await screen.findByRole("alert")).toHaveTextContent("This project is damaged.");
});

test("a file dropped on an editor does not replace the page", async () => {
  await editor();
  const drop = new Event("drop", { bubbles: true, cancelable: true });
  Object.assign(drop, { dataTransfer: { types: ["Files"], files: [png()] } });
  act(() => { window.dispatchEvent(drop); });
  expect(drop.defaultPrevented).toBe(true);
});
