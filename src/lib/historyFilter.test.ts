import { matchesSearch } from "./historyFilter";

// Local time, so the words match on any machine.
const entry = {
  createdAtMs: new Date(2026, 11, 25, 14, 30).getTime(), width: 1920, height: 1080, format: "image/png", pinned: true
};

test("a capture is found by date, time, size, format or pin", () => {
  for (const query of ["", "2026-12-25", "december", "14:30", "1920x1080", "1920 × 1080", "1920 x 1080", "PNG", "pinned", "2026-12 1920"]) {
    expect(matchesSearch(entry, query), query).toBe(true);
  }
  for (const query of ["november", "800x600", "2026-12 800"]) {
    expect(matchesSearch(entry, query), query).toBe(false);
  }
});
