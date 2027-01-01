import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import App, { MODES } from "./App";
import type { UpdatesApi } from "./components/Updates";

describe("Owl shell", () => {
  it("offers a newer version in the sidebar and takes you to it", async () => {
    const updatesApi: UpdatesApi = {
      load: async () => ({ currentVersion: "0.2.0", configured: true, checkAutomatically: true }),
      setAutomatic: async () => ({ currentVersion: "0.2.0", configured: true, checkAutomatically: false }),
      check: async () => ({ version: "0.2.1", notes: null }),
      install: async () => {}
    };
    render(<App updatesApi={updatesApi} />);
    fireEvent.click(await screen.findByRole("button", { name: "Update to 0.2.1" }));
    expect(screen.getByRole("button", { name: "Install and restart" })).toBeInTheDocument();
  });

  it("offers only the capture mode that works and marks the rest as not ready", () => {
    render(<App />);
    expect(screen.getByRole("heading", { name: "Capture", level: 1 })).toBeInTheDocument();
    for (const mode of MODES) {
      const button = screen.getByRole("button", { name: new RegExp(`^${mode.label}`) });
      if (mode.ready) expect(button).toBeEnabled();
      else expect(button).toBeDisabled();
    }
    expect(MODES.filter((mode) => mode.ready).map((mode) => mode.label)).toEqual(["Area", "Window", "Fullscreen", "Text"]);
  });

  it("disables unfinished destinations instead of pretending they open", () => {
    render(<App />);
    expect(screen.getByRole("button", { name: /^Studio/ })).toBeDisabled();
    expect(screen.queryByText(/Cloud/)).not.toBeInTheDocument();
    expect(screen.queryByText(/Foundation preview/i)).not.toBeInTheDocument();
  });

  it("opens the shortcut settings", () => {
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: "Settings" }));
    expect(screen.getByRole("heading", { name: "Shortcuts", level: 1 })).toBeInTheDocument();
  });

  it("opens History and returns to Capture", async () => {
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: "History" }));
    expect(screen.getByRole("heading", { name: "History", level: 1 })).toBeInTheDocument();
    expect(await screen.findByText("No captures yet.")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Capture" }));
    expect(screen.getByRole("heading", { name: "Capture", level: 1 })).toBeInTheDocument();
  });

  it("switches between Capture and Annotate and keeps the loaded image", async () => {
    render(<App />);
    await act(async () => {});
    fireEvent.click(screen.getByRole("button", { name: "Annotate" }));
    expect(screen.getByRole("heading", { name: "Polish a capture." })).toBeInTheDocument();
    const file = {
      name: "keep.png",
      type: "image/png",
      arrayBuffer: async () => new Uint8Array([137, 80, 78, 71, 13, 10, 26, 10]).buffer
    } as unknown as File;
    fireEvent.change(screen.getByLabelText("PNG file"), { target: { files: [file] } });
    await waitFor(() => expect(screen.getByRole("status")).toHaveTextContent("Loaded keep.png"));
    fireEvent.click(screen.getByRole("button", { name: "Capture" }));
    expect(screen.getByRole("heading", { name: "Capture", level: 1 })).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Annotate" }));
    expect(screen.getByRole("status")).toHaveTextContent("Loaded keep.png");
    expect(screen.getByRole("button", { name: "Flip horizontal" })).toBeEnabled();
  });

  it("opens History when the tray or its shortcut asks for it", async () => {
    let send: (actionId: string) => void = () => {};
    const subscribe = async (handler: (actionId: string) => void) => {
      send = handler;
      return () => {};
    };
    render(<App subscribe={subscribe} />);
    await act(async () => send("history.open"));
    expect(screen.getByRole("heading", { name: "History", level: 1 })).toBeInTheDocument();
  });
});

it("keeps the history search while other views are open", async () => {
  render(<App />);
  fireEvent.click(screen.getByRole("button", { name: "History" }));
  fireEvent.change(screen.getByRole("searchbox", { name: "Search history" }), { target: { value: "1920" } });
  fireEvent.click(screen.getByRole("button", { name: "Capture" }));
  fireEvent.click(screen.getByRole("button", { name: "History" }));
  expect(screen.getByRole("searchbox", { name: "Search history" })).toHaveValue("1920");
});
