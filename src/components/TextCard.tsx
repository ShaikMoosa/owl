import { Check, ScanText, X } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { copyText } from "../lib/bridge";
import type { TextResult } from "../lib/bridge";

export type Reading =
  | { status: "reading" }
  | { status: "done"; result: TextResult }
  | { status: "failed"; reason: string };

/** "en-GB" as "English". */
function languageName(tag: string): string {
  return new Intl.DisplayNames(["en"], { type: "language" }).of(tag.split("-")[0]) ?? tag;
}

function title(reading: Reading): string {
  if (reading.status === "reading") return "Reading text…";
  if (reading.status === "failed") return "Text could not be read";
  if (!reading.result.text) return "No text found";
  return reading.result.copyError ? "Text read, but not copied" : "Text copied to clipboard";
}

/** What was read, to check, edit and copy again. Give it a new `key` for each read. */
export default function TextCard({ reading, onClose }: { reading: Reading; onClose: () => void }) {
  const [edited, setEdited] = useState<string | null>(null);
  const [note, setNote] = useState<string | null>(null);
  const result = reading.status === "done" ? reading.result : null;
  const text = edited ?? result?.text ?? "";

  const copy = useCallback(async (value: string) => {
    try {
      await copyText(value);
      setNote("Copied again");
    } catch (error) {
      setNote(`Copy failed: ${error}`);
    }
  }, []);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (!(event.ctrlKey || event.metaKey) || event.key.toLowerCase() !== "c" || !text) return;
      // A selection, or the field being edited, is copied by the browser.
      if (event.target instanceof HTMLTextAreaElement || window.getSelection()?.toString()) return;
      event.preventDefault();
      void copy(text);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [copy, text]);

  return (
    <div className="flex w-80 cursor-default flex-col gap-2 rounded-xl border bg-card p-3 text-card-foreground shadow-xl select-text">
      <div className="flex items-center gap-2">
        {result?.text && !result.copyError ? <Check className="size-4 text-emerald-600" /> : <ScanText className="size-4" />}
        <p className="flex-1 text-[13px] font-semibold" role="status">{title(reading)}</p>
        <Button variant="ghost" size="icon-sm" aria-label="Close" onClick={onClose}><X /></Button>
      </div>
      {reading.status === "failed" && <p role="alert" className="text-xs text-destructive">{reading.reason}</p>}
      {result?.copyError && <p role="alert" className="text-xs text-destructive">{result.copyError}</p>}
      {result?.text ? (
        <>
          {edited === null ? (
            <div aria-label="Text found" className="max-h-48 overflow-auto rounded-lg bg-muted p-2 text-[13px] whitespace-pre-wrap">
              {result.text}
            </div>
          ) : (
            <textarea
              aria-label="Text found"
              className="h-40 resize-none rounded-lg border bg-muted p-2 text-[13px]"
              value={edited}
              autoFocus
              onChange={(event) => setEdited(event.target.value)}
            />
          )}
          {result.links.length > 0 && (
            <ul className="flex flex-col gap-1">
              {result.links.map((link) => (
                <li key={link} className="flex items-center gap-2 text-xs">
                  <span className="min-w-0 flex-1 truncate">{link}</span>
                  <Button variant="ghost" size="sm" aria-label={`Copy link ${link}`} onClick={() => void copy(link)}>Copy link</Button>
                </li>
              ))}
            </ul>
          )}
          <div className="flex items-center gap-2">
            <Badge variant="outline">{languageName(result.language)}</Badge>
            {note && <span className="text-xs text-muted-foreground" aria-live="polite">{note}</span>}
            <Button className="ml-auto" variant="secondary" size="sm" onClick={() => void copy(text)}>Copy again</Button>
            {edited === null && <Button variant="secondary" size="sm" onClick={() => setEdited(result.text)}>Edit</Button>}
          </div>
        </>
      ) : (
        result && <p className="text-xs text-muted-foreground">Try an area with clearer or larger text.</p>
      )}
    </div>
  );
}
