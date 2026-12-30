---
name: superior-memory
description: "Use in Superior to find approved project facts or propose a durable decision, convention or solution."
---

# Project memory

Check project_memory with `superior capabilities`. Use `superior memory list`
or `superior memory search "build"` before proposing a fact. Omit credentials
and temporary task details. Send one JSON object for user review.

```sh
echo '{"title":"Build","category":"Solutions","body":"Run make from the repository root."}' | superior memory propose
```

Choose Architecture, Decisions, Preferences, Known Issues, Solutions or Project Conventions.
For a revision include the approved entry ID as numeric base.
