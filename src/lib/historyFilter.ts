/** Searching capture history by what a record holds (SMO-374). */
export type HistoryKind = "all" | "screenshots" | "videos" | "gifs";
export type HistoryFilter = { kind: HistoryKind; query: string };
export const EVERYTHING: HistoryFilter = { kind: "all", query: "" };

type Searched = { createdAtMs: number; width: number; height: number; format: string; pinned: boolean };

/** "1920 x 1080" and "1920 × 1080" are one size. */
const tidy = (text: string) => text.toLowerCase().replace(/(\d)\s*[x×]\s*(\d)/g, "$1x$2");
const two = (n: number) => String(n).padStart(2, "0");

/** Every word of `query` appears in the date, time, size, format or pin. */
export function matchesSearch(entry: Searched, query: string): boolean {
  const at = new Date(entry.createdAtMs);
  const words = tidy([
    at.toLocaleDateString(undefined, { dateStyle: "full" }),
    at.toLocaleDateString(undefined, { dateStyle: "medium" }),
    at.toLocaleDateString("en-GB", { dateStyle: "full" }),
    `${at.getFullYear()}-${two(at.getMonth() + 1)}-${two(at.getDate())}`,
    `${two(at.getHours())}:${two(at.getMinutes())}`,
    at.toLocaleTimeString(),
    `${entry.width} × ${entry.height}`,
    entry.format,
    entry.pinned ? "pinned" : ""
  ].join(" "));
  return tidy(query).split(/\s+/).every((word) => words.includes(word));
}

export function matchesKind(entry: Searched, kind: HistoryKind): boolean {
  if (kind === "all") return true;
  if (kind === "videos") return entry.format.startsWith("video/");
  if (kind === "gifs") return entry.format === "image/gif";
  return entry.format.startsWith("image/") && entry.format !== "image/gif";
}
