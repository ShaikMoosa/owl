import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { render } from "@testing-library/react";
import AnnotateWindow from "./AnnotateWindow";
import { drag, fakeHost, hash } from "./testHost";
import type { Shape } from "../../lib/annotate";
import { counterNumbers } from "../../lib/strokes";

async function open() {
  localStorage.clear();
  const fake = fakeHost();
  render(<AnnotateWindow outputHash={hash} host={fake.host} />);
  await screen.findByRole("img", { name: "Capture being annotated" });
  await userEvent.click(screen.getByRole("button", { name: "Counter" }));
  return fake;
}

const click = (x: number, y: number) => drag([x, y], [x, y]);
const menu = () => userEvent.click(screen.getByRole("button", { name: "Numbering" }));

/** The numbers on the counters of the drawing as it would be autosaved or saved. */
async function numbers(host: ReturnType<typeof fakeHost>["host"]) {
  await userEvent.keyboard("{Control>}s{/Control}");
  await userEvent.selectOptions(screen.getByRole("combobox", { name: "Format" }), "owl");
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  const shapes = host.saveProject.mock.lastCall![0].shapes as Shape[];
  return [...counterNumbers(shapes).values()];
}

test("the next counter can start again at 1", async () => {
  const { host } = await open();
  click(40, 40);
  click(100, 40);
  await menu();
  await userEvent.click(screen.getByRole("button", { name: "Next counter starts at 1" }));
  click(160, 40);
  click(220, 40);
  expect(await numbers(host)).toEqual([1, 2, 1, 2]);
});

test("a counter already placed can be made to start at 1, and undone", async () => {
  const { host } = await open();
  click(40, 40);
  click(100, 40);
  click(160, 40);
  // The last one placed is the selected one.
  await menu();
  await userEvent.click(screen.getByRole("button", { name: "This counter starts at 1" }));
  expect(screen.getByRole("button", { name: "This counter starts at 1" })).toHaveAttribute("aria-pressed", "true");
  await userEvent.keyboard("{Escape}{Escape}");
  expect(await numbers(host)).toEqual([1, 2, 1]);
});

test("a counter's size is set with its style", async () => {
  await open();
  click(40, 40);
  await userEvent.click(screen.getByRole("button", { name: "Style" }));
  expect(screen.getByRole("slider", { name: "Width" })).toBeEnabled();
});
