import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import RecoveryWindow from "./RecoveryWindow";

const rows = [
  { id: "a".repeat(32), title: "Launch notes.owl", project: true, changes: 2, problem: null },
  { id: "b".repeat(32), title: "Unsaved capture", project: false, changes: 1, problem: null },
  { id: "c".repeat(32), title: "Unreadable autosave", project: false, changes: 0, problem: "It was kept on this PC." }
];

const api = () => ({ list: vi.fn(async () => rows), reopen: vi.fn(async () => {}), close: vi.fn(async () => {}) });

test("lists what was left unsaved and reopens what is ticked", async () => {
  const fake = api();
  render(<RecoveryWindow api={fake} />);
  expect(await screen.findByText("Owl closed unexpectedly")).toBeInTheDocument();
  expect(screen.getByText("Annotate project · 2 unsaved changes")).toBeInTheDocument();
  expect(screen.getByText("Annotate · 1 unsaved change")).toBeInTheDocument();
  expect(screen.getByText("It was kept on this PC.")).toBeInTheDocument();
  expect(screen.getByRole("checkbox", { name: /Unreadable/ })).toBeDisabled();
  await userEvent.click(screen.getByRole("checkbox", { name: /Unsaved capture/ }));
  await userEvent.click(screen.getByRole("button", { name: "Reopen" }));
  expect(fake.reopen).toHaveBeenCalledWith(["a".repeat(32)]);
});

test("Skip closes and reopens nothing", async () => {
  const fake = api();
  render(<RecoveryWindow api={fake} />);
  await screen.findByText("Launch notes.owl");
  await userEvent.click(screen.getByRole("button", { name: "Skip" }));
  expect(fake.close).toHaveBeenCalled();
  expect(fake.reopen).not.toHaveBeenCalled();
});

test("says why work could not be reopened", async () => {
  const fake = { ...api(), reopen: vi.fn(async () => { throw "the capture could not be read"; }) };
  render(<RecoveryWindow api={fake} />);
  await screen.findByText("Launch notes.owl");
  await userEvent.click(screen.getByRole("button", { name: "Reopen" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("could not be read");
});
