import { invoke } from "@tauri-apps/api/core";
import snapshot from "../../contracts/actions.golden.json";
import type { ActionDescriptor, ActionSnapshot } from "../contracts/actionTypes";

const browserSnapshot = snapshot as ActionSnapshot;

/** True only when the renderer is hosted by Tauri. */
export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

/**
 * Read the Rust-owned action registry. In a plain browser (design preview,
 * unit tests) the versioned contract snapshot is the deterministic fallback.
 */
export async function listActions(): Promise<ActionDescriptor[]> {
  if (isTauriRuntime()) return invoke<ActionDescriptor[]>("list_actions");
  return browserSnapshot.actions;
}

export async function describeAction(id: string): Promise<ActionDescriptor> {
  if (isTauriRuntime()) return invoke<ActionDescriptor>("describe_action", { id });
  const action = browserSnapshot.actions.find((candidate) => candidate.id === id);
  if (!action) throw new Error(`unknown action: ${id}`);
  return action;
}
