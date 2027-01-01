import { act, fireEvent, render, screen } from "@testing-library/react";
import EditorWindow from "./EditorWindow";
import { drag, fakeHost, hash, session } from "./testHost";

const box = {
  id: "s1", kind: "box" as const, start: { x: 10, y: 10 }, end: { x: 60, y: 40 },
  color: "#F5245F", width: 4, opacity: 100
};
const opened = session({
  outputHash: hash, name: "Launch notes", scene: { shapes: [box], frame: { angle: 0 } }, hasFile: true
});

/** Let promises and the autosave delay run. */
const wait = async (ms = 500) => { await act(async () => { await vi.advanceTimersByTimeAsync(ms); }); };

async function editor(overrides: Parameters<typeof fakeHost>[0] = {}) {
  localStorage.clear();
  const fake = fakeHost(overrides);
  render(<EditorWindow address={hash} host={fake.host} />);
  await wait(0);
  return fake;
}

const press = async (name: string) => {
  fireEvent.click(screen.getByRole("button", { name }));
  await wait(0);
};
const saved = (host: ReturnType<typeof fakeHost>["host"]) => host.saveDraft.mock.calls;

beforeEach(() => { vi.useFakeTimers(); });
afterEach(() => { vi.useRealTimers(); });

test("a change is autosaved half a second later, with how much changed", async () => {
  const { host } = await editor();
  drag([20, 30], [120, 90]);
  await wait(499);
  expect(host.saveDraft).not.toHaveBeenCalled();
  await wait(1);
  const [scene, zoom, changes] = saved(host)[0];
  expect(scene.shapes).toHaveLength(1);
  expect([zoom, changes]).toEqual([undefined, 1]);
});

test("nothing is kept for a drawing that is as it was opened", async () => {
  const { host } = await editor({ session: vi.fn(async () => opened) });
  await wait();
  expect(host.saveDraft).not.toHaveBeenCalled();
  drag([100, 100], [200, 180]);
  await wait();
  expect(host.saveDraft).toHaveBeenCalledTimes(1);
  const before = host.discardDraft.mock.calls.length;
  fireEvent.keyDown(window, { key: "z", ctrlKey: true });
  await wait();
  expect(host.discardDraft.mock.calls.length).toBeGreaterThan(before);
  expect(host.saveDraft).toHaveBeenCalledTimes(1);
});

test("saving the project removes the autosave", async () => {
  const { host } = await editor({ session: vi.fn(async () => opened) });
  drag([100, 100], [200, 180]);
  await wait();
  const before = host.discardDraft.mock.calls.length;
  fireEvent.keyDown(window, { key: "s", ctrlKey: true });
  await wait();
  expect(host.discardDraft.mock.calls.length).toBeGreaterThan(before);
});

test("reverting removes the autosave before the window goes, and nothing is written after", async () => {
  const order: string[] = [];
  const { host, requestClose } = await editor({
    saveDraft: vi.fn(async () => { order.push("save"); }),
    discardDraft: vi.fn(async () => { order.push("discard"); }),
    destroy: vi.fn(async () => { order.push("destroy"); })
  });
  drag([20, 30], [120, 90]);
  await wait(200);
  requestClose();
  await press("Revert to original");
  await wait();
  expect(order.slice(-2)).toEqual(["discard", "destroy"]);
  expect(host.saveDraft).not.toHaveBeenCalled();
});

test("a discard waits for the autosave sent before it", async () => {
  const order: string[] = [];
  let finish = () => {};
  const { requestClose } = await editor({
    saveDraft: vi.fn(() => new Promise<void>((resolve) => { finish = () => { order.push("saved"); resolve(); }; })),
    discardDraft: vi.fn(async () => { order.push("discard"); })
  });
  drag([20, 30], [120, 90]);
  await wait();
  order.length = 0;
  requestClose();
  await press("Revert to original");
  expect(order).toEqual([]);
  finish();
  await wait(0);
  expect(order).toEqual(["saved", "discard"]);
});

test("when autosave fails, editing goes on and the window says it stopped", async () => {
  const saveDraft = vi.fn().mockRejectedValueOnce("could not autosave: the disk is full").mockResolvedValue(undefined);
  await editor({ saveDraft });
  drag([20, 30], [120, 90]);
  await wait();
  expect(screen.getByText(/Autosave stopped: could not autosave: the disk is full/)).toBeInTheDocument();
  drag([200, 100], [300, 200]);
  await wait();
  expect(screen.queryByText(/Autosave stopped/)).not.toBeInTheDocument();
});

test("text still being typed is kept too", async () => {
  const { host } = await editor();
  await press("Text");
  drag([20, 30], [220, 30]);
  fireEvent.change(screen.getByRole("textbox"), { target: { value: "Half a sentence" } });
  await wait();
  const [scene] = saved(host).at(-1)!;
  expect(scene.shapes.map((shape) => shape.text)).toEqual(["Half a sentence"]);
});
