import { useState } from "react";
import type { Scene, VectorShape } from "../../lib/annotate";
import { NO_FRAME } from "../../lib/frame";
import type { EditorSession } from "../../lib/bridge";
import type { EditorHost } from "./host";

export type Start = Pick<EditorSession, "name" | "scene" | "zoom" | "unsaved" | "hasFile">;

const same = (a: Scene, b: Scene) =>
  JSON.stringify([a.shapes, a.frame]) === JSON.stringify([b.shapes, b.frame]);

/** How many things differ: shapes added, changed or removed, and the framing. */
function differences(now: Scene, saved: Scene | null) {
  if (saved === null) return Math.max(1, now.shapes.length);
  if (same(now, saved)) return 0;
  const old = new Map(saved.shapes.map((shape) => [shape.id, JSON.stringify(shape)]));
  const edited = now.shapes.filter((shape) => old.get(shape.id) !== JSON.stringify(shape)).length;
  const removed = saved.shapes.filter((shape) => !now.shapes.some((other) => other.id === shape.id)).length;
  const framed = JSON.stringify(now.frame) === JSON.stringify(saved.frame) ? 0 : 1;
  // A change of order alone is one.
  return Math.max(1, edited + removed + framed);
}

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
    changes: (scene: Scene) => differences(scene, saved),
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
