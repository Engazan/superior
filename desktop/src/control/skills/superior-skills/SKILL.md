---
name: superior-skills
description: "Use in Superior to read approved project procedures or propose a reusable procedure for Skill Learning."
---

# Project procedures

Check skill_learning with `superior capabilities`. Run `superior skills list`
then `superior skills get <id>` to read a matching procedure. Verify its
commands against the current checkout. Propose tested steps for user review.
Use category for the description and body for Markdown. Omit secrets.
For a revision include the approved entry ID as numeric base.

```sh
echo '{"title":"Check docs","category":"After editing docs","body":"Run make docs. Check the exit status and links."}' | superior skills propose
```
