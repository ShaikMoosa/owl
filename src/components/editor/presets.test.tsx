import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import AnnotateWindow from "./AnnotateWindow";
import spotlightIcon from "../../assets/annotate/spotlight.svg";
import { drag, fakeHost, hash } from "./testHost";

async function open() {
  localStorage.clear();
  const fake = fakeHost();
  render(<AnnotateWindow outputHash={hash} host={fake.host} />);
  await screen.findByRole("img", { name: "Capture being annotated" });
  return fake;
}

const click = (name: string) => userEvent.click(screen.getByRole("button", { name }));
const panel = () => within(screen.getByRole("region", { name: "Style" }));

/** The shapes Copy sends to Rust now. */
async function copied(host: Awaited<ReturnType<typeof open>>["host"]) {
  await click("Copy");
  return host.copy.mock.lastCall![1] as { style: Record<string, unknown>; shadow?: boolean; kind: unknown }[];
}

const BLUE = { r: 47, g: 107, b: 242 };

test("a preset sets width, opacity and shadow of the next shape, keeping colour and arrow style", async () => {
  const { host } = await open();
  await click("Color");
  await click("Blue");
  await click("Style");
  await click("Curved arrow");
  await userEvent.click(panel().getByRole("button", { name: "Soft" }));
  drag([20, 30], [120, 90]);

  const [arrow] = await copied(host);
  expect(arrow.style).toMatchObject({ stroke_width: 6, opacity: 50, stroke: BLUE });
  expect(arrow.shadow).toBeUndefined();
  expect(arrow.kind).toMatchObject({ Arrow: { curved: true } });
});

test("a preset restyles the selected shape as one undo step", async () => {
  const { host } = await open();
  drag([20, 30], [120, 90]);
  await click("Style");
  await userEvent.click(panel().getByRole("button", { name: "Bold" }));

  const [bold] = await copied(host);
  expect(bold.style).toMatchObject({ stroke_width: 8, opacity: 100 });
  expect(bold.shadow).toBe(true);

  await userEvent.keyboard("{Control>}z{/Control}");
  const [before] = await copied(host);
  expect(before.style).toMatchObject({ stroke_width: 4, opacity: 100 });
  expect(before.shadow).toBeUndefined();
});

test("the preset that matches the style in hand shows as chosen", async () => {
  await open();
  await click("Style");
  const chosen = () => ["Thin", "Bold", "Soft"].filter(
    (name) => panel().getByRole("button", { name }).getAttribute("aria-pressed") === "true");

  expect(chosen()).toEqual([]);
  await userEvent.click(panel().getByRole("button", { name: "Thin" }));
  expect(chosen()).toEqual(["Thin"]);
  await userEvent.click(panel().getByRole("switch", { name: "Draw shadow" }));
  expect(chosen()).toEqual([]);
});

test("the Width menu offers ready-made stroke widths", async () => {
  const { host } = await open();
  await click("Width");
  const menu = within(screen.getByRole("region", { name: "Width" }));
  expect(menu.getAllByRole("button").map((button) => button.textContent))
    .toEqual(["2 px", "4 px", "6 px", "8 px", "12 px", "16 px"]);
  await userEvent.click(menu.getByRole("button", { name: "12 px" }));
  drag([20, 30], [120, 90]);

  expect((await copied(host))[0].style).toMatchObject({ stroke_width: 12 });
});

test.each(["#12", "#GGGGGG", "F5245F", "#F5245FAA", "red"])(
  "the HEX value %s is not applied, and the field goes back",
  async (typed) => {
    const { host } = await open();
    drag([20, 30], [120, 90]);
    await click("Color");
    const field = screen.getByRole("textbox", { name: "Hex color" });
    await userEvent.clear(field);
    await userEvent.type(field, typed);
    await userEvent.tab();

    expect(field).toHaveValue("#F5245F");
    expect((await copied(host))[0].style).toMatchObject({ stroke: { r: 245, g: 36, b: 95 } });
  }
);

test("the style button shows the spotlight while it is in hand", async () => {
  await open();
  await click("Spotlight");
  expect(screen.getByRole("button", { name: "Style" }).querySelector("img")).toHaveAttribute("src", spotlightIcon);
});

test("a highlight is the design's 45 % wash, whatever the drawing opacity", async () => {
  const { host } = await open();
  await click("Style");
  await userEvent.click(panel().getByRole("button", { name: "Soft" }));
  await click("Highlighter");
  drag([20, 30], [120, 50]);

  // Highlights are a layer of their own, under the drawing surface.
  expect(document.querySelector(".annotate-highlights [data-shape]")).toHaveAttribute("opacity", "0.45");
  expect((await copied(host))[0].style).toMatchObject({ opacity: 45 });
});
