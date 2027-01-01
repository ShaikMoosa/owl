import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import TextCard from "./TextCard";

const HOSTILE = '<img src="x" onerror="alert(1)">';

describe("TextCard", () => {
  it("shows what was read from a picture as text, never as markup", () => {
    const { container } = render(
      <TextCard
        reading={{ status: "done", result: { text: HOSTILE, lines: [], links: [HOSTILE], language: "en-US", copyError: null } }}
        onClose={() => {}}
      />
    );
    expect(screen.getByLabelText("Text found")).toHaveTextContent(HOSTILE);
    expect(container.querySelector("img[src='x']")).toBeNull();
  });
});
