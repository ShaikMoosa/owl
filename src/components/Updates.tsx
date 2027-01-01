import { Download } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { Switch } from "@/components/ui/switch";
import { checkForUpdate, installUpdate, loadUpdateSettings, setUpdateCheck } from "../lib/bridge";
import type { AvailableUpdate, UpdateSettings } from "../lib/bridge";

export type UpdatesApi = {
  load: typeof loadUpdateSettings;
  setAutomatic: typeof setUpdateCheck;
  check: typeof checkForUpdate;
  install: typeof installUpdate;
};

const updatesApi: UpdatesApi = {
  load: loadUpdateSettings,
  setAutomatic: setUpdateCheck,
  check: checkForUpdate,
  install: installUpdate
};

/**
 * What Owl knows about newer versions. Held by the app, so the check made when
 * Owl starts can be offered in the sidebar and again in Settings.
 */
export function useUpdates(api: UpdatesApi = updatesApi) {
  const [settings, setSettings] = useState<UpdateSettings | null>(null);
  const [available, setAvailable] = useState<AvailableUpdate | null>(null);
  const [status, setStatus] = useState<"idle" | "checking" | "latest" | "installing">("idle");
  const [error, setError] = useState<string | null>(null);
  const looked = useRef(false);

  useEffect(() => {
    let cancelled = false;
    api.load().then(
      (loaded) => {
        if (cancelled || !loaded) return;
        setSettings(loaded);
        if (!loaded.configured || !loaded.checkAutomatically || looked.current) return;
        looked.current = true;
        // Unasked, so a failure says nothing: being offline is not news.
        api.check().then(setAvailable, () => {});
      },
      (reason) => { if (!cancelled) setError(`Could not read the settings: ${reason}`); }
    );
    return () => { cancelled = true; };
  }, [api]);

  async function check() {
    setError(null);
    setStatus("checking");
    try {
      const found = await api.check();
      setAvailable(found);
      setStatus(found ? "idle" : "latest");
    } catch (reason) {
      setStatus("idle");
      setError(String(reason));
    }
  }

  async function install() {
    setError(null);
    setStatus("installing");
    try {
      await api.install();
    } catch (reason) {
      setStatus("idle");
      setError(String(reason));
    }
  }

  async function setAutomatic(on: boolean) {
    setError(null);
    try {
      setSettings(await api.setAutomatic(on));
    } catch (reason) {
      setError(`Could not save: ${reason}`);
    }
  }

  return { settings, available, status, error, check, install, setAutomatic };
}

/** What the section says about this build and any newer one. */
function summary({ settings, available, status }: ReturnType<typeof useUpdates>) {
  if (!settings?.configured) return "This build of Owl cannot update itself.";
  if (available) return `Owl ${available.version} is available.`;
  if (status === "latest") return `Owl ${settings.currentVersion} is the latest version.`;
  return `You have Owl ${settings.currentVersion}.`;
}

function buttonLabel({ available, status }: ReturnType<typeof useUpdates>) {
  if (status === "checking") return "Checking…";
  if (status === "installing") return "Installing…";
  return available ? "Install and restart" : "Check for updates";
}

/** The Updates section of Settings. Figma has no screen for it. */
export default function Updates({ updates }: { updates: ReturnType<typeof useUpdates> }) {
  const { settings, available, status, error } = updates;
  if (!settings && !error) return null;
  const busy = status === "checking" || status === "installing";

  return (
    <section aria-label="Updates" className="mx-auto flex w-full max-w-2xl flex-col gap-2">
      <h2 className="flex items-center gap-2 px-1 text-[13px] font-semibold">
        <Download className="size-4" />Updates
      </h2>
      {error && <p role="alert" className="text-sm text-destructive">{error}</p>}
      {settings && (
        <ul className="divide-y rounded-[10px] border bg-card px-3 text-[13px]">
          <li className="flex items-center gap-3 py-2">
            <span className="flex-1">{summary(updates)}</span>
            {settings.configured && (
              <button
                type="button"
                className="h-[26px] rounded-[7px] bg-secondary px-3 disabled:opacity-50"
                disabled={busy}
                onClick={() => void (available ? updates.install() : updates.check())}
              >
                {buttonLabel(updates)}
              </button>
            )}
          </li>
          {available?.notes && (
            <li className="max-h-40 overflow-y-auto whitespace-pre-wrap py-2 text-muted-foreground">{available.notes}</li>
          )}
          {settings.configured && (
            <li className="flex items-center gap-3 py-2">
              <span className="flex-1">Check when Owl starts</span>
              <Switch
                aria-label="Check when Owl starts"
                checked={settings.checkAutomatically}
                onCheckedChange={(on) => void updates.setAutomatic(on)}
              />
            </li>
          )}
        </ul>
      )}
    </section>
  );
}
