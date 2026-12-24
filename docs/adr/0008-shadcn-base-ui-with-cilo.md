# ADR 0008 — shadcn on Base UI with the Cilo palette

- **Status:** Accepted
- **Context:** The foundation shell was hand-styled and showed decorative and
  unfinished controls as if they worked.
- **Decision:** Build the interface from shadcn components on Base UI with
  Tailwind CSS 4, using the palette from the [Cilo](https://cilo.sh/) registry
  (`components.json`, `@cilo`). CleanShot X stays a layout and flow reference
  only, as ADR 0001 requires. Unfinished features are disabled and marked.
- **Consequences:** Component source lives in `src/components/ui` and is ours to
  edit. Cilo is MIT licensed, © 2026 Preline Labs Ltd.; keep that notice with
  any block copied from it. Review registry output before committing it.
