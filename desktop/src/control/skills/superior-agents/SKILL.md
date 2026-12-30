---
name: superior-agents
description: "Use in Superior to inspect panes, read output, prompt an agent, send keys, start an agent or wait for its response."
---

# Control Superior panes

Check `superior capabilities` for agent_control. Match workspace and account before sending anything.
Use `superior agent result --current` for your last answer. For other panes use
`superior agent result <pane>`. Ask before interrupting an agent or approving actions.
Use --any to wait for the first of several panes. The --until values are working, waiting, done, idle and settled.

## See the panes

```bash
superior agent list
superior agent get <pane>
superior agent get --current
```

Each entry has `id`, `kind` (`claude`, `codex`, `gemini`, `shell` or `preset`), `account`, `title`, `state`, `ready`, `user_typing`, `queued`, `workspace`, `workspace_name` and `cwd`. In `list`, `current: true` marks your own pane. `user_typing: true` means the user has an unfinished draft in that pane. `queued: true` means your prompt waits to go in.

`<pane>` is the full `id` or a unique prefix of at least 4 characters. Read ids from the JSON. Do not guess them.

States:

- `working`: the agent works on a turn.
- `waiting`: the agent shows a question or an approval dialog.
- `done`: the agent finished a turn that the user did not look at yet.
- `idle`: the agent waits for a prompt.
- `exited`: the process stopped.

For a shell, `working` only means that output arrived in the last second.

## Read the output of a pane

```bash
superior agent read <pane> --lines 120
superior agent read <pane> --visible
```

`read` returns plain text. Soft wraps are joined. Without `--visible`, it includes the scrollback. Full-screen programs (most agent CLIs) keep only the visible screen. If the answer you need is longer, ask the agent to write it to a file and reply only with the path, then read the file.

## Prompt an agent

```bash
superior agent prompt <pane> "Review the current diff and list only real problems." --wait --timeout 600000
echo "long prompt" | superior agent prompt <pane> - --wait
```

`prompt` pastes the text and presses Enter. If the user is typing in that pane, the prompt waits until they send or clear their draft (at most 60 seconds), so it never mixes with their text. Then the result has `queued: true`. With `--wait`, the agent must start work within 5 seconds (else the error is `prompt_stalled`), then the command waits until the agent is `idle`, `done`, `waiting` or `exited`. Without `--timeout`, it waits with no limit.

Rules:

- `prompt` refuses an agent in the `waiting` state (`agent_waiting`). Read its screen, and ask the user before you answer a question or an approval for them.
- You cannot prompt your own pane.
- A timeout does not prove that the prompt failed. Read the pane before you send the prompt again.

## Send keys

```bash
superior agent keys <pane> esc
superior agent keys <pane> down enter
superior agent keys <pane> ctrl+c
```

Key names: `enter`, `esc`, `tab`, `backspace`, `space`, `up`, `down`, `left`, `right`, `ctrl+<letter>`, or one character. Keys also go to shells: be careful.

## Wait for a state

```bash
superior agent wait <pane> --timeout 600000
superior agent wait <pane> --until waiting --timeout 120000
```

Without `--until`, `wait` stops at `idle`, `done`, `waiting` or `exited`.

## Start an agent

```bash
superior agent start --kind codex
superior agent start --profile work --prompt "Write tests for src/parser.rs" --wait --timeout 900000
```

`start` opens a new pane with an agent account in your workspace. Give `--workspace <id>` for a different workspace. `--kind` picks the default account of `claude`, `codex` or `gemini`. `--profile` picks an account by its name, its label or its id. With `--prompt`, the command waits until the agent shows its prompt, then sends the prompt.

Start agents only when the user asks for it. When your instructions make you the orchestrator and tell you to start roles, the user asked for it.

## Safety

- Do not close, stop or interrupt panes that you did not start, unless the user asks.
- Do not answer approval dialogs of other agents without the user's consent.
- Keep prompts to other agents self-contained: they do not see your conversation.
