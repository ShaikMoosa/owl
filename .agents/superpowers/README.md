# Superpowers for Owl

Owl uses [Superpowers](https://github.com/obra/superpowers) v7.1.0 as its
software-development workflow skill library. The skills are vendored under
`.agents/skills`, a project skill root discovered natively by DeepSeek Harness.
No profile plugin or global installation is required.

## Provenance

- Upstream repository: <https://github.com/obra/superpowers>
- Upstream tag and commit: v7.1.0 at
  `522986dabe61efd8bee711a6ffe30df679cf6195`
- Source directory: `skills/` (15 skills)
- Vendored on: 2026-12-20
- License: MIT. The upstream license text is in
  [`.agents/skills/LICENSE`](../skills/LICENSE).
- Machine-readable pin: [`UPSTREAM.json`](UPSTREAM.json)

## Local adaptations

The skill bodies are otherwise upstream text. Two changes make them work in
DeepSeek Harness:

1. DeepSeek Harness skill names are plain kebab-case (`brainstorming`), not
   namespaced (`superpowers:brainstorming`). The `superpowers:` prefix was
   removed from references in the copied text files.
2. `using-superpowers` now lists a DeepSeek Harness platform reference:
   [`deepseek-harness-tools.md`](../skills/using-superpowers/references/deepseek-harness-tools.md).
   It maps Superpowers tool vocabulary to DSH tools and explains how to run the
   upstream Bash scripts through Git Bash on Windows.

`AGENTS.md` supplies the session-start bootstrap that other harnesses receive
from a SessionStart hook: the agent is told to load `using-superpowers` at the
start of software-development work. Owl's own rules take precedence over the
skills.

## Updating

1. Fetch a reviewed upstream release from
   <https://github.com/obra/superpowers> and note its tag and full commit SHA.
2. Replace the contents of `.agents/skills` with that release's `skills/`
   directory and refresh `.agents/skills/LICENSE`.
3. Reapply the two adaptations above: strip the `superpowers:` prefix from
   copied text files, add `deepseek-harness-tools.md`, and list it in the
   `using-superpowers` platform section.
4. Update `UPSTREAM.json` and this file, then check that all 15 skill
   directories have a `SKILL.md` with a plain kebab-case `name` and a
   `description`.

Upstream's visual companion may send its version to the upstream project to
display a logo. Set `SUPERPOWERS_DISABLE_TELEMETRY` to a true value in the
environment that launches the companion if that optional request is not wanted.
