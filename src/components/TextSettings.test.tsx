import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import TextSettings from "./TextSettings";
import type { TextSettingsApi } from "./TextSettings";
import type { TextOptions } from "../lib/bridge";

const OPTIONS: TextOptions = { language: "auto", languages: ["en-GB", "de-DE"], keepLineBreaks: true, detectLinks: true };

function fakeApi(overrides: Partial<TextSettingsApi> = {}, options = OPTIONS): TextSettingsApi {
  return {
    load: vi.fn(async () => options),
    set: vi.fn(async (change) => ({ ...options, ...change })),
    ...overrides
  };
}

const toggle = (name: string) => screen.findByRole("switch", { name });
const language = () => screen.getByRole("combobox", { name: "Language" });

describe("TextSettings", () => {
  it("shows what is saved, with the languages Windows can read", async () => {
    render(<TextSettings api={fakeApi()} />);
    expect(await toggle("Keep line breaks")).toBeChecked();
    expect(await toggle("Detect links")).toBeChecked();
    expect(language()).toHaveValue("auto");
    expect([...language().querySelectorAll("option")].map((option) => option.textContent))
      .toEqual(["Automatically detect", "English (United Kingdom)", "German (Germany)"]);
  });

  it("saves only the setting that was changed", async () => {
    const api = fakeApi();
    render(<TextSettings api={api} />);
    await userEvent.click(await toggle("Keep line breaks"));
    expect(api.set).toHaveBeenLastCalledWith({ keepLineBreaks: false });
    await waitFor(async () => expect(await toggle("Keep line breaks")).not.toBeChecked());
    await userEvent.click(await toggle("Detect links"));
    expect(api.set).toHaveBeenLastCalledWith({ detectLinks: false });
    fireEvent.change(language(), { target: { value: "de-DE" } });
    expect(api.set).toHaveBeenLastCalledWith({ language: "de-DE" });
  });

  it("keeps showing what is saved when a change cannot be", async () => {
    render(<TextSettings api={fakeApi({ set: vi.fn(async () => { throw "disk full"; }) })} />);
    await userEvent.click(await toggle("Detect links"));
    expect(await screen.findByRole("alert")).toHaveTextContent("disk full");
    expect(await toggle("Detect links")).toBeChecked();
  });

  it("still shows a saved language that Windows no longer has", async () => {
    render(<TextSettings api={fakeApi({}, { ...OPTIONS, language: "fr-FR" })} />);
    await toggle("Detect links");
    expect(language()).toHaveValue("fr-FR");
    expect(screen.getByRole("option", { name: "French (France), not installed" })).toBeInTheDocument();
  });

  it("shows a language written wrongly in the settings file as it is", async () => {
    render(<TextSettings api={fakeApi({}, { ...OPTIONS, language: "en_GB" })} />);
    await toggle("Detect links");
    expect(language()).toHaveValue("en_GB");
    expect(screen.getByRole("option", { name: "en_GB, not installed" })).toBeInTheDocument();
  });

  it("shows nothing when there is no app to ask", async () => {
    const api = fakeApi({ load: vi.fn(async () => null) });
    const { container } = render(<TextSettings api={api} />);
    await waitFor(() => expect(api.load).toHaveBeenCalled());
    expect(container).toBeEmptyDOMElement();
  });
});
