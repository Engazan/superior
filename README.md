<div align="center">

# Superior

A minimal desktop core. Open a local or SSH-backed project folder and run agent CLIs (`claude`, `codex`, `gemini`) inside it, with live output in an embedded, tabbed terminal.

[![Download](https://img.shields.io/github/v/release/Engazan/superior?label=Download&style=for-the-badge&logo=github)](https://github.com/Engazan/superior/releases)
[![License](https://img.shields.io/badge/License-MIT-blue?style=for-the-badge)](#license)
![Platforms](https://img.shields.io/badge/Platforms-macOS%20%7C%20Windows%20%7C%20Linux-lightgrey?style=for-the-badge)

### ⬇️ [**Download the latest release**](https://github.com/Engazan/superior/releases)

![Superior application preview](docs/app-preview.png)

</div>

## Install

### macOS

Release builds are **signed with a Developer ID and notarized by Apple**, so they open
with a normal double-click — no Gatekeeper warning.

If you ever hit *"Superior is damaged and can't be opened"* (only happens with an older,
unsigned build, or a download that kept its quarantine flag), strip the flag once from a
terminal:

```bash
xattr -dr com.apple.quarantine /Applications/Superior.app
```

### Windows

The Windows build is unsigned, so SmartScreen may warn on first run — choose
**More info → Run anyway**.

## Project structure

The repository is split into three applications, each with its own dependencies
and commands:

- [`desktop/`](desktop/) — Rust + GPUI desktop app, including source, build scripts,
  packaging assets and configuration.
- [`mobile/`](mobile/README.md) — Expo / React Native companion for iOS and Android.
- [`server/`](server/README.md) — encrypted relay connecting the desktop and mobile apps.

The main README, changelog and shared documentation remain at the repository root.
GitHub CI and release workflows remain in [`.github/workflows/`](.github/workflows/)
and build the desktop app from `desktop/`.

## Stack

Rust + [GPUI](https://www.gpui.rs) for the UI, with `alacritty_terminal` for the PTY and
terminal emulation. Packages are built with `cargo-packager` (Windows, Linux) and
`desktop/build/package-mac.sh` (macOS: sign, notarize, dmg and zip).

## Scripts

Run the desktop commands from `desktop/` (Rust stable):

```bash
cd desktop
cargo run              # launch the app
cargo test             # unit tests
cargo build --release  # optimized build

cargo install cargo-packager --locked
./build/package-mac.sh                                   # macOS dmg/zip
cargo packager --release --formats nsis                  # Windows installer
cargo packager --release --formats deb,appimage          # Linux AppImage/deb
python3 build/release.py mac|win|linux                   # release names + updater metadata
```

Builds run per-platform on their native OS (CI uses a macOS/Windows/Linux matrix —
see `.github/workflows/ci.yml` and `release.yml`). Linux needs the X11/Wayland,
xkbcommon, Vulkan and fontconfig development packages listed in the workflows.
Releases keep the former Electron asset names and `latest*.yml` metadata, so
existing Electron installs offer the Rust app as their next update.

## How it works

- **Open from folder** → native directory picker (main process). The chosen path is
  validated and persisted to `workspaces.json` under the app's `userData` dir, then
  restored on next launch.
- **Remote SSH workspace** → stores an SSH host/alias plus remote path and launches
  terminals through the system `ssh` client in that directory. Credentials, keys
  and passphrases stay owned by your normal SSH config/agent.
- **Open Claude / Codex / Gemini** → spawns the CLI through the host shell with `cwd`
  set to the workspace. On macOS/Linux that's a *login shell* (`$SHELL -l -c <cmd>`,
  falling back to `/bin/bash`) so your real `PATH` (e.g. `~/.local/bin`, nvm) is
  available even when launched from Finder; on Windows it's `cmd.exe /c <cmd>`
  (and a plain terminal opens PowerShell).
- Each launched agent gets its own terminal pane; Claude, Codex, Gemini and custom
  presets can run side by side in the same tab.

### Superior Skills

Open **Settings → Agents → Superior Skills**. Use **Preview** to read the
eight command guides. Check the account and destination before you select
**Install**. Accounts with the same destination share one row. To add a
custom location, add its account under **Accounts** first.

| Agent | Default destination | Custom destination |
|---|---|---|
| Claude Code | `~/.claude/skills` | `$CLAUDE_CONFIG_DIR/skills` |
| Codex | `~/.codex/skills` | `$CODEX_HOME/skills` |
| Gemini CLI | `~/.gemini/skills` | `$GEMINI_CLI_HOME/.gemini/skills` |

**Install all** includes default accounts and can create their folders.
**Update all** upgrades existing outdated bundles. Startup updates are off
by default. **Uninstall** removes only recognized, unchanged guides.
Superior preserves local edits and unrelated files. Use **Refresh** after
external changes. Open a new agent pane to load the guides.

Use `superior skill print superior-handoff` to preview one guide in a terminal.
Use `superior skill install` in a new agent pane for its account. Outside an
agent pane the default is Claude Code. Select a provider with `--claude`,
`--codex` or `--gemini` and set its account variable for a custom location.
The CLI stops if it finds a conflicting guide. Settings can install the
remaining guides separately.

The guides cover pane control, teams, handoffs, history, memory, task context,
project procedures and general commands. Installation leaves permissions and
project settings unchanged. In a pane with agent control, run
`superior capabilities` to check which features are available.

### Project intelligence

All four features start **off** for each project, including after an upgrade.
Open **Settings → Intelligence**. Select a local project. Turn on only the
features you want. Its worktrees and agent accounts share the selected features.

- **Session Search** indexes new user and assistant messages from Claude,
  Codex and Gemini. Open **Search** or select **Session Search** in the command
  palette. Select a result to open the message in its chat. If the chat is
  closed, Superior shows the saved message. Combine words with
  filters such as `agent:codex account:work tree:main date:2026-12` (UTC).
  **Import project history** reads older logs for open sessions and logs that
  identify this project or one of its worktrees in configured accounts.
  It skips closed logs without a matching project path.
- **Project Memory** shares approved notes. Use **Manage → Add** to write a
  note. Save it for review. Select **Approve** to share it.
- **Smart Handoff** carries the original task and agent updates across account
  switches. Set up the usage limit rule separately in **Settings → Agents**.
  The usual handoff still works if project notes are unavailable.
- **Skill Learning** lets an agent propose a Markdown procedure. Review the
  conditions, steps, commands and checks before approval. Edits go back to
  **Pending**. The last approved version stays active until you approve the
  update. **Versions** shows earlier revisions. Superior never runs these
  procedures itself.

On the first task sent through chat or by Superior in an agent pane, Superior
adds approved notes and a list of available skills if enabled. An agent can
use the CLI to read more details or suggest changes. Direct terminal input
stays unchanged. Enable agent control in **Settings → Agents** for CLI access.
Open a new agent pane after first enabling a feature. Each new agent pane gets
its own project access token. The active agent handles proposals and progress
updates. This can use extra tokens. No separate model or API key is required.

Run these commands in an agent pane. Write operations read a JSON object
from standard input. Set `base` to an approved entry ID to propose a revision.

```sh
superior history search "reconnect agent:codex"
superior memory list
superior memory search "build"
echo '{"title":"Build","category":"Project Conventions","body":"Build from desktop."}' | superior memory propose
superior skills list
superior skills get 1
echo '{"title":"Test","category":"Desktop tests","body":"After a desktop change, run cargo test in desktop. Check the exit code."}' | superior skills propose
superior context get
echo '{"goal":"Fix reconnect","done":"Added a test","decisions":"Keep retries bounded","failed":"Fixed delay","tests":"Passed","open":"Check idle timeout","next":"Review the diff"}' | superior context update
```

Superior stores the index and notes in a local SQLite database per project
under `superior-rust/intelligence` in the user configuration folder. The
database is not encrypted. The index excludes tool output and attachment
files. Secret filtering can miss sensitive text. Review notes before sharing
them. The selected agent provider can receive shared text in its prompt.
Disabling a feature stops its use and keeps the data. Use **Clear** to delete
the feature's local data. This leaves original agent logs, previous prompts
and handoff files intact.

### Handoff between agents

1. Open **Settings → Intelligence**.
2. Select your project.
3. Enable **Smart Handoff**.
4. Enable **Agent control** in **Settings → Agents** for CLI commands and transfers.
5. Open a new agent pane in the required worktree.

Use **Handoff** in the pane header or the compact pane menu. Create a
checkpoint, review the history or select another account to continue.
For example, ask the agent to run these commands while it works.

```sh
superior handoff create --name "Login API"
superior handoff checkpoint
superior handoff transfer --to codex
superior handoff status
```

The new agent receives a prompt with the exact checkpoint ID. It runs
`superior handoff resume <id>` to read the task and accept ownership.
Check **Status** for acceptance before you close the source pane. A pending
transfer does not confirm delivery. If a launch fails, use **Resume task**
in a fresh pane. Archive a pending checkpoint to cancel the offer.
An explicit new checkpoint from the sender also replaces a pending offer.

| Command after `superior handoff` | Result |
|---|---|
| `create [--name NAME]` | Save the current task. A name labels the task. Use a separate pane for each independent task. |
| `checkpoint` | Save another version of this task. |
| `latest` | Read the latest checkpoint of the assigned task. A fresh pane gets a choice if several tasks are active. |
| `list` | Show the latest unarchived checkpoint of each task in this worktree. |
| `list --all-worktrees` | Show checkpoint metadata across this project. |
| `status` | Show task ownership, worktree ID and pending or accepted transfers. |
| `history` | Show all retained checkpoints of the current task, including archived entries. |
| `get ID` | Read a checkpoint without taking ownership. |
| `verify ID` | Compare the branch, HEAD and working changes. |
| `diff ID` | Show changed tracked files, Git status and diff statistics since the checkpoint. |
| `resume ID` | Take over the latest active checkpoint. Review Git changes before using `--confirm`. |
| `transfer --to claude`, `--to codex` or `--to gemini` | Start the default account in the same worktree. |
| `transfer --profile NAME` | Start a specific account. Use its ID if the name is ambiguous. |
| `send PANE` | Send a checkpoint to an empty, idle agent pane. |
| `complete` | Save a final checkpoint and mark the task complete. |
| `archive ID` | Hide one checkpoint from the active list. |

Each checkpoint belongs to a project, worktree ID and task ID. A branch
rename keeps the same worktree ID. A worktree removed and added in Superior
gets a new ID. Session Search also starts in the current worktree. Select
**All worktrees** in the search panel to include older entries without IDs.

To copy work across worktrees, enable **Allow cross-worktree transfer**.
Use `send PANE --cross-worktree` or `resume ID --cross-worktree` in the
destination for a direct import. The copy gets a new task ID. The source
keeps its task. Superior never copies working files, switches branches or
changes the Git index to restore a checkpoint.

Automatic saves start off. You can enable an interval (15 minutes by default),
a save after an agent turn, a save before closing a pane or tab, or a save
when a reported usage window reaches 95% or the agent hits its limit.
Unchanged snapshots are skipped. The default retention is 14 days. Superior
prunes checkpoints on access. **Clear** under Smart Handoff removes the
project's checkpoints, transfer records and task notes.
The Git comparison stores status, statistics and tracked change fingerprints.
It does not store patch contents or detect edits inside untracked files.

### Tabs and split panes

Each workspace and each worktree has its own tabs, and each tab has its own split
panes. Use tabs to keep agents, a dev server and reviews apart in one worktree.

| Action | macOS | Windows / Linux |
|---|---|---|
| New tab | ⌘⇧T | Ctrl+Alt+T |
| Close tab (and its terminals) | ⌘⇧W | Ctrl+Alt+W |
| Next / previous tab | ⌘⇧] / ⌘⇧[ or Ctrl+Tab | Ctrl+Alt+] / [ or Ctrl+Tab |
| Go to tab 1–9 | ⌘1 … ⌘9 | Ctrl+Alt+1 … 9 |
| New terminal in the tab | ⌘T | Ctrl+Shift+T |
| Next / previous pane | ⌘] / ⌘[ | Ctrl+Shift+] / [ |

- Click a tab to show it. Double-click it to rename it; an empty name shows the
  focused terminal's title again. Middle-click or **×** closes it.
- Drag a tab to sort it. Right-click it to rename, move or close it, or to give
  it a background colour.
- A dot on the tab shows when one of its agents works, waits for you or is done.
- A new terminal opens next to the focused pane. Drag a pane by its header onto
  another pane: the nearest edge selects where it goes. Drop it on a tab to move
  it to that tab, or on **+** to give it a tab of its own.
- Drag a divider to resize a split. **Maximize** shows one pane alone.
- Closing the last pane of a tab closes the tab. Tabs, names, colours and
  layouts are saved and come back after a restart.
- **Settings → Terminal → Tabs in workspaces and worktrees** turns tabs off.
  Turning them off moves the panes of all tabs into one tab.

### Agents and accounts

Superior runs Claude Code, Codex and Gemini CLI. Each CLI can have several
accounts. An account is a folder with its own sign-in, history and settings:

| CLI | Default folder | Extra accounts | Set to the account folder |
|---|---|---|---|
| Claude Code | `~/.claude` | `~/.claude-<name>` | `CLAUDE_CONFIG_DIR` |
| Codex | `~/.codex` | `~/.codex-<name>` | `CODEX_HOME` |
| Gemini CLI | `~/.gemini` | `~/.gemini-<name>` | `GEMINI_CLI_HOME` (data in `<folder>/.gemini`) |

Open **Settings → Agents** to manage them. Each CLI has a card with its
accounts. **Add account** creates `~/.<cli>-<name>` and adds it.
**Use existing folder…** adds a folder that you already use, and
**Find existing folders** adds all matching folders from your home folder.
**Remove** only removes the account from Superior; the folder stays on disk.
The first start of a new account asks you to sign in.

With **Skip permission prompts** on, agents start with
`--dangerously-skip-permissions` (Claude), `--dangerously-bypass-approvals-and-sandbox`
(Codex) or `--approval-mode=yolo` (Gemini).

Superior reads each agent's state (working, waiting for you, done) from its
terminal. For Gemini CLI it uses the window title that the CLI sets by default
(`ui.dynamicWindowTitle`). The chat view follows the agent's own session log.

### Welcome tour

The first start opens a short tour. It shows the main features, asks how many
Claude, Codex and Gemini accounts you use and creates a folder for each extra
account, turns worktree tabs on or off, and sets the theme and permission
options. **Skip tour** closes it at any step. Open it again from
**Settings → General → Start tour**.

### Code and terminals

Use **CLI · Code · Browser** in the center of the title bar, or **Cmd/Ctrl+Shift+E**, to
switch between the terminal layout and the file editor. The shortcut is
customizable in Settings → Keyboard.

Opening a file from the project tree, file search, or a terminal link selects
**Code**. Each file gets a tab; reopening the same file selects its existing tab.
Use the split button or drag a tab into the right half of the editor to view two
files side by side. Drag the divider to resize, or use its arrow keys while
focused. The merge button brings the groups back together.

Terminals continue running while Code is visible. Open editors retain unsaved
changes, undo history, cursor and scroll when switching files, projects, views,
or settings. **Cmd/Ctrl+S** saves the focused editor; **Cmd/Ctrl+W** closes its tab
and asks before discarding unsaved edits. Each workspace remembers its open file
paths, editor groups, divider width and selected view across app restarts.

### Terminal activity and notifications

The activity pulse means the terminal is producing output; a pause does not mean
the agent has finished. Attention indicators and background OS notifications are
triggered by explicit terminal alerts (BEL, OSC 9 notifications, or OSC 777
`notify`) or an actual process exit. Alerts can also mean an agent needs approval,
so the UI says **needs attention**, not **finished successfully**.

Repeated alerts are coalesced until another keyboard interaction or submitted
prompt. Historical scrollback, redraws, Windows OSC 9;4 progress updates and daemon
disconnects do not trigger completion notifications. Native notifications are
suppressed while Superior is focused or notifications are disabled in settings.

An interactive CLI must emit a supported terminal alert to notify between turns;
if its own notifications are disabled or use an unsupported channel, Superior
does not guess completion from silence. No agent configuration files are changed.

### Review comments → agent

In **Changes**, click **+** beside a diff line to add a review comment. Save with
**Ctrl/Cmd+Enter** or **Save**. The comments list lets you edit or remove notes,
then **Send to agent** shows the combined prompt and a picker of running command
sessions in the current workspace. Sending pastes the batch and presses Enter;
choose an agent ready for input.

Notes are saved locally per workspace and retain their original file, old/new
line, branch, staged/unstaged side, and nearby code. They survive panel switches,
app restarts, staging, and subsequent file edits. The original excerpt remains
available even when its line is no longer in the diff. Notes stay in the list
after sending so you can check the agent's revision and remove addressed items.
A transport error keeps the notes; check the target terminal before retrying.

### Browser preview and Design Mode

Use the **CLI · Code · Browser** switch in the title bar to open Browser.
Use **Cmd/Ctrl+click** on an HTTP/HTTPS URL in terminal output to open it in
that workspace's Browser automatically, or enter the URL of your running
development server in the address bar. Back, Forward and
Reload work within that workspace; its last URL is restored on the next app
launch. The workspace-mode shortcut cycles through all three modes. With focus
in the page, **Ctrl/Cmd+L** focuses the address bar and app navigation shortcuts
remain available.

Turn on **Design Mode** and click an element. The click selects it without
activating its page action. A dialog shows the element's visible screenshot crop,
HTML and computed CSS. Describe the change, pick a running agent in the workspace,
and choose **Send to agent**. The request includes the source context and a local
PNG path that the agent can read. **Escape** leaves selection mode. The selected
element and draft remain available while switching modes during the app session.

Preview pages run in a separate sandboxed Chromium view without Superior's API or
Node access. Browser views hide while app dialogs are open and close with their
workspace/window. The development server still runs independently; remote agent
sessions cannot receive the local screenshot through this flow.

## Account usage footer

Codex profiles also display available reset tickets and their expiry dates when
the provider supplies them. **Use one ticket** opens a confirmation dialog showing
the selected profile; only **CONFIRM** submits the reset. The provider selects the
ticket. Limits and ticket availability are fetched again afterwards, including for
custom memory profiles. Failed ticket lookups are shown as unknown, not zero.
Ambiguous network results can be retried with the same request ID during the
current app session; reset requests are never retried automatically.

The footer shows Claude and Codex subscription limits. Gemini CLI has no public
usage API, so Gemini accounts show no usage. Open **Profiles & options**
to pin default or custom-memory profiles, inspect each limit and reset time,
refresh usage, and choose used/remaining percentages or compact details. Choices
are saved. Custom profiles come from **Custom memory terminal presets**; selecting
them here chooses the displayed usage profile, not the account of a running CLI.

Each profile reads its own credentials: Claude's `.credentials.json` (or its
scoped macOS Keychain entry) and Codex's `auth.json`. Credentials stay in the main
process and are sent only to their provider's fixed account-usage endpoint.
The footer does not change login files or install status-line hooks. Codex profiles
using only an OS credential store currently show that no readable sign-in is
available. Expired credentials require signing in again through the relevant CLI.

Usage refreshes approximately once per minute, with caching and backoff for
rate-limited requests. Provider account endpoints are not stable public billing
APIs; failures display an unavailable state rather than zero usage. Profiles that
share an account also share its quota, so percentages are never summed.

## Source layout

```
desktop/src/main.rs          # app start, menus and key bindings
desktop/src/state.rs         # saved state: workspaces, accounts, settings
desktop/src/agents.rs        # agent CLIs (Claude, Codex, Gemini) and how they start
desktop/src/chat.rs          # follows the agents' session logs for the chat view
desktop/src/usage.rs         # account usage limits for the footer
desktop/src/panes.rs         # split-pane tree
desktop/src/terminal/        # terminal emulation, PTY daemon, agent activity
desktop/src/ui/              # GPUI views: sidebar, tabs, panes, git, settings, tour
desktop/src/forge/           # GitHub / GitLab / Gitea integration
desktop/src/relay/           # encrypted connection to the mobile relay
mobile/                      # Expo / React Native iOS and Android companion
server/                      # encrypted mobile relay and Dokploy deployment
```

## Recover terminal sessions after a restart

Superior reconnects to terminals that are still running. After a computer
restart, offline panels stay in their original tabs and splits. Click
**Reopen Claude Code** to resume a saved conversation or start Claude Code if
the conversation has no transcript. Click **Resume session** for a Codex panel
with a recorded thread ID. **Choose Codex session** opens the Codex session
picker when the ID is unavailable. Each agent opens in its original workspace
or worktree with its saved account. You can also open a shell in the panel.
Superior asks Codex to include its thread label in the terminal title for
sessions it launches. This setting applies to the launch only.

## Mobile relay

Superior's terminal daemon keeps PTY sessions and recent scrollback alive across
desktop app restarts. The desktop can now connect to a self-hosted relay over
WSS, pair a phone, stream existing sessions and accept terminal input. Both
desktop and phone make outbound connections, so users need no VPN or router port
forwarding. The daemon's local socket stays private. The [React Native mobile app](mobile/README.md) is in `mobile/`; its pairing,
encryption and messaging protocol is documented in `docs/mobile-companion.md`.

Open **Mobile access** above Workspaces in the left sidebar (or **Settings → Mobile access**) to set the address, enable the connection,
generate a five-minute pairing QR code and revoke devices. Official builds receive the relay
address from the `SUPERIOR_RELAY_URL` GitHub Actions variable. A local runtime
variable or the desktop setting can override it. No server address is hardcoded.

See the [mobile protocol](docs/mobile-companion.md) for pairing, encryption and
client messages. The [relay server and Dokploy instructions](server/README.md)
are in `server/`.

## License

MIT

## Terminal preferences

Open **Settings → Terminal** (also available from the command palette) to adjust
font family, size, regular/bold weight, line height, ligatures, cursor shape,
blinking and opacity. A local terminal preview shows the changes before you
return to your sessions. Preferences apply to existing terminals and survive app
restarts. Font names refer to fonts installed on your computer.

Terminal colors can follow the app or stay light/dark independently. Choose
separate light and dark palettes (Superior, Solarized, and Dracula for dark),
minimum text contrast and opacity for inactive split panes. Scroll controls cover
normal history, fast Alt/Option scrolling, terminal applications and the retained
row count (1,000–100,000). The row setting controls each displayed terminal;
restored output still has the daemon's separate 1.5 MB retention limit, and
increasing a limit cannot recover discarded output.

On macOS, **Option as Alt** supports Auto, Both, Left, Right and Off. Auto uses
Alt/Esc sequences only for a detected US layout; unknown or non-US layouts keep
character composition. GPU acceleration supports Auto/On/Off, loads on demand,
and falls back to the DOM renderer on activation failure or context loss.
Ligatures require a supporting font; Auto recognizes common programming fonts.

Optional switches enable copy on selection, right-click paste, focus following
the mouse, and OSC 52 clipboard writes from local or SSH terminal programs.
Control-click (Ctrl+right-click on Windows/Linux) keeps the context menu available
when right-click paste is enabled. OSC 52 is off by default, accepts UTF-8 writes
up to 100 KB, blocks clipboard queries and does not execute historical replay.
**Reset terminal settings** restores terminal defaults without changing other
application preferences.

## Worktree preparation

Hover over a local workspace in the sidebar and click its gear icon for
**Project setup** (also available in the workspace menu). Enter one setup command per line (for example `npm ci`, then `npm run build`) and optional
relative file paths such as `.env.local`. Settings are saved locally per project;
they apply automatically to new worktrees, including worktrees created by Tasks.
An empty configuration makes a new worktree ready immediately.

Preparation copies the selected files from the original project, then runs each
command in the new worktree. Existing destination files are kept, including on
retry. Copying is limited to files within the two roots; directories, symlinks,
absolute paths, parent traversal and `.git` metadata are rejected. Files are
copied without printing their contents. Commands use a login shell on macOS/Linux
and `cmd.exe` on Windows, with `SUPERIOR_PROJECT_ROOT` and
`SUPERIOR_WORKTREE_PATH` available in the environment. Each line runs in a separate
shell; put multiline logic and shared environment setup in a script.

Open the workspace gear icon and choose **Details** for preparation status and the current command,
live output, errors, **Stop setup**, and **Retry setup**. The latest 64,000 characters
of output are retained locally; command output can contain secrets, so avoid
printing them. Each command must finish within 15 minutes. Agents wait for a
successful setup; a plain terminal remains available to diagnose failures.

A failure keeps the worktree and its files. Update **Project setup**, then retry in
the same checkout. All commands run again, so use repeatable commands. A task that
fails during preparation retains its worktree for the Tasks **Retry** action.
Existing worktrees from earlier versions remain usable; choose **Run setup** to
prepare one explicitly. Changing project settings does not rerun ready worktrees.

Closing the app cancels active preparation processes. Interrupted preparation is
shown as failed and requires an explicit retry; it never automatically starts an
agent after reopening the app. Ordinary agent terminals retain their existing
persistence behavior. This preparation workflow applies to local worktrees.

## Send selected context to an agent

Select text in a source editor, Markdown preview, or terminal and open its context
menu → **Send to agent**. Choose a running local agent in that workspace and enter
an instruction. The preview includes the source and editor line range (the visible
buffer may include unsaved edits). Selections are limited to 100,000 characters.
When right-click paste is enabled, use the terminal's modified context-menu click.
A transport error leaves the dialog open; inspect the target before retrying.

## Scheduled Tasks

Tasks now run from the main process, independently of the Tasks panel. Expand
**Schedule & conditions** to choose a local start time, an hourly/24-hour/7-day
repeat interval, an agent timeout, and an optional precheck shell command. Exit 0
from the precheck runs the agent; any other result or a 60-second timeout records
a skipped run. Use a command that explicitly tests its condition, not merely a
command that prints an empty list successfully. Prechecks run in the project root.

Every run has its own result and optional worktree. The next recurring run is
saved atomically with the result; missed intervals are skipped rather than
replayed in a burst. Delete the next queued run to stop repetition. Retry runs a
single fresh attempt. Only one task per project runs at a time. Run times are
fixed elapsed intervals, so a daily repeat can shift local clock time at DST.

Superior must remain running for scheduling and timeouts. Existing PTYs survive
app shutdown, but no new scheduled jobs start while it is closed. On restart,
tasks reconcile with the surviving daemon; a missing result is a failure, never
an assumed success. Agent timeout enforcement resumes when Superior opens.

## Pull request checks

The Changes panel reads the current branch's pull request through your locally
signed-in GitHub CLI (`gh`). It shows review state, individual checks and the
fetch time, and warns if the PR commit differs from local HEAD. Refresh runs a
new read; background refresh happens once a minute while the panel is mounted.
Use **Send to agent** to include failed check names and links in an instruction.
Missing authentication, a missing PR and network failures remain visible errors;
they are never presented as passing checks. This feature does not push or mutate
pull requests. GitLab merge requests are not supported by this panel.

## Native chat

Choose **Chat** in the workspace switcher and start a Codex or Claude Code
conversation. Choose a default CLI account or a custom account from **Settings →
Agents**. You can also choose a different account for each agent you add to a
shared thread. Each chat agent resumes from its saved account directory.
Use a current CLI installation. Codex connects through its local
app server. Claude Code runs through the Agent SDK with the local Claude
executable and its available credentials. Both stream replies and tool activity,
show approvals and questions, and support **Stop** and **Plan mode**.
Conversations persist locally and resume on the next message after an app
restart. A single-agent Codex chat also supports **Fork from here** on completed
responses. Forking keeps the workspace checkout and copies conversation history.

Open **Agents** next to the composer to add Codex or Claude Code to a regular
chat. Give the agent a name and optionally specify a model ID. Choose the
recipient before sending a message. Each agent has its own resumable session in
the same workspace. The chat shows replies in order and passes recent messages
to an agent when it takes over. One agent works at a time. Removing an agent
keeps its messages in the thread.

Use **Attach to chat draft** on editor or terminal selections, diff comments,
or a Design Mode capture. Choose the chat, then review or remove its attachments
in the composer before sending. Design Mode includes the cropped screenshot as
an image. Draft text and attachments are stored locally until the turn starts.

Codex uses workspace-write sandboxing and user-directed on-request approvals.
Claude Code uses its default approval mode or Plan mode. Superior disables
external Claude MCP servers and user/project settings in these sessions.
At most eight chat connections can run across the two providers.

The mobile workspace **Chat** action opens the same conversations, with persistent
drafts, agent selection, Plan mode, Stop, single-agent Codex history forks and
approval/question cards. Manage the agent list and collect context attachments
on desktop. Mobile shows bounded recent excerpts. Mutations use durable request
IDs so reconnecting checks the outcome without replaying the action.

## Coordinator and workers

In Chat, choose **Coordinator** to enable scoped worker tools. The coordinator can
dispatch up to three concurrent Codex workers, each in a new worktree created from
the coordinator workspace's committed HEAD. Uncommitted parent changes are not
copied. Project setup completes before the worker starts. Workers cannot dispatch
nested workers; Plan mode cannot dispatch workers.

The coordinator can wait for results and exchange durable inbox messages with its
workers. Worker cards expose status, branch, result, messages and navigation to
approvals in the worker's own chat. Mail is read through the worker tools; it does
not interrupt a running prompt. Each dispatch is reserved before checkout
creation, so a duplicate tool call returns the same worker. Stop on a coordinator
also stops its workers. Worktrees remain for review, including after failure;
nothing is automatically merged, pushed or deleted. On restart, interrupted
workers require an explicit new message to resume.
