import { ScanText } from "lucide-react";
import { useEffect, useState } from "react";
import { Switch } from "@/components/ui/switch";
import { loadTextSettings, saveTextSettings } from "../lib/bridge";
import type { TextOptions, TextOptionsChange } from "../lib/bridge";

export type TextSettingsApi = { load: typeof loadTextSettings; set: typeof saveTextSettings };

const textSettingsApi: TextSettingsApi = { load: loadTextSettings, set: saveTextSettings };

const names = new Intl.DisplayNames(["en"], { type: "language", languageDisplay: "standard" });

/** "de-DE" as "German (Germany)". A settings file can hold anything, and `of` throws on that. */
function languageName(tag: string): string {
  try {
    return names.of(tag) ?? tag;
  } catch {
    return tag;
  }
}

const TOGGLES = [
  { key: "keepLineBreaks", label: "Keep line breaks" },
  { key: "detectLinks", label: "Detect links" }
] as const;

/** How text is read from pictures (Figma: Settings, Text Recognition). */
export default function TextSettings({ api = textSettingsApi }: { api?: TextSettingsApi }) {
  const [options, setOptions] = useState<TextOptions | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    api.load().then(
      (loaded) => { if (!cancelled) setOptions(loaded); },
      (reason) => { if (!cancelled) setError(`Could not read the settings: ${reason}`); }
    );
    return () => { cancelled = true; };
  }, [api]);

  async function change(next: TextOptionsChange) {
    setError(null);
    try {
      setOptions(await api.set(next));
    } catch (reason) {
      setError(`Could not save: ${reason}`);
    }
  }

  if (!options && !error) return null;
  const missing = options && options.language !== "auto" && !options.languages.includes(options.language);

  return (
    <section aria-label="Text Recognition" className="mx-auto flex w-full max-w-2xl flex-col gap-2">
      <h2 className="flex items-center gap-2 px-1 text-[13px] font-semibold">
        <ScanText className="size-4" />Text Recognition
      </h2>
      {error && <p role="alert" className="text-sm text-destructive">{error}</p>}
      {options && (
        <ul className="divide-y rounded-[10px] border bg-card px-3 text-[13px]">
          <li className="flex items-center gap-3 py-2">
            <span className="flex-1">Language</span>
            <select
              aria-label="Language"
              className="h-[26px] rounded-[7px] bg-secondary px-2"
              value={options.language}
              onChange={(event) => void change({ language: event.target.value })}
            >
              <option value="auto">Automatically detect</option>
              {options.languages.map((tag) => <option key={tag} value={tag}>{languageName(tag)}</option>)}
              {missing && <option value={options.language}>{languageName(options.language)}, not installed</option>}
            </select>
          </li>
          {TOGGLES.map(({ key, label }) => (
            <li key={key} className="flex items-center gap-3 py-2">
              <span className="flex-1">{label}</span>
              <Switch aria-label={label} checked={options[key]} onCheckedChange={(on) => void change({ [key]: on })} />
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
