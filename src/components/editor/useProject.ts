import { useState } from "react";
import type { Scene, VectorShape } from "../../lib/annotate";
import { NO_FRAME } from "../../lib/frame";
import type { EditorSession } from "../../lib/bridge";
import type { EditorHost } from "./host";

export type Start = Pick<EditorSession, "name" | "scene" | "zoom" | "unsaved" | "hasFile">;

const same = (a: Scene, b: Scene) =>
  JSON.stringify([a.shapes, a.frame]) === JSON.stringify([b.shapes, b.frame]);

/** The name a project file goes by. */
const nameOf = (path: string) => path.split(/[\\/]/).pop()!.replace(/\.owl$/i, "");

/** What of the drawing is in a file, and the project file it belongs to. */
export function useProject(host: EditorHost, start: Start | undefined) {
  // `null` when no file holds what the window started with.
  const [saved, setSaved] = useState<Scene | null>(
    () => start?.unsaved ? null : start?.scene ?? { shapes: [], frame: NO_FRAME }
  );
  const [name, setName] = useState(start?.name ?? null);
  const [hasFile, setHasFile] = useState(start?.hasFile ?? false);

  return {
    saved,
    name,
    hasFile,
    changed: (scene: Scene) => saved === null || !same(scene, saved),
    /** An exported picture keeps the drawing, except of a project, which it cannot reopen. */
    exported: (scene: Scene) => {
      if (name === null) setSaved(scene);
      return name === null;
    },
    /** Write the project: a new file called `as`, or the one it has. */
    write: async (scene: Scene, zoom: number | undefined, drawn: VectorShape[], as?: string) => {
      const path = await host.saveProject(scene, zoom, drawn, as);
      setSaved(scene);
      setHasFile(true);
      setName(nameOf(path));
      return path;
    }
  };
}
