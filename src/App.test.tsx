import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import App, { DOCK } from "./App";
import golden from "../contracts/actions.golden.json";

describe("Owl foundation shell", () => {
  it("renders the original Owl workspace and all seven capture modes", () => {
    render(<App />);
    expect(screen.getByRole("heading", { name: /Capture clearly/i })).toBeInTheDocument();
    expect(screen.getByText("Desktop Capture OS")).toBeInTheDocument();
    expect(DOCK).toHaveLength(7);
    for (const item of DOCK) {
      expect(screen.getByRole("button", { name: item.label })).toBeInTheDocument();
    }
    expect(screen.getByText("Browser preview")).toBeInTheDocument();
  });

  it("uses the checked-in contract snapshot before native invocation resolves", () => {
    render(<App />);
    expect(screen.getByText(`${golden.actions.length}`)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Window" })).toHaveAttribute("aria-pressed", "true");
  });

  it("changes the active capture tool and its preview call to action", async () => {
    render(<App />);
    await act(async () => {});
    fireEvent.click(screen.getByRole("button", { name: "Area" }));
    expect(screen.getByRole("button", { name: "Area" })).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByRole("button", { name: "Capture area" })).toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveTextContent("Select a region of the desktop to capture.");
  });

  it("keeps honest preview feedback for controls not wired to native yet", async () => {
    render(<App />);
    await act(async () => {});
    fireEvent.click(screen.getByRole("button", { name: /History/ }));
    expect(screen.getByRole("status")).toHaveTextContent("does not record assets yet");
  });

  it("toggles local-default switches accessibly", async () => {
    render(<App />);
    await act(async () => {});
    const localOnly = screen.getByRole("switch", { name: "Local-only by default" });
    expect(localOnly).toHaveAttribute("aria-checked", "true");
    fireEvent.click(localOnly);
    expect(localOnly).toHaveAttribute("aria-checked", "false");
  });

  it("routes the Annotate navigation to the local PNG workbench", async () => {
    render(<App />);
    await act(async () => {});
    fireEvent.click(screen.getByRole("button", { name: "Annotate" }));
    expect(screen.getByRole("heading", { name: "Polish a capture." })).toBeInTheDocument();
    expect(screen.getByLabelText("PNG file")).toHaveAttribute("accept", "image/png");
    fireEvent.click(screen.getByRole("button", { name: "Capture" }));
    expect(screen.getByRole("heading", { name: /Capture clearly/i })).toBeInTheDocument();
  });

  it("keeps a loaded annotate image and undo state while navigating away and back", async () => {
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: "Annotate" }));
    const file = {
      name: "keep.png",
      type: "image/png",
      arrayBuffer: async () => new Uint8Array([137, 80, 78, 71, 13, 10, 26, 10]).buffer
    } as unknown as File;
    fireEvent.change(screen.getByLabelText("PNG file"), { target: { files: [file] } });
    await waitFor(() =>
      expect(screen.getByRole("status")).toHaveTextContent("Loaded keep.png")
    );
    fireEvent.click(screen.getByRole("button", { name: "Capture" }));
    expect(screen.queryByRole("status")).not.toHaveTextContent("Loaded keep.png");
    fireEvent.click(screen.getByRole("button", { name: "Annotate" }));
    expect(screen.getByRole("status")).toHaveTextContent("Loaded keep.png");
    expect(screen.getByRole("button", { name: "Flip horizontal" })).toBeEnabled();
  });
});
