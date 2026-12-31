import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import ShortcutSettings from "./ShortcutSettings";
import type { ShortcutApi } from "./ShortcutSettings";
import type { ShortcutRow } from "../lib/bridge";

const row = (actionId: string, label: string, group: string, shortcut: string | null, extra: Partial<ShortcutRow> = {}): ShortcutRow =>
  ({ actionId, label, group, shortcut, enabled: shortcut !== null, changed: false, conflict: null, ...extra });

const ROWS = [
  row("capture.area", "Capture area", "Screenshots", "Ctrl+Shift+4"),
  row("history.open", "Open capture history", "General", null)
];

function fakeApi(overrides: Partial<ShortcutApi> = {}, rows: ShortcutRow[] = ROWS): ShortcutApi {
  return {
    list: vi.fn(async () => rows),
    set: vi.fn(async () => rows),
    reset: vi.fn(async () => rows),
    record: vi.fn(async () => {}),
    ...overrides
  };
}

const badge = (label: string) => screen.findByRole("button", { name: new RegExp(`^Shortcut for ${label}:`) });
const press = (target: Element, code: string, held: Partial<KeyboardEventInit> = {}) =>
  fireEvent.keyDown(target, { code, key: code, ...held });

describe("ShortcutSettings", () => {
  it("groups the actions and shows each shortcut", async () => {
    render(<ShortcutSettings api={fakeApi()} />);
    expect(await badge("Capture area")).toHaveTextContent("Ctrl + Shift + 4");
    expect(await badge("Open capture history")).toHaveTextContent("Record shortcut");
    expect(screen.getAllByRole("heading", { level: 2 }).map((h) => h.textContent)).toEqual(["General", "Screenshots"]);
  });

  it("searches by action or keys", async () => {
    render(<ShortcutSettings api={fakeApi()} />);
    await badge("Capture area");
    const search = screen.getByRole("searchbox", { name: "Search shortcuts" });
    fireEvent.change(search, { target: { value: "history" } });
    expect(screen.queryByText("Capture area")).not.toBeInTheDocument();
    fireEvent.change(search, { target: { value: "shift + 4" } });
    expect(screen.getByText("Capture area")).toBeInTheDocument();
    fireEvent.change(search, { target: { value: "zzz" } });
    expect(screen.getByText("No shortcuts match.")).toBeInTheDocument();
  });

  it("records a chord, letting go of Owl's shortcuts while typing", async () => {
    const api = fakeApi();
    render(<ShortcutSettings api={api} />);
    const button = await badge("Open capture history");
    fireEvent.click(button);
    expect(button).toHaveTextContent("Type shortcut…");
    expect(api.record).toHaveBeenCalledWith(true);

    press(button, "ControlLeft", { key: "Control", ctrlKey: true });
    expect(button).toHaveTextContent("Ctrl + …");
    expect(api.set).not.toHaveBeenCalled();

    press(button, "KeyH", { ctrlKey: true, shiftKey: true });
    await waitFor(() => expect(api.set).toHaveBeenCalledWith("history.open", "Ctrl+Shift+H", true));
    expect(api.record).toHaveBeenLastCalledWith(false);
  });

  it("shows why a shortcut was refused and keeps the old one", async () => {
    const reason = "Already used by Windows Snipping Tool. Pick another combination.";
    const api = fakeApi({ set: vi.fn(async () => { throw reason; }) });
    render(<ShortcutSettings api={api} />);
    const button = await badge("Capture area");
    fireEvent.click(button);
    press(button, "KeyS", { metaKey: true, shiftKey: true });
    expect(await screen.findByRole("alert")).toHaveTextContent(reason);
    expect(button).toHaveTextContent("Shift + Win + S");
  });

  it("cancels on Escape and on leaving the field, and clears on Backspace", async () => {
    const api = fakeApi();
    render(<ShortcutSettings api={api} />);
    const button = await badge("Capture area");
    fireEvent.click(button);
    press(button, "Escape");
    expect(button).toHaveTextContent("Ctrl + Shift + 4");
    fireEvent.click(button);
    fireEvent.blur(button);
    expect(button).toHaveTextContent("Ctrl + Shift + 4");
    expect(api.set).not.toHaveBeenCalled();
    fireEvent.click(button);
    press(button, "Backspace");
    await waitFor(() => expect(api.set).toHaveBeenCalledWith("capture.area", null, false));
  });

  it("takes Owl's shortcuts back if the page is left while recording", async () => {
    const api = fakeApi();
    const { unmount } = render(<ShortcutSettings api={api} />);
    fireEvent.click(await badge("Capture area"));
    unmount();
    expect(api.record).toHaveBeenLastCalledWith(false);
  });

  it("switches a shortcut off, restores one, and restores all", async () => {
    const changed = [row("capture.area", "Capture area", "Screenshots", "Ctrl+Alt+A", { changed: true })];
    const api = fakeApi({}, changed);
    render(<ShortcutSettings api={api} />);
    fireEvent.click(await screen.findByRole("switch", { name: "Use shortcut for Capture area" }));
    await waitFor(() => expect(api.set).toHaveBeenCalledWith("capture.area", "Ctrl+Alt+A", false));
    fireEvent.click(screen.getByRole("button", { name: "Reset Capture area" }));
    await waitFor(() => expect(api.reset).toHaveBeenCalledWith("capture.area"));
    fireEvent.click(screen.getByRole("button", { name: "Restore defaults" }));
    await waitFor(() => expect(api.reset).toHaveBeenCalledWith(null));
  });

  it("says when another app holds a shortcut", async () => {
    const reason = "Another app already uses this shortcut. Pick another combination.";
    render(<ShortcutSettings api={fakeApi({}, [{ ...ROWS[0], conflict: reason }])} />);
    const item = (await badge("Capture area")).closest("li")!;
    expect(within(item).getByRole("alert")).toHaveTextContent(reason);
  });
});
