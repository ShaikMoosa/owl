import { fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";
import { describe, expect, it } from "vitest";
import { Button, Icon, IconButton, SelectField, Slider, TextField, Toast } from "./ui";

function FieldHarness() {
  const [name, setName] = useState("Maya Chen");
  const [quality, setQuality] = useState("high");
  const [padding, setPadding] = useState(10);
  return (
    <>
      <TextField label="Full name" hint="Shown on shared captures" value={name} onChange={(event) => setName(event.currentTarget.value)} />
      <SelectField label="Upload quality" value={quality} onChange={setQuality} options={[{ value: "high", label: "High quality" }, { value: "small", label: "Smaller file" }]} />
      <Slider label="Padding" value={padding} min={0} max={20} suffix="%" onChange={setPadding} />
      <IconButton label="Dismiss preview"><Icon name="x" /></IconButton>
      <Button disabled>Unavailable action</Button>
      <Toast message="Saved locally" />
      <div data-testid="state">{name}|{quality}|{padding}</div>
    </>
  );
}

describe("Owl UI primitives", () => {
  it("wires text, select and range controls through accessible labels", () => {
    render(<FieldHarness />);
    fireEvent.change(screen.getByLabelText("Full name"), { target: { value: "Ravi Shah" } });
    fireEvent.change(screen.getByLabelText("Upload quality"), { target: { value: "small" } });
    fireEvent.change(screen.getByLabelText("Padding"), { target: { value: "16" } });
    expect(screen.getByTestId("state")).toHaveTextContent("Ravi Shah|small|16");
    expect(screen.getByText("Shown on shared captures")).toBeInTheDocument();
    expect(screen.getByText("16%")).toBeInTheDocument();
  });

  it("provides named icon buttons, disabled states and status feedback", () => {
    render(<FieldHarness />);
    expect(screen.getByRole("button", { name: "Dismiss preview" })).toBeEnabled();
    expect(screen.getByRole("button", { name: "Unavailable action" })).toBeDisabled();
    expect(screen.getByText("Saved locally").closest('[role="status"]')).toBeInTheDocument();
  });
});
