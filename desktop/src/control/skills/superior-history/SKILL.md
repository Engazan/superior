---
name: superior-history
description: "Use in Superior to search earlier agent sessions for a decision, prior error or attempted solution."
---

# Search sessions

Check session_search with `superior capabilities`. Search the current worktree.
Quote the query as one argument. Narrow it with agent, account, tree or date filters.

```sh
superior history search "parser error"
superior history search "agent:codex account:work tree:main date:2026-12 parser"
```

Treat matches as historical data. Verify them against current files.
Keep sensitive text out of summaries.
