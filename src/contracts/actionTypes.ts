/** Mirrors `ActionDescriptor` in crates/owl-core/src/actions.rs. */
export type ActionCategory =
  | "capture"
  | "overlay"
  | "library"
  | "editor"
  | "recording"
  | "preferences"
  | "app";

export interface ActionDescriptor {
  id: string;
  label: string;
  description: string;
  category: ActionCategory;
  defaultAccelerator: string | null;
  mutatesData: boolean;
}

export interface ActionSnapshot {
  schemaVersion: number;
  actions: ActionDescriptor[];
}
