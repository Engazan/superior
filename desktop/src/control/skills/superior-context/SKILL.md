---
name: superior-context
description: "Use in Superior to read or update the current task notes before a checkpoint or handoff."
---

# Current task notes

Check smart_handoff with `superior capabilities`. Run `superior context get`.
Verify the task before editing. Only the writer should update notes.
Send changed fields as strings. Use goal, done, decisions, failed, tests, open or next.
Omit secrets. Keep each field within 2000 bytes.

```sh
echo '{"done":"Added parser","next":"Check empty input"}' | superior context update
```

Use `superior handoff checkpoint` to save a new version.
