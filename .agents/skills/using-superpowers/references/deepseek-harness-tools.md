# DeepSeek Harness tool notes

DeepSeek Harness (DSH) exposes these skills under their plain kebab-case
names. When a Superpowers document says `superpowers:X`, call the `skill` tool
with `{"name":"X"}` — without the prefix. Follow relative links using the base
directory reported in the skill tool result.

## Tool equivalents

| Superpowers vocabulary | DeepSeek Harness |
|---|---|
| `Skill` | `skill` (loads the full body on demand) |
| `TodoWrite` | `todo_write` (send the complete list each time) |
| `Read`, `Write`, `Edit` | `read`, `write`, `edit`; use `apply_patch` for multi-hunk changes |
| `Glob`, `Grep` | `glob`, `grep` |
| `Bash` | `pwsh` on Windows; use Git Bash for the upstream `.sh` scripts (below) |
| `WebSearch`, `WebFetch` | `web_search`, `web_fetch` |
| `AskUserQuestion` | `ask_user_question` |
| `Agent` / `Task` (fresh subagent) | `subagent` |
| Follow up with an existing subagent | `send_message` (same agent name resumes it) |
| Wait for a subagent | `wait_agent`; use `list_agents` to reconcile status |
| `EnterWorktree` / `ExitWorktree` | `enter_worktree` / `exit_worktree` when the session is in a Git checkout |

`subagent` starts a child with a fresh context — give it a complete,
self-contained prompt, as the Superpowers dispatch templates require. Do not
use `subagent_fork` for implementers or reviewers: it inherits this
conversation. Use `list_subagent_models` to find authorized provider/model
routes before choosing a model; only pass `provider`, `model`, and
`reasoning_effort` values that the tool reports. `subagent` immediately returns
an agent name; completion arrives as a notification, and `send_message` can
continue the same agent for a fix round. DSH has no close-agent tool.

## Shell and scripts on Windows

The `pwsh` tool runs PowerShell, not Bash. On this machine Git Bash is installed
at `C:\Program Files\Git\bin\bash.exe`, so invoke the skills' `.sh` scripts and
POSIX helper scripts through it. Inside Git Bash use `/c/...` paths:

```powershell
& 'C:\Program Files\Git\bin\bash.exe' -lc 'cd "/c/path/to/owl-app" && bash .agents/skills/subagent-driven-development/scripts/sdd-workspace docs/plans/example.md'
```

The `bash` command on Windows' PATH may be a WSL launcher rather than Git Bash;
use the installed Git Bash executable explicitly. Each DSH shell call is a
fresh process, so do not rely on a previous `cd`; pass the working directory
each time. For a background server, use the `pwsh` tool's background option
with the Git Bash command instead of an interactive shell.

## Session notes

- The DSH workspace can be the parent `Owl` directory while the Git repository
  is `owl-app/`. Git-dependent Superpowers scripts must run from inside the
  repository working tree (or use their `-C DIR` option). If a new session is
  opened directly in `owl-app/`, tool working directories are already inside
  the repository.
- If the tool list differs from this table, trust the actual tool list and its
  schemas. If context is compacted and the bootstrap is no longer in view,
  load `using-superpowers` again.
- DSH-specific note for reviewers: tool names such as `subagent` and `pwsh`
  are harness vocabulary, not part of the project's product surface.
