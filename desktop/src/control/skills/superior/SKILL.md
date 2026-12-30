---
name: superior
description: "Use when the user asks about Superior commands, pane capabilities, or installation of the Superior command guides."
---

# Superior

Run `superior help` or `superior --help` for syntax. For pane commands, check
`SUPERIOR_ENV=1` and run `superior capabilities` first. Use only enabled
features. If needed, ask the user to enable the feature and open a fresh pane.
Use `"$SUPERIOR_CLI" capabilities` if the shell removed Superior from PATH.
Never print project tokens. SUPERIOR_PANE_ID identifies this pane.
SUPERIOR_WORKSPACE_ID identifies its workspace or worktree.

Commands return JSON. Check stderr on failure. Exit 1 indicates an operation
error. Exit 2 indicates incorrect usage. Help and skill print return text.

Read the matching sibling guide under `../<name>/SKILL.md` before acting.

- superior-agents covers pane control (agent_control).
- superior-orchestrator covers roles, teams and results (agent_control).
- superior-handoff covers worktree checkpoints and transfer (smart_handoff).
- superior-context covers current task notes (smart_handoff).
- superior-history covers session search (session_search).
- superior-memory covers project facts (project_memory).
- superior-skills covers project procedures (skill_learning).

Use `superior skill print` for this guide or `superior skill print superior-handoff`
for a named guide. Only install on request. Prefer Settings → Agents → Superior Skills
to select a specific account. `superior skill install` installs the bundle for
the pane provider (Claude by default outside an agent pane). You can select
one provider with --claude, --codex or --gemini. Check CLAUDE_CONFIG_DIR,
CODEX_HOME or GEMINI_CLI_HOME for that account first.
