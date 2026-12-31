import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import HistoryView from "./HistoryView";
import type { HistoryApi } from "./HistoryView";

const entry = (assetId: string, createdAtMs: number, pinned = false) => ({
  assetId, rawHash: "r", outputHash: `o-${assetId}`, width: 300, height: 200, format: "image/png",
  createdAtMs, pinned
});

const DAY = 86_400_000;

function fakeApi(overrides: Partial<HistoryApi> = {}): HistoryApi {
  return {
    list: vi.fn(async () => [entry("new", 3 * DAY), entry("old", DAY, true)]),
    thumbnail: vi.fn(async () => new ArrayBuffer(8)),
    open: vi.fn(async () => new ArrayBuffer(8)),
    pin: vi.fn(async () => {}),
    remove: vi.fn(async () => {}),
    reset: vi.fn(async () => "kept.db"),
    copy: vi.fn(async () => {}),
    save: vi.fn(async () => "C:/Pictures/Owl/Owl.png"),
    annotate: vi.fn(async () => {}),
    onCaptured: vi.fn(async () => () => {}),
    ...overrides
  };
}

const cards = () => within(screen.getByRole("list", { name: "Captures" })).getAllByRole("button");

describe("HistoryView", () => {
  beforeEach(() => {
    URL.createObjectURL = vi.fn(() => "blob:test");
    URL.revokeObjectURL = vi.fn();
  });

  it("says when there is nothing yet", async () => {
    render(<HistoryView api={fakeApi({ list: vi.fn(async () => []) })} />);
    expect(screen.getByText("Loading history…")).toBeInTheDocument();
    expect(await screen.findByText("No captures yet.")).toBeInTheDocument();
  });

  it("lists captures by day and filters to pinned ones", async () => {
    const onPinnedOnly = vi.fn();
    const { rerender } = render(<HistoryView api={fakeApi()} onPinnedOnly={onPinnedOnly} />);
    await waitFor(() => expect(cards()).toHaveLength(2));
    expect(screen.getAllByRole("heading", { level: 2 })).toHaveLength(2);
    fireEvent.click(screen.getByRole("button", { name: "Pinned only" }));
    expect(onPinnedOnly).toHaveBeenCalledWith(true);
    rerender(<HistoryView api={fakeApi()} pinnedOnly onPinnedOnly={onPinnedOnly} />);
    await waitFor(() => expect(cards()).toHaveLength(1));
  });

  it("selects with the arrow keys and opens the selection", async () => {
    const api = fakeApi();
    render(<HistoryView api={api} />);
    await waitFor(() => expect(cards()).toHaveLength(2));
    fireEvent.click(cards()[0]);
    fireEvent.keyDown(cards()[0], { key: "ArrowRight" });
    expect(cards()[1]).toHaveAttribute("aria-pressed", "true");
    expect(cards()[1]).toHaveFocus();
    expect(await screen.findByRole("img", { name: "Selected capture" })).toBeInTheDocument();
    expect(api.open).toHaveBeenLastCalledWith("o-old");
    fireEvent.click(screen.getByRole("button", { name: "Copy" }));
    await waitFor(() => expect(screen.getByText("Copied to the clipboard.")).toBeInTheDocument());
    expect(api.copy).toHaveBeenCalledWith("o-old");
  });

  it("deletes only after confirmation", async () => {
    const api = fakeApi();
    render(<HistoryView api={api} />);
    await waitFor(() => expect(cards()).toHaveLength(2));
    fireEvent.click(cards()[0]);
    fireEvent.keyDown(cards()[0], { key: "Delete" });
    expect(api.remove).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Delete permanently" }));
    await waitFor(() => expect(cards()).toHaveLength(1));
    expect(api.remove).toHaveBeenCalledWith("new");
  });

  it("opens the selected capture in the Annotate editor", async () => {
    const api = fakeApi();
    render(<HistoryView api={api} />);
    await waitFor(() => expect(cards()).toHaveLength(2));
    fireEvent.click(cards()[1]);
    fireEvent.click(screen.getByRole("button", { name: "Annotate" }));
    expect(api.annotate).toHaveBeenCalledWith("o-old");
  });

  it("pins the selected capture", async () => {
    const api = fakeApi();
    render(<HistoryView api={api} />);
    await waitFor(() => expect(cards()).toHaveLength(2));
    fireEvent.click(cards()[0]);
    fireEvent.click(screen.getByRole("button", { name: "Pin" }));
    await screen.findByRole("button", { name: "Unpin" });
    expect(api.pin).toHaveBeenCalledWith("new", true);
  });

  it("offers to set a damaged database aside", async () => {
    const list = vi.fn()
      .mockRejectedValueOnce({ message: "the history database is damaged", damaged: true })
      .mockResolvedValue([]);
    const api = fakeApi({ list });
    render(<HistoryView api={api} />);
    expect(await screen.findByText(/database is damaged/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Keep a copy and start new history" }));
    expect(await screen.findByText("No captures yet.")).toBeInTheDocument();
    expect(api.reset).toHaveBeenCalled();
  });

  it("reports the result of an action beside its button", async () => {
    render(<HistoryView api={fakeApi()} />);
    await waitFor(() => expect(cards()).toHaveLength(2));
    fireEvent.click(cards()[0]);
    const panel = screen.getByRole("region", { name: "Selected capture details" });
    fireEvent.click(within(panel).getByRole("button", { name: "Save" }));
    expect(await within(panel).findByText("Saved to C:/Pictures/Owl/Owl.png")).toBeInTheDocument();
  });

  it("says why a capture cannot be shown", async () => {
    const api = fakeApi({
      thumbnail: vi.fn(async () => Promise.reject({ message: "blob missing" })),
      open: vi.fn(async () => Promise.reject("file is corrupt"))
    });
    render(<HistoryView api={api} />);
    await waitFor(() => expect(cards()).toHaveLength(2));
    expect(await screen.findAllByText("No preview")).toHaveLength(2);
    fireEvent.click(cards()[0]);
    expect(await screen.findByRole("alert")).toHaveTextContent("file is corrupt");
  });
});

describe("History search and filters", () => {
  const search = () => screen.getByRole("searchbox", { name: "Search history" });
  const loaded = async (api = fakeApi()) => {
    render(<HistoryView api={api} />);
    await waitFor(() => expect(cards()).toHaveLength(2));
  };

  it("searches what each capture holds and counts the results", async () => {
    await loaded();
    fireEvent.change(search(), { target: { value: "pinned" } });
    expect(cards()).toHaveLength(1);
    expect(screen.getByText("1 result for “pinned”")).toBeInTheDocument();
    fireEvent.change(search(), { target: { value: "nothing here" } });
    expect(screen.getByText("No captures match.")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Clear search" }));
    expect(cards()).toHaveLength(2);
  });

  it("closes the details of a capture the search hides", async () => {
    await loaded();
    fireEvent.click(cards()[0]);
    expect(screen.getByRole("region", { name: "Selected capture details" })).toBeInTheDocument();
    fireEvent.change(search(), { target: { value: "pinned" } });
    expect(screen.queryByRole("region", { name: "Selected capture details" })).toBeNull();
  });

  it("filters by kind, and says recordings are not built", async () => {
    await loaded();
    fireEvent.click(screen.getByRole("button", { name: "Videos" }));
    expect(screen.queryAllByRole("button", { name: /^Capture / })).toHaveLength(0);
    expect(screen.getByText("No videos. Screen recording is not in this build yet.")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Screenshots" }));
    expect(cards()).toHaveLength(2);
  });

  it("lists a capture taken while it is open", async () => {
    let captured: () => void = () => {};
    const list = vi.fn(async () => [entry("new", 3 * DAY), entry("old", DAY, true)]);
    await loaded(fakeApi({
      list,
      onCaptured: vi.fn(async (handler: () => void) => {
        captured = handler;
        return () => {};
      })
    }));
    list.mockResolvedValue([entry("newest", 4 * DAY), entry("new", 3 * DAY), entry("old", DAY, true)]);
    captured();
    await waitFor(() => expect(cards()).toHaveLength(3));
  });
});
