import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import Updates, { useUpdates } from "./Updates";
import type { UpdatesApi } from "./Updates";

const SETTINGS = { currentVersion: "0.2.0", configured: true, checkAutomatically: true };
const NEWER = { version: "0.2.1", notes: "Fixes <b>everything</b>." };

function fakeApi(over: Partial<UpdatesApi> = {}): UpdatesApi {
  return {
    load: vi.fn(async () => SETTINGS),
    setAutomatic: vi.fn(async (checkAutomatically: boolean) => ({ ...SETTINGS, checkAutomatically })),
    check: vi.fn(async () => NEWER),
    install: vi.fn(async () => {}),
    ...over
  };
}

function Page({ api }: { api: UpdatesApi }) {
  const updates = useUpdates(api);
  return (
    <>
      <p>offered: {updates.available?.version ?? "nothing"}</p>
      <Updates updates={updates} />
    </>
  );
}

const show = async (api: UpdatesApi) => {
  render(<Page api={api} />);
  await act(async () => {});
};

const press = (name: string) => userEvent.click(screen.getByRole("button", { name }));

describe("Updates", () => {
  it("looks for a newer version once when Owl starts, and offers it", async () => {
    const api = fakeApi();
    await show(api);
    expect(api.check).toHaveBeenCalledTimes(1);
    expect(screen.getByText("offered: 0.2.1")).toBeInTheDocument();
    expect(screen.getByText("Owl 0.2.1 is available.")).toBeInTheDocument();
  });

  it("shows the release notes as text, not as markup", async () => {
    await show(fakeApi());
    expect(screen.getByText("Fixes <b>everything</b>.")).toBeInTheDocument();
  });

  it("says nothing when the start-up check cannot reach the internet", async () => {
    const api = fakeApi({ check: vi.fn(async () => { throw "Could not check for updates: offline"; }) });
    await show(api);
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(screen.getByText("offered: nothing")).toBeInTheDocument();
  });

  it("does not look at start when that is switched off", async () => {
    const api = fakeApi({ load: vi.fn(async () => ({ ...SETTINGS, checkAutomatically: false })) });
    await show(api);
    expect(api.check).not.toHaveBeenCalled();
  });

  it("checks when asked, and says when there is nothing newer", async () => {
    const api = fakeApi({ check: vi.fn(async () => null) });
    await show(api);
    await press("Check for updates");
    expect(await screen.findByText("Owl 0.2.0 is the latest version.")).toBeInTheDocument();
  });

  it("says why a check that was asked for failed", async () => {
    const api = fakeApi({ check: vi.fn(async () => { throw "Could not check for updates: offline"; }) });
    await show(api);
    await press("Check for updates");
    expect(await screen.findByRole("alert")).toHaveTextContent("Could not check for updates: offline");
  });

  it("installs the version it offered", async () => {
    const api = fakeApi();
    await show(api);
    await press("Install and restart");
    expect(api.install).toHaveBeenCalledTimes(1);
  });

  it("says why an update was not installed and lets it be tried again", async () => {
    const api = fakeApi({ install: vi.fn(async () => { throw "Close the Annotate windows first."; }) });
    await show(api);
    await press("Install and restart");
    expect(await screen.findByRole("alert")).toHaveTextContent("Close the Annotate windows first.");
    expect(screen.getByRole("button", { name: "Install and restart" })).toBeEnabled();
  });

  it("saves whether to look at start", async () => {
    const api = fakeApi();
    await show(api);
    await userEvent.click(screen.getByRole("switch", { name: "Check when Owl starts" }));
    expect(api.setAutomatic).toHaveBeenCalledWith(false);
    expect(screen.getByRole("switch", { name: "Check when Owl starts" })).not.toBeChecked();
  });

  it("says a build with no signing key cannot update itself, and never looks", async () => {
    const api = fakeApi({ load: vi.fn(async () => ({ ...SETTINGS, configured: false })) });
    await show(api);
    expect(screen.getByText("This build of Owl cannot update itself.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Check for updates" })).not.toBeInTheDocument();
    expect(api.check).not.toHaveBeenCalled();
  });

  it("shows nothing when there is no app to ask", async () => {
    render(<Page api={fakeApi({ load: vi.fn(async () => null) })} />);
    await act(async () => {});
    expect(screen.queryByRole("heading", { name: "Updates" })).not.toBeInTheDocument();
  });
});
