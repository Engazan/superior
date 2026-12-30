# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.60.0] - 2026-12-30

### Added

- Settings → Agents → Superior Skills lets you preview, install, update and remove command guides for each Claude Code, Codex and Gemini CLI account. Use `superior capabilities` to check available features in a pane.
- Smart Handoff can save checkpoints, show Git changes and transfer a task to another agent from the pane menu or `superior handoff`. Each worktree has its own tasks. Automatic saves and cross-worktree transfers are off by default.
- A chat that is scrolled up shows a Latest button. Click it to go to the newest message.

### Changed

- Session Search starts in the current worktree. Select All worktrees to search the entire project.

## [0.59.0] - 2026-12-29

### Added

- A "What's new" dialog shows the changelog. It opens once after a new version is installed. On a fresh install it opens after the welcome tour.
- The app version is at the bottom of the settings menu. Click it to open the changelog.
- The sidebar marks a maximized terminal with a maximize icon in its row.

## [0.58.2] - 2026-12-29

### Fixed

- On Windows, a terminal row no longer moves up or down by a pixel while an agent works. Fallback glyphs, such as the spinner, and bold text no longer change the row position.
- A terminal selection stays copyable when agent output redraws its lines. Copy uses the selected text even if the highlight is gone.
- On Windows, copy tries again when another app holds the clipboard.

## [0.58.1] - 2026-12-28

### Changed

- Settings → Intelligence shows a profile choice and a list of the profile's projects. Each project shows its path and how many features are on. The choice does not change the sidebar profile.

### Fixed

- The Intelligence item in the settings menu has an icon again.

## [0.58.0] - 2026-12-28

### Added

- Settings → Intelligence has four independent options for each local project. Session Search, Project Memory, Smart Handoff and Skill Learning are off by default. All worktrees of a project share its settings.
- Search indexed conversations in the command palette. Review proposed notes and skill revisions in Settings. Agents can use the new history, memory, skills and context commands in enabled projects.
- A usage limit rule in Settings → Agents. It is off by default. When an agent stops at its usage limit, Superior starts the next account of an ordered list in the same tab. Accounts with no usage left are skipped.
- The new agent reads a handoff file. Superior writes it from the session log of the old agent: the task, the later messages, the plan, the changed files, the last steps and answers, and the git status.
- An Orchestrator that waits for a role gets the result of the new agent. `superior agent` calls for the old pane go to the new pane.
- The rule can also ask agents to keep notes of their work. The handoff file adds these notes.
- A "Wrap lines" option in the diff settings of the Git view (Changes and History). It is off by default.
- A maximized terminal has an accent border and a "Maximized · N hidden" badge in its header. Click the badge to restore the layout.

### Changed

- The desktop and mobile packages are updated to their latest compatible versions.

### Fixed

- Long lines in the Git view diff scroll sideways. Before, the end of a long line was cut off.

## [0.57.0] - 2026-12-24

### Added

- The chat shows the agent's icon, name and time above each reply. Replies from another day also show the date.

### Changed

- Superior attaches saved terminals in parallel at start-up. Start-up is faster with many terminals.

## [0.56.0] - 2026-12-24

### Added

- Rename a paired phone in Settings → Mobile. Each phone shows its model and system, for example "iPhone 15 Pro · iOS 18.2".
- Superior Mobile sends the phone's name, model and system to the desktop when it connects.

### Fixed

- Cmd-click on a folder path in terminal text opens the folder in the file manager. Before, Superior showed "the file is not a file".
- Superior Mobile no longer clips the large percent in the project detail.

## [0.55.1] - 2026-12-24

### Fixed

- The release build of 0.55.0 stopped on a Windows test. This version publishes the changes of 0.55.0.

## [0.55.0] - 2026-12-23

### Added

- Pick the agent's model in the Implement panel of Projects. Claude offers its aliases and Codex the models of the account.
- Arrange the terminals of a tab as a grid with "Arrange as grid", from the pane menu or the command palette.
- Stop the Docker Compose containers of a worktree before Superior removes it. A switch also deletes their volumes.
- The Agents module lists every agent by state: needs you, done, working and idle. A click opens the agent in peek, over the current tab.
- Cmd-click on a pane id in terminal text opens that agent in peek.
- Alerts in Settings → Agents: a sound and a system notification (both off by default), and a Dock badge with the number of agents that wait.
- "Seamless lines" in Settings → Terminal draws box and block characters as shapes, without gaps. It is off by default.
- Settings → Mobile: "Notify about turns the agent starts", off by default.
- The Orchestrator gets a note when one of its role agents waits for permission or exits.

### Changed

- Redesign the Projects page and the Implement panel.
- New terminals split the largest pane into a grid instead of adding narrow columns.
- Text from agents and the Orchestrator waits while you type in a pane, at most 60 seconds, and never mixes with your draft. Your keys typed meanwhile go in after it.
- Agent states read the right part of the screen: the prompt box or the text after the last line. Transcript viewers and pickers change no state, and new agents get 3 seconds to start.
- Role agents close with the agent that started them, and the link between them survives a restart.
- Show a notice as a title with short details.

### Fixed

- No "done" push for a turn that an agent starts itself, for example a scheduled task while the computer sleeps.
- Remove a worktree whose folder Docker locks with a "deny delete" rule. Folders that a failed removal left are listed as "leftover" and can be removed.

## [0.54.1] - 2026-12-23

The v0.54.0 release was not published; this release has its changes.

### Added

- Write your own title and message for the phone notifications in Settings → Mobile, with {workspace} and {terminal} and a preview. Empty fields keep the default text in the phone's language. The relay server must be updated to send the new text.
- Search the keyboard shortcuts by command name, group or key.
- Cancel a pairing code in Settings → Mobile.

### Changed

- Show the pairing QR code in a frame, with steps and a countdown.
- List only paired phones. A pairing code that no phone scanned in time is removed.
- Give the terminal preset and agent role dialogs one style; they scroll in a short window.
- Show each shell by name with its path.
- Update GPUI to 0.3 and gpui-component to 1.1. Building the desktop app needs Rust 1.100.

### Fixed

- Text no longer overlaps the next element or leaves a gap below it, for example in Settings → Agents.
- Show the gradient theme behind the settings content.
- Send relay requests at once, also while the relay is quiet. On Windows, "Show QR code" could wait for the next relay ping and fail with "The relay did not answer".
- Make the mobile build pass with the current Expo patch versions.

## [0.54.0] - 2026-12-22

### Changed

- Redesign Settings: the section menu has groups and icons, the theme is picked from cards with a preview, and add actions are in the group headers.
- Fit Settings to the window size: rows wrap, the page never scrolls sideways, and a narrow window shows the section menu as icons.

### Fixed

- Send mouse clicks to terminal apps that turn on mouse reporting, such as Codex: its "scroll to end" button works. Shift+click still selects text.

## [0.53.1] - 2026-12-22

### Fixed

- Make the release build pass on Windows: the Git discard test keeps LF line endings. The v0.53.0 release was not published; this release has its changes.

## [0.53.0] - 2026-12-22

### Added

- Open a command palette with Cmd+K: run any command, go to a terminal, workspace or worktree, start a new terminal, or open a settings page.
- Find a file by name with Shift Shift or Cmd+P, with fuzzy matching, highlighted matches, recent files first and `file:line` to go to a line.
- Discard or reveal one changed file, and stash or discard all changes, from a right-click menu in Git.
- Give keys to the actions of the right-click menus, the modes and Fetch, Pull and Push. Menus and tooltips show the keys. Open Keyboard Shortcuts from the app menu.
- Select and copy text in the chat of an agent pane.
- Show Markdown in the chat with headings, lists, quotes, tables, code blocks with a Copy button and Insight boxes.
- Phone: send a prompt with one tap (paste, then Enter), with a multi-line field that keeps the keyboard open.
- Phone: fit the terminal to the screen width.
- Phone: edit profiles, projects and worktrees, see Projects with progress and start Implement with a role, see pull requests and issues, and attach images to a prompt.
- Phone: get a push notification when an agent waits for you or is done. The push has no terminal text.

### Changed

- Clear the terminal with Shift+Cmd+K; Cmd+K opens the command palette.
- Remove the repository picker from the Git header; Git shows the workspace that is open.
- Rename the phone's Projects tab to Workspaces; the new Projects tab shows the issue plans.

### Fixed

- Keep Tab in forms, select text in text fields and place the caret with a click.
- Reconnect to the relay when the connection is dead, so removing a phone works without turning phone access off and on.

## [0.52.0] - 2026-12-21

### Added

- Start an issue's agent with a Start button after you pick the account, the place and the role.
- Create a new worktree with an editable branch name when you implement an issue.
- Start the agents of an issue in their own tab. Role agents join the tab of the agent that starts them.
- Pick several issues at once in Add issues, with their labels, author and last update.
- Wait for several agents with `superior agent wait`, read an agent's last answer with `superior agent result`, list the agents that you started with `superior agent team`, and close panes with `superior agent close`.
- Return the agent's last answer as `result` from `superior agent start --wait` and `superior agent prompt --wait`.
- Open the token page of GitHub, GitLab or Gitea from the integration form.

### Changed

- Redesign the integration form.
- Let text fields fill the width of their place.

### Fixed

- Move the caret and edit anywhere in text fields, not only at the end.
- Read the role of `superior agent start --role`, so role agents get their instructions.
- Keep the accents of letters out of issue branch names, for example `formulare` in place of `formul-re`.

## [0.51.0] - 2026-12-21

### Added

- Choose where Cmd-click opens a file link: in Superior or in the default app. Files outside the workspace open in the default app.
- Give a project a colour label.
- Choose the account and the worktree when you implement a project issue. A new worktree gets its own branch for the issue.
- Export and import the issues of a project as numbers separated by commas.
- Search the issues of a project by title or number, and hide the done issues.

### Changed

- Redesign the Projects view and the Implement panel.

### Fixed

- Show the history of the selected worktree in the Git tab.
- Keep the Edit and Remove buttons of agent roles visible in Settings.
- Start role agents on the account of the agent that starts them, when the role has no account.

## [0.50.0] - 2026-12-21

### Added

- Plan work in the new Projects panel: add issues of the workspace's repository, sort them by drag and see the progress.
- Start an agent for a project issue in a role, such as Orchestrator, Backend or Review, with the role's account.
- Edit the agent roles, their instructions and their default accounts in Settings → Agent roles.
- Start an agent in a role with `superior agent start --role`, and list the roles with `superior agent roles`.

### Changed

- Update the mobile app to the expected Expo SDK 58 package versions.

### Fixed

- Keep LF line endings in the agent skill file on Windows.

## [0.49.0] - 2026-12-11

### Added

- Let agents in panes list, read, and prompt other panes with the `superior agent` command.
- Show the tags of a commit in the Git history.
- Show or hide the branch graph in the History tab with a button.

### Changed

- Hide the branch graph lines in the Git history by default.
- Update desktop crates and mobile packages.

### Fixed

- Remove a worktree that contains read-only folders.

## [0.48.0] - 2026-12-06

### Added

- Choose an existing branch or a base branch for a new worktree.
- Set a default layout and override it for each workspace.
- View branches and merges in the Git history graph.
- Use the light Gradient theme.

### Changed

- Make the new terminal button easier to see.
- Show two lines of each commit description by default. Select More to expand it.
- Keep a backup of an unreadable state file before restoring defaults.

## [0.47.3] - 2026-12-05

### Added

- Open web links and workspace files from agent replies in Chat and in terminals.
- Customize copy, paste, and process interrupt shortcuts in Terminal settings.

### Fixed

- Keep terminal controls accessible in narrow panes.
- Add the Superior icon to the Windows application and installer.
- Reveal workspace folders and files in Windows File Explorer.
- Use Ctrl+C to interrupt the foreground process in Windows terminals.
- Keep shortcut labels inside the workspace context menu.

## [0.47.2] - 2026-12-04

### Fixed

- Restore copy and paste in Windows terminals.
- Compile the Codex startup test on Windows so release checks can run.

## [0.47.1] - 2026-12-04

### Fixed

- Start Superior on Windows without a separate console window.
- Pass the terminal title setting as a list when starting or resuming Codex.

## [0.47.0] - 2026-12-04

### Added

- Place workspace modules in the left or right sidebar and resize them.
- Highlight syntax in Files and show the file type, line count, line endings,
  and encoding.
- Match Git integrations through SSH host aliases and edit saved integrations.

### Changed

- Enable or disable Files per workspace. Open the file tree and editor together
  from the top bar.
- Place Waiting agents in the workspace sidebar when it is on the left.

### Fixed

- Confirm before removing a worktree with local changes. Prune worktrees whose
  folders are already gone.

## [0.46.0] - 2026-12-04

### Added

- Browse project files, preview images, and edit text in the native Files view.
- Configure and share panel layouts per workspace. Open agents that need input
  from the optional Waiting agents panel.
- Edit keyboard shortcuts in Settings.
- Rename workspaces from the sidebar.

### Changed

- Reorder agent accounts in the footer and choose which accounts it displays.

## [0.45.2] - 2026-12-04

### Changed

- Download and verify desktop updates in the background. Install them from Superior.
- Group agent tool calls and make chat messages easier to read.

### Fixed

- Refresh the current branch in the top bar.
- Show the reset time for Claude usage limits.

## [0.45.1] - 2026-12-04

### Added

- App Store screenshots and Google Play listing graphics.

## [0.45.0] - 2026-12-04

### Added

- **Workspace and worktree tabs.** Group terminals into tabs with separate split
  layouts. The sidebar lists terminals under their tabs.
- **Session recovery after restart.** Offline panes stay in their saved tabs
  and splits. Reopen Claude Code or Codex in the original worktree with the
  saved account. Codex offers a session picker when no thread ID is available.
- **Gemini CLI.** Launch Gemini from the terminal picker and manage its
  accounts in Settings.
- **Welcome tour.** Open the tour to learn the desktop controls. Turn off
  terminal tabs in Settings if you prefer a single layout per workspace.

### Fixed

- Terminal colors follow the window theme.
- Colored tabs open without a crash.
- Git lists show full-width rows and dividers.

## [0.44.2] - 2026-12-04

### Fixed

- **Windows terminal output.** Short commands preserve their final output for
  the terminal to show, including when they finish before the window connects.

## [0.44.1] - 2026-12-04

### Fixed

- **Desktop update notifications.** The sidebar shows an Update button when
  a newer release is available. The button opens the release on GitHub.

## [0.44.0] - 2026-12-04

### Added

- **Custom terminal presets.** Save commands in desktop settings and start
  them from the launcher on macOS, Windows, and Linux.
- **Agent activity.** Desktop and mobile show when Claude Code and Codex
  are working, waiting, or done.

### Fixed

- **Terminal scrolling.** Small trackpad movements accumulate into full lines.
  Terminal apps that enable mouse tracking receive wheel events.

## [0.43.0] - 2026-12-04

### Added

- **Persistent terminals.** Superior reconnects to running terminals when you
  reopen the app. It restores the pane layout, focus, and recent output.
- **OpenTelemetry status.** Terminal headers show when OpenTelemetry is
  configured. The check includes supported managed settings for Claude Code and Codex.
- **Uncommitted file counts.** The top bar shows added and changed files under
  `+` and deleted files under `−` next to the Git sync button.

### Changed

- **Usage footer.** The time until a limit resets appears without the circular
  arrow.

## [0.42.0] - 2026-12-04

### Changed

- **New desktop app in Rust.** Superior is now a native Rust + GPUI app. It
  starts fast and its download is about 6 MB instead of about 100 MB.
  Electron installs offer this version as their next update.
- **New data location.** The app keeps its data in a new folder. Add your
  workspaces again after the update. Phones paired with the Electron app can
  connect again from Settings → Mobile → "Use this pairing".

### Added

- **Workspaces and terminals.** Sort projects by drag and drop, set project
  images, use worktrees, and split, move, resize and maximize panes.
- **Agent accounts.** Start Claude Code and Codex with separate config folders.
  Panes, the launcher and the footer show the usage left and the reset times.
- **Agent chat view.** Switch an agent terminal to a chat of the same session.
  Paste images and drop files into terminals and the chat.
- **Git client.** Review changes, commit, browse history and diffs, and switch,
  fetch, pull or push branches.
- **GitHub, GitLab and Gitea.** Clone repositories when you add a project, and
  see issues and pull or merge requests in the dashboard.
- **Phone access.** Pair Superior Mobile with a QR code through the relay.

## [0.41.0] - 2026-12-02

### Added

- **Shared chat threads.** Add named Codex and Claude Code agents to one
  conversation. Choose a recipient for each message. Each agent keeps its own
  session and receives recent context when it takes over.
- **Native Claude Code chat.** Start a Claude Code conversation with the local
  CLI. Stream replies, handle approvals and questions, use Plan mode, stop a
  turn, and resume the session. The mobile app can open these chats and select
  agents in shared threads.
- **Chat draft attachments.** Collect editor selections, terminal output, diff
  comments, and Design Mode captures in a draft. Preview or remove attachments
  before sending. Design Mode sends the cropped screenshot as an image.

### Changed

- **Desktop chat layout.** Browse threads in a sidebar and see the sender or
  recipient on each message. Press Enter to send or Shift+Enter for a new line.

## [0.40.1] - 2026-11-27

### Fixed

- **Release build.** Align mobile dependencies with Expo SDK 58.1 so the
  compatibility check passes and desktop packaging can start.

## [0.40.0] - 2026-11-26

### Added

- **Orchestrate mode.** Set a goal for a coordinator chat, track its four phases,
  add workers directly, and pause the coordinator and its workers together.
  View worker status and messages in the same workspace.
- **Terminal attention.** The sidebar's Needs you queue links to terminals that
  need attention. Terminal panes show whether an agent is working, needs
  attention, or has exited, and flag failures.

### Changed

- **Desktop settings.** Group settings into You, Workspace, Agents, Connections,
  and System. Search the settings navigation, preview themes, and find the
  global hotkey under General.
- **Project sidebar.** Group local and SSH projects by host when both are
  present. Nest terminal sessions under their worktrees and show running agents
  as status dots. The collapsed sidebar shows project and worktree initials.
- **Title bar.** Show the active project and worktree, add a light and dark theme
  toggle, and highlight the active workspace mode with the accent color.

## [0.39.3] - 2026-11-21

### Changed

- **Usage footer.** Restore the compact layout, provider icons, separators, and
  percentage badges on a neutral background.
- **Title bar search.** Show a compact search button with a magnifying glass and
  the current keyboard shortcut. The button opens the command palette.

### Removed

- **Extra terminal prompt field.** Enter prompts directly in the Claude Code
  or Codex interface inside the terminal.

## [0.39.2] - 2026-11-21

### Fixed

- **Git dashboard for SSH clones.** Set an SSH host alias once in the Git
  integration to link existing projects that use it in their `origin` URLs.

### Changed

- **Desktop title bar.** Keep the search field and workspace mode switcher
  compact. On narrow windows, search collapses to an icon button.

## [0.39.1] - 2026-11-21

### Fixed

- **Release build.** Update the mobile Expo SDK 58 packages to the versions
  required by the release compatibility check.

## [0.39.0] - 2026-11-21

### Added

- **Desktop Git dashboard.** Browse GitHub and GitLab issues, pull requests and
  merge requests from a linked project. See reviews waiting for you, assigned
  issues and blocked changes. Search and filter the lists, inspect merge
  readiness and approvals, and resume your dashboard view per project.

### Changed

- **Desktop workspace layout.** Redesign the title bar, sidebar, terminal tabs
  and Changes panel. Update the command palette, session status indicators and
  typography with bundled Inter and JetBrains Mono fonts.
- **Desktop build tooling.** Upgrade Electron to 45, Vite to 8 and the desktop
  build and test tools. Use Node.js 22.13.0 as the minimum Node 22 version in CI.

### Fixed

- **Quit on macOS.** A single `⌘Q` now quits Superior after worktree setup
  cleanup.

## [0.38.1] - 2026-11-10

### Changed

- **Lower sidebar memory usage.** Release the file tree, commit history and full
  diff data when the right panel is closed or Settings is open. Restore expanded
  directories when reopening the file tree and preserve commit and task drafts.
- **Less background Git work.** Load and poll full diffs only while the Changes
  tab is visible. Other tabs reuse the working-tree summary from the title bar.

### Fixed

- **Code disabled in Settings.** Turning off Code now also unmounts the file
  browser and releases its loaded data. The Files tab shows an Enable in Settings
  action instead of loading the project tree, in all five supported languages.

## [0.38.0] - 2026-11-08

### Added

- **Send context to agents.** Send selected code, Markdown or terminal output to
  an agent, with source information and an optional instruction.
- **Native Codex conversations.** Stream assistant responses and tool results,
  answer approval requests and questions, use Plan mode, stop a turn, and fork
  from a completed response. Conversations persist across app restarts.
- **Coordinator and workers.** Dispatch up to three concurrent Codex workers in
  separate worktrees, exchange messages, inspect results and open worker chats.
  Worktrees start from committed HEAD and remain available for review; nothing
  is automatically merged or pushed.
- **Scheduled Tasks.** Schedule one-time or recurring tasks with optional
  prechecks and timeouts. Tasks run from the desktop main process while Superior
  is running, independently of the renderer.
- **Pull request and CI status.** The Changes panel displays the current GitHub
  pull request, review decision and checks, warns when local and PR commits differ,
  and lets you send failed-check context to an agent. Requires an authenticated
  GitHub CLI.
- **Mobile native chat.** Open Codex conversations from a workspace, send prompts,
  use Plan mode, stop or fork turns, answer approval requests and questions, and
  view worker status. Large approvals require the full desktop view.
- **Privacy and support pages.** Add pages matching the website design, contact
  and troubleshooting information, and links from the website footer and mobile
  settings in all five supported languages.

### Changed

- **Mobile 1.1.0.** Upgrade to Expo SDK 58, React Native 0.88.1 and compatible
  native packages, with updated test tooling. This upgrade requires a new native
  binary rather than an OTA update alone.
- **Release quality gates.** Desktop releases now wait for the full desktop,
  relay and mobile CI checks. Mobile CI also validates Expo dependency
  compatibility and exports the web bundle alongside iOS and Android bundles.
- **Chat delivery and polling.** Mobile chat mutations use durable request IDs
  and bounded previews; desktop conversation lists load lightweight summaries.

### Fixed

- **Mobile drafts.** Persist drafts separately for each host and session and
  retain input until delivery is acknowledged. Uncertain terminal input is not
  automatically replayed.
- **Chat lifecycle.** Count initializing connections toward the concurrency
  limit and mark active conversations and preparing workers as interrupted when
  the desktop exits.
- **Mobile compatibility and version display.** Update terminal component types
  for the new React Native and WebView APIs, and show the configured app version
  in Settings instead of a hardcoded value.

## [0.37.0] - 2026-11-04

### Added

- **Turn off Code and Browser modes.** Settings → Appearance has toggles for
  the Code and Browser workspace modes, which helps on Windows where they use
  a lot of memory. A turned-off mode is never loaded. Files then open in the
  default app and terminal links in the system browser. The mode switcher
  hides once only the CLI remains.

## [0.36.1] - 2026-10-30

### Fixed

- **Custom memory presets on Windows.** Claude and Codex presets with their
  own memory folder now start on Windows. They use the
  `set CLAUDE_CONFIG_DIR=…&& claude` form, and existing presets are updated
  automatically. Custom Windows folders whose path contains `&`, `|`, `<`, `>`
  or `^` are rejected.
- **Windows release build.** The Windows test suite passes again, so the
  Windows installer is published with this release.

## [0.36.0] - 2026-10-23

### Added

- **Custom memory folders.** Custom memory terminal presets can use any
  folder (Desktop, another drive) besides `~/.claude-<name>` and
  `~/.codex-<name>`: type a path or pick one. An existing folder, such as an
  existing profile, is used as-is; a missing one is created. Custom folders
  can be removed from the list without touching their data.
- **WSL memory folders on Windows.** A `\\wsl.localhost\<distro>\…` folder
  launches Claude or Codex inside that WSL distribution, and its alias goes
  into the distribution user's shell config.
- **Rename paired phones.** Paired mobile devices get an optional local name,
  editable inline in Mobile access settings.

### Changed

- **Unified desktop UI.** Modals, settings sections, sidebar rows and
  right-panel tabs share one form and layout style with consistent loading,
  empty and error states. The workspace create dialog is redesigned.
- **Landing page.** The website uses the Superior app color palette.
- **Expo SDK 57 package versions.** Mobile dependencies match the versions
  expected by Expo SDK 57.

### Fixed

- **Quoted commands on Windows.** Terminal presets and task prompts that
  contain double quotes, including custom memory presets, run correctly in
  `cmd.exe`.
- **Inline workspace rename.** The rename field keeps focus instead of
  committing the old name right away.
- **Sidebar folders.** A folder no longer disappears after its last workspace
  is removed.
- **File preview.** A file that fails to load shows an error instead of
  loading forever.
- **Memory preset errors.** Errors while creating a memory preset show inside
  the dialog instead of behind it.

## [0.35.1] - 2026-10-08

### Fixed

- **Linux and Windows releases.** The Linux packages declare the project
  homepage again and the Windows test suite accepts native path separators,
  so release builds are published for every platform.

## [0.35.0] - 2026-10-08

### Added

- **Searchable branch picker.** When creating a branch-isolated workspace from
  an existing branch, type to filter the branch list and pick with the arrow
  keys and Enter. Branches already checked out elsewhere stay visible but
  cannot be selected.

### Changed

- **Expo SDK 57 patch updates.** The mobile app uses the latest Expo SDK 57
  patch releases of `expo`, `expo-router`, `expo-updates`, `expo-constants`,
  `expo-linking` and `@expo/ui`.

## [0.34.0] - 2026-10-03

### Added

- **Codex chat on mobile.** Follow Codex sessions in the mobile chat view with
  prompts, replies and tool summaries supplied by the desktop from local
  session transcripts.
- **Codex state hooks.** On macOS and Linux, Superior installs its agent-state
  hook for Codex alongside Claude to report working, waiting and completed
  turns. The hook can be removed from Settings.

### Changed

- **Shared mobile chat labels.** Chat availability, status messages and input
  placeholders now cover both Claude Code and Codex in all five languages.
- **Remaining usage on mobile.** Dashboard and usage screens show the percentage
  still available, with the same warning and danger thresholds as the desktop.
- **Desktop project layout.** The desktop app, build scripts and dependencies
  now live in `desktop/`. Development instructions, CI and release workflows
  use the new location.

### Fixed

- **iOS encryption metadata.** The mobile app declares its encryption as
  documentation-exempt for distribution outside France.

## [0.33.0] - 2026-10-02

### Added

- **Native mobile companion.** Superior IDE for iOS and Android connects to a
  paired desktop through an encrypted relay. Pair with a QR code or manual
  pairing data, save multiple desktops and reconnect when returning to the app.
- **Manage work from your phone.** Browse and manage profiles, registered
  projects, workspaces and Git worktrees; create terminals from desktop presets
  and stop running sessions. Removal previews show affected workspaces and
  terminals, with additional confirmation for dirty worktrees.
- **Mobile terminal and Claude chat.** Use a terminal with ANSI output, search,
  copy, paste and control keys, or follow Claude conversations in a chat view
  with tool summaries. The desktop supplies incremental Claude transcripts.
- **Mobile dashboard and account usage.** Native tabs provide a home dashboard,
  projects, Claude/Codex usage and settings. Dashboard statistics open filtered
  terminal lists. The app supports English, Slovak, Czech, Polish and Hungarian,
  with light and dark themes.

### Changed

- **Desktop support for mobile management.** The relay protocol exposes the
  workspace catalog, account usage, branch lists and management operations.
  Operation status survives reconnects without resubmitting changes; provider
  credentials remain on the desktop.
- **Mobile release preparation.** The companion is named Superior IDE, with
  updated icons, local native development commands, store build configuration,
  declared iOS localizations and encryption export-compliance metadata.

### Fixed

- **Desktop focus during mobile changes.** Creating profiles, projects or
  workspaces from a phone preserves the active desktop workspace. Desktop
  terminal tabs refresh after remote changes without stealing keyboard focus.
- **Mobile navigation and compatibility.** Terminal reconnect uses an icon,
  back buttons omit their text label, and native builds enable the scene
  lifecycle required by iOS 27.

## [0.32.0] - 2026-10-02

### Changed

- **Mobile access modal.** The sidebar button opens a dedicated dialog with
  connection status, activation controls, relay settings and paired-device
  management. Its updated appearance includes a phone icon and a New badge.
- **Guided phone pairing.** Enabling mobile access automatically generates a
  QR code once the relay connects. The dialog shows a validity countdown,
  expired-code recovery, manual pairing data and confirmation when a phone
  pairs successfully. Replacing a code removes its unused invitation while
  preserving devices that have already paired.

### Fixed

- **Recovery after window crashes.** Failed renderers reload automatically so
  they can reattach to surviving terminal sessions. Repeated crashes stop
  automatic recovery and offer a restart or closing the window; on Windows,
  the restart can disable GPU acceleration.
- **Window failure diagnostics.** Renderer crashes, unresponsive windows and
  abnormal child-process exits are recorded in a bounded local log. Normal
  exits and application shutdown do not trigger renderer recovery.

## [0.31.0] - 2026-10-01

### Added

- **Mobile access controls.** Open Mobile access from the sidebar or Settings
  to configure a relay connection, generate a five-minute pairing QR code and
  revoke paired devices.
- **Encrypted remote terminal access.** The desktop connects to a relay over
  WSS and lets paired clients list workspaces and running sessions, receive
  terminal output and send input. Both peers connect outbound, so no VPN or
  router port forwarding is needed. Terminal traffic uses end-to-end encryption.
- **Self-hosted relay.** A relay server, Docker and Dokploy deployment files,
  protocol documentation and a phone smoke-test client are included. The mobile
  app is not included yet; remote access requires the desktop app to stay open.

### Changed

- **Relay address configuration.** Official builds can receive a relay address
  from the release configuration, with overrides in Settings or the local
  environment. No default server address is hardcoded.

### Fixed

- **Empty terminal snapshots.** New subscriptions receive a snapshot boundary
  even when the terminal buffer is empty, so remote clients can reliably switch
  from replayed output to live updates.

## [0.30.0] - 2026-09-28

### Changed

- **Terminals survive updates on Windows.** The terminal daemon now runs from
  its own copy of the runtime in `%LOCALAPPDATA%\Superior\daemon-host`
  instead of the install folder, so installing an update no longer ends
  running terminals. If the copy cannot be made or started, Superior falls
  back to the installed daemon as before. The first update from an older
  version still restarts terminals.
- **Updates stop the daemon only when necessary.** On Windows, installing an
  update brings the terminal daemon down only when it runs from the install
  folder.
- **Bundled ConPTY on Windows.** Terminals use the ConPTY shipped with
  node-pty and fall back to the system one when it is unavailable.

### Fixed

- **Terminal daemon diagnostics.** `daemon.log` records when each terminal
  exits and when the daemon itself stops, and start-up crashes are captured in
  `daemon-stderr.log`, so lost terminals can be traced.
- **Uninstall cleanup on Windows.** A real uninstall stops the relocated
  daemon and removes its runtime copy; updates leave it running.

## [0.29.0] - 2026-09-28

The 0.28.0 build failed on macOS and Windows and was never published, so its
changes also ship in this release.

### Added

- **Exact agent status.** Claude reports when it is working, waiting for
  your permission, or done through hooks Superior adds to its settings, and
  Claude and Codex are also recognized by their terminal titles. Sidebar
  indicators and notifications follow the agent's real turn instead of
  terminal output. Remove the hooks any time in Settings → Appearance.
- **Workspace sorting.** A sort menu in the sidebar orders workspaces within
  each project by Recent activity, Smart (needs you, then unseen results,
  then working), Name or Manual. Drag a workspace to place it exactly; the
  order is kept and sorting switches to Manual.
- **Administrator mode warning.** On Windows, Superior warns when it runs as
  administrator, which prevents Codex from starting, and explains how to fix
  it. The warning can be dismissed or turned off in Settings.

### Changed

- **Compact sidebar.** A smaller Workspaces header, a status dot for every
  workspace, plain branch names and the running-terminal count on the right.
  Workspace tree guides were removed.
- **Right-click actions.** Project setup and folder and workspace actions
  moved from hover buttons to the right-click menu, also available with the
  Menu key or Shift+F10.
- **Larger command palette.** ⌘K opens a wider palette with a prominent
  search field and keyboard hints.

### Fixed

- **Worktree setup on Windows.** Setup commands containing quotes no longer
  fail, because they reach `cmd.exe` unmodified.

## [0.28.0] - 2026-09-13

### Added

- **Automatic worktree preparation.** Configure setup commands and optional
  local file copies per project. New worktrees, including those created by
  Tasks, finish preparation before agents start. Failed preparation preserves
  the checkout and blocks agent launch until a successful retry.
- **Workspace setup controls.** Hover over a local workspace in the sidebar
  to open its gear icon, or use the workspace menu. Configure preparation and
  inspect its status, live output and errors, stop a running setup, or retry
  in the same worktree. Tasks also reuse the original checkout when retrying
  a preparation failure.
- **Global accent color.** Choose a custom accent in Settings → Appearance.
  The color applies throughout the interface, persists across restarts and
  can be reset to the current theme's default palette.

### Changed

- **Workspace tree guides.** Connecting lines in the sidebar make the
  relationship between projects and their workspaces easier to follow.

## [0.27.0] - 2026-09-11

### Added

- **Terminal preferences.** A new Settings → Terminal section with a live
  preview controls fonts, ligatures, cursor appearance, independent light/dark
  palettes, contrast and inactive-pane opacity. Preferences apply to existing
  terminals, persist across restarts and can be reset separately.
- **Terminal interaction and rendering controls.** Configure scroll speeds,
  retained history, macOS Option-as-Alt behavior and GPU acceleration with
  automatic fallback. Optional copy on selection, right-click paste,
  focus following the mouse and OSC 52 clipboard writes are also available.

### Changed

- **Reorder usage profiles.** Drag profiles in the bottom usage bar or use
  Alt+Left/Right while a profile is focused. The selected order is saved
  across app restarts.

## [0.26.1] - 2026-09-11

### Changed

- **Terminal links open in Browser.** Cmd/Ctrl+click an HTTP/HTTPS URL in
  terminal output to open it in the same workspace's built-in Browser.
  Wrapped URLs are supported; ordinary clicks retain terminal selection.
- **File tree for empty Code workspaces.** Entering Code with no open files
  opens the right sidebar on Files. Workspaces with open files preserve the
  sidebar state, and manually closing the panel remains possible.

### Fixed

- Restore executable permissions on node-pty spawn helpers during installation,
  before tests or development runs, as well as in packaged apps. This fixes
  macOS release tests failing with `posix_spawnp failed` after a fresh install.
- Minify production renderer JavaScript to keep builds within the existing
  bundle size limits as browser and review features grow.
- Account for Windows ConPTY consuming bracketed-paste delimiters in the raw
  Node test fixture while still verifying the complete review text and Enter.

## [0.26.0] - 2026-09-11

### Added

- **Diff review comments.** Add, edit and remove comments beside diff lines,
  preview the combined request and send it to a running agent in the current
  workspace. Comments retain their original file, line and nearby code, persist
  across app restarts and remain available after sending or subsequent edits.
- **Browser workspace.** Preview a running development server inside the app
  with an address bar, Back, Forward and Reload. Each workspace remembers its
  last URL. Pages run in an isolated, sandboxed Chromium view, and browser
  views hide while application dialogs are open.
- **Design Mode.** Select a page element without activating it, inspect its
  screenshot crop, HTML and computed CSS, then send a change request and local
  PNG path to a running agent in the same workspace. Selection and draft text
  remain available when switching views during the app session.

### Changed

- Renamed the terminal workspace segment to **CLI**. The title-bar switch now
  offers **CLI · Code · Browser**, and the workspace shortcut cycles through
  all three views. Browser pages support Cmd/Ctrl+L for the address bar and
  application navigation shortcuts.

## [0.25.0] - 2026-09-11

### Added

- **Dedicated Code workspace.** Switch between Terminals and Code from the
  center of the title bar or with the configurable Cmd/Ctrl+Shift+E shortcut.
  Files opened from the project tree, search or terminal links get their own
  tabs, with existing tabs reused when reopening a file.
- **Split file editors.** View two files side by side, move tabs between editor
  groups by dragging or using the split button, resize the divider and merge
  groups. Each workspace remembers its open file paths, groups and selected
  view across app restarts.
- **First-run setup guide.** Choose a language, preview themes and optionally
  configure separate Claude or Codex account spaces. The guide supports all
  five interface languages and can be reopened from Settings.

### Changed

- **Continuous work across views.** Terminals keep running behind Code, while
  open editors retain unsaved edits, undo history, cursor and scroll when
  switching tabs, workspaces, views or settings. Cmd/Ctrl+W closes the focused
  file tab with confirmation for unsaved edits; Cmd/Ctrl+S saves its contents.
- **Refined profile controls.** A compact profile selector sits on the right
  of the title bar. Profile management uses clearer rows, color avatars,
  an active-profile badge and a separate area for adding profiles.
- **Cleaner workspace navigation.** Improved folder/workspace hierarchy,
  selection and activity indicators, plus clearer update-button progress
  states. Right-sidebar tabs use icons with tooltips and accessible labels,
  retaining change totals, task counts and keyboard navigation.
- **Consistent settings and themes.** Settings sections share a more consistent
  layout and adapt better to narrow windows. Dark window chrome uses matte
  surfaces, and the selected workspace mode has clearer light-theme contrast.
  New installations default to Light; existing theme choices are preserved.

### Fixed

- Menus and dialogs remain opaque and readable in Glass and gradient themes.
  Tooltips appear above modal backdrops instead of being dimmed or obscured.

## [0.24.0] - 2026-09-10

### Added

- **Independent terminal themes.** Each terminal header now has a sun/moon
  toggle for its own light or dark theme, without changing the application or
  other terminals. Colors update in place without restarting the process.
  Terminals follow the application theme until overridden; overrides last for
  the lifetime of the terminal view. Tooltips are localized in all five languages.

### Changed

- Updated the README application screenshot to show the current workspace,
  split terminals and AI account usage footer.

## [0.23.0] - 2026-09-10

### Added

- **Terminal splits without tabs.** A split icon in each terminal header opens
  the same preset picker as the add button, followed by left, right, above or
  below placement. Different agents and custom presets share one workspace.
- **Drag-to-dock terminal layouts.** Drag a terminal header onto another pane
  to place it at any of its four edges, with a preview of the resulting position.
  Existing terminals remain mounted without restarting their processes.
- **Persistent nested layouts.** Resize individual splits, close panes to reclaim
  their space and restart terminals in place. Existing grids retain their sizes
  during migration; maximize, broadcast and the 12-pane limit remain supported.
- **Account detail tooltips.** Hover or focus a footer account to see all its
  limits, reset times, plan, profile directory and available Codex reset tickets.
- **Usage reset notifications.** Confirmed quota-period resets for selected
  footer accounts and successful reset-ticket applications show a rounded banner
  at the top of the app with a short chime. It disappears after eight seconds
  without taking keyboard focus. Initial loads and failed lookups do not alert.

### Changed

- **Clearer AI usage footer.** Claude shows its five-hour limit alongside the
  weekly limit. Separators distinguish account blocks rather than splitting
  account names from their usage, and redundant remaining/used text is removed
  from the compact bar while staying available in the details.
- **Preset menus fit small panes.** The shared picker is rendered above panel
  boundaries and supports keyboard navigation and viewport-clamped placement.

## [0.22.1] - 2026-09-10

### Fixed

- **Windows release tests.** The account-usage test filesystem now accepts native
  Windows path separators, so credential and reset-ticket tests run correctly.
- **macOS signing.** Backported the keychain password fix for electron-builder
  26.15.3, keeping certificate import and keychain passwords separate. Signing
  and notarization remain enabled, with a regression test for the actual builder
  implementation and a version guard for future dependency upgrades.

## [0.22.0] - 2026-09-10

### Added

- **Claude and Codex account usage footer.** View subscription limits, usage
  percentages and reset times without leaving the workspace. A refresh icon
  reloads usage, while Profiles & options offers used/remaining percentages,
  compact details and persistent profile selection.
- **Usage for custom memory profiles.** Default and custom Claude/Codex
  configuration directories use their own credentials. Profiles sharing an
  account share its limits; credentials remain in the main process.
- **Codex reset tickets with explicit confirmation.** Each Codex profile shows
  available tickets and expiry dates when supplied by the provider. Using a
  ticket requires CONFIRM, checks that the account has not changed and refreshes
  usage afterwards. Duplicate clicks are guarded and ambiguous requests can be
  retried with the same request ID during the current app session.

### Changed

- **Clearer usage values.** Footer limits and percentages are visually separated,
  with percentages in distinct highlighted blocks. Missing usage or ticket data
  is shown as unavailable rather than zero. Footer controls and messages are
  localized in all five supported languages.

## [0.21.2] - 2026-09-08

### Fixed

- **Copy terminal text from the context menu.** Right-clicking a terminal now
  offers a localized Copy action for the selected text, including on Windows.
  The action is disabled without a selection, and keyboard shortcuts retain
  their existing behavior.
- **No false completion notifications during pauses or redraws.** Terminal
  attention now comes from explicit alerts or an actual process exit instead
  of a short period without output. Historical scrollback, Windows progress
  updates and daemon disconnects no longer trigger completion notifications.
- **Fewer duplicate and stale notifications.** Repeated alerts are coalesced
  until the next user interaction, notifications for the same session replace
  older ones, and focus and settings are checked again before delivery.
  Closing a terminal clears its timers and pending alerts; activity in another
  terminal no longer clears an unread attention indicator.

### Changed

- **More accurate terminal status labels.** The activity pulse indicates incoming
  output, while alerts say the terminal needs attention, since an agent may be
  awaiting approval. Interactive agents must emit a supported terminal alert
  to notify between turns; completion is no longer guessed from silence.

## [0.21.1] - 2026-09-01

### Changed

- **A denser, clearer workspace sidebar.** Project groups and worktrees now use
  compact rows, stronger hierarchy, full-width active states, right-aligned
  counts and clearer activity indicators, with project actions appearing on
  hover instead of reserving permanent space.
- **More room for terminal content.** The separate workspace tab strip has been
  removed, while the saved-prompt and broadcast controls now live in the window
  top bar. Broadcast keeps its active-state feedback and both controls disable
  themselves when the current view cannot use them.

## [0.21.0] - 2026-08-17

### Added

- **Syntax highlighting for source previews.** File previews now detect and
  highlight PHP, JavaScript, TypeScript, JSON, HTML, CSS, Markdown, Python,
  shell and other commonly used languages while keeping unsupported text files
  readable through the same editor.
- **Expressive file icons in the Files sidebar.** Common source, configuration,
  document, archive and media formats now have recognizable type-specific icons
  and colors instead of sharing one generic file glyph.
- **One-click terminal recovery after a system shutdown.** When macOS or another
  operating system stops previously running PTYs, Superior restores their tabs,
  grid positions, names and launch metadata, then offers one action to restart
  every interrupted terminal across all workspaces.

### Changed

- **More useful project-content search results.** Cmd/Ctrl+Shift+F now keeps five
  result rows visible before scrolling and shows a separate ten-line,
  syntax-highlighted source preview. The matching source line is fixed in the
  fourth preview row, with its original line number and exact match highlighted.

### Fixed

- **Terminal sessions survive in-app updates on macOS and Linux.** The
  Windows-only NSIS executable-lock workaround was shutting down the terminal
  daemon on every platform and killing all of its PTYs. Non-Windows updates now
  leave the detached daemon alive so the updated app reconnects to the same
  running terminals; Windows keeps the required installer-lock handling.

## [0.20.0] - 2026-08-11

### Added

- **File previews now open as workspace tabs.** Opening a file from the right
  sidebar or a terminal link creates a file tab beside the terminal tabs instead
  of splitting the main area. Switching back to a terminal keeps editor state and
  unsaved changes intact, while closing or replacing a dirty file remains guarded.
- **Fast project file search with double Shift.** Pressing Shift twice opens a
  keyboard-first file finder with path previews, arrow-key navigation and direct
  opening into a file tab. Multi-part queries match every partial term anywhere
  in the relative path, so terms can belong to different folders or the filename.
- **Project-wide content search.** Cmd/Ctrl+Shift+F searches bounded text files
  across the active project and shows the file, relative path, line and column,
  plus a highlighted context preview. Selecting a match opens the file tab and
  reveals the matching line. The shortcut is configurable and the action is also
  available from the command palette.

### Changed

- **Safer, bounded project searches.** Content search skips `.git`,
  `node_modules`, binary files and oversized files, and caps visited files and
  returned matches so large repositories cannot trigger unbounded reads.

## [0.19.5] - 2026-08-10

### Added

- **Open terminal file links inside Superior.** A new `Superior` choice under
  “Open files with” sends validated Cmd/Ctrl-clicked paths to the built-in file
  preview and editor, using the same flow as opening a file from the Files panel.
- **Optional workspace tools in the sidebar.** Workspace search, favorites and
  recently visited shortcuts can now be enabled from Appearance settings and
  remain hidden by default for a calmer sidebar.

### Changed

- **A cohesive card-and-island interface.** The title bar, workspace sidebar,
  terminal grid, right panel and Settings now share rounded floating surfaces,
  consistent spacing and cleaner parent backgrounds. Settings navigation,
  controls, tables and lists are split into distinct island panels.
- **Refined light and dark themes.** The light palette is cleaner and less
  yellow, the dark palette has stronger depth and contrast, and terminal chrome,
  window controls and sidebar surfaces now fit both themes more consistently.

### Fixed

- **Maximized terminals are remembered per workspace tab.** Each tab can keep
  one independent maximized terminal, so maximizing in another workspace or tab
  no longer restores the previous one. Closing a tab cleans up only its state,
  while restarting a terminal preserves its maximized state.
- **Panel and terminal edge artifacts.** The right panel keeps its outer inset,
  terminal cells sit flush against the intended edge, and stray parent, lower
  panel and corner backgrounds no longer show through rounded terminal borders.
- **Profile and window chrome interactions.** Focused profile fields and the Add
  profile action no longer clip, profile accent changes apply immediately, and
  window controls and top-bar separators align with the redesigned chrome.

## [0.19.4] - 2026-08-06

### Added

- **Faster workspace navigation.** The sidebar now supports workspace search,
  favorites and recently visited workspaces, with clearer empty states and
  more discoverable project actions.
- **More helpful first-run and error states.** Opening a project now offers
  clearer local, Git and SSH entry points, while failed Git repository loading
  can be retried or redirected to integration settings.

### Changed

- **Clearer, calmer workspace sidebar.** Folder sections are visually grouped,
  workspace details are easier to scan, and secondary actions appear on hover
  instead of permanently competing with the project names.
- **More usable settings and panels.** Settings content has improved spacing,
  prompts and daemons can be filtered, the Files panel is the default right
  panel, and key controls now expose stronger keyboard and screen-reader
  semantics across the supported languages.
- **Improved macOS title bar spacing.** The sidebar toggle now has a clearer
  separation from the native window controls.

### Fixed

- **Queued Claude and Codex tasks now continue correctly.** Each queued prompt
  runs in one-shot mode and exits after completing, so the next task starts
  instead of remaining blocked behind an idle interactive process with an
  active Cancel action.

## [0.19.3] - 2026-07-20

### Fixed

- **The profile dropdown stays above terminal content.** The title bar now has
  an explicit stacking layer, so the centered profile menu is fully visible
  instead of being covered by terminals while remaining below global overlays.

## [0.19.2] - 2026-07-17

### Fixed

- **Windows updates no longer stall on "Superior cannot be closed."** The
  terminal daemon runs the app's own executable, so an instance left alive after
  the window closed kept a lock on the file the NSIS updater has to replace — the
  installer asked you to close the app manually and retry (which only worked once
  the daemon idled out). The app now shuts the daemon down before installing an
  update, on both the "restart to install" action and the install-on-quit path.
- **Terminal search no longer crashes the renderer on old scrollback.** Match
  decorations could make xterm dereference a missing marker and replace the
  whole window with the error boundary. Search now uses the safe selection-only
  path, contains stale-addon failures during terminal teardown, and routes find
  shortcuts to an open file preview unless the terminal has focus.
- **The profile switcher is truly centered.** Its position is pinned to the
  title bar's midpoint, so changing Git status, branch text, panel controls or
  window controls on either side can no longer shift it off center.

## [0.19.1] - 2026-07-12

### Fixed

- **Exited terminals no longer pile up across restarts.** A finished terminal —
  most often a `claude` that ended while the app was quit, so its exit went
  unheard — was persisted as a restartable "dead cell" and restored on every
  launch, accumulating beside the live terminal it was relaunched next to (one
  running Claude becoming three, two of them exited). A dead cell now survives
  exactly one launch to be restarted, then is pruned; live daemon sessions are
  unaffected.

## [0.19.0] - 2026-07-11

### Fixed

- **Terminals survive a daemon restart.** After a daemon crash or a dropped
  socket, mounted terminals silently stopped receiving output and hung on
  "running" until an app restart. The client now re-attaches to its sessions
  after reconnecting, sessions the new daemon no longer knows about become
  restartable cells instead of frozen ones, and a `list` request that times out
  during the outage no longer downgrades every live session — which previously
  spawned duplicate agents on restart.
- **Fast-failing commands always report their exit.** A command that died within
  milliseconds (a typo'd binary, a missing CLI) could exit before anything
  observed it, leaving the cell "running" forever and blocking that folder's task
  queue. The daemon now fans the exit out to every client, synthesizes one for a
  failed attach, and the task queue tracks in-flight state so it can still close
  the task.
- **Your profiles survive a corrupt store.** A corrupt `workspaces.json` was
  treated like a missing one and replaced with an empty state that then
  overwrote your profiles, folders and workspaces; it is now preserved as
  `.corrupt` and read through a validator that tolerates malformed entries.
- **Correct diffs for non-ASCII and spaced filenames.** Git's default path
  quoting made a diff of `á.txt` arrive with an empty path — breaking
  stage/unstage — and paths containing spaces or ` b/` were mis-split. Diffs now
  run with quoting disabled, decode C-quoted paths, and resolve the header
  ambiguity by preferring the split where both sides agree.
- **No half-switched working tree on slow git hooks.** Checkout, stash, commit
  and worktree operations shared a 5-second timeout that could `SIGTERM` them
  mid-operation under a slow pre-commit hook or a large tree; mutating git
  commands now get a 120-second budget, leaving the short timeout to read-only
  probes.
- **UI no longer stalls on shell probes.** Detecting shell command status ran a
  login shell synchronously inside an IPC handler, freezing the whole main
  process (and the UI) for up to five seconds under slow shell dotfiles; it now
  probes asynchronously. The usage tracker also stopped reading entire
  multi-megabyte transcripts synchronously on every poll.
- **Lighter persistence and polling.** Divider drags and terminal resizes no
  longer rewrite session and layout JSON on every pointer move (persisted once on
  release, resizes debounced), git-status polling is scoped to the active
  profile's folders instead of sweeping every repository ever added, and optional
  renderer features load lazily so the window paints sooner.
- **Windows daemon pipe isolation.** The daemon pipe name was derived from the
  first eight bytes of the userData path — effectively `C:\Users` on every
  machine — so all users and both dev and packaged installs collided on one pipe;
  it now hashes the full path with SHA-256.
- **Windows in-app updates.** The NSIS installer name now matches the filename
  in `latest.yml`, allowing the in-app updater to download and install Windows
  releases instead of requiring a manual download. The release workflow now
  verifies this before publishing.
- **Overlay, window and focus fixes.** Escape and global chords now respect the
  frontmost overlay (prompt picker, command palette, project and confirm modals)
  instead of reaching through it and closing the terminal behind; the show/hide
  hotkey and `superior <dir>` recover after the window is re-created on macOS;
  the auto-stash flag is reported when a checkout fails; and several IPC loads no
  longer spin forever on a rejected call.
- **Stability and resource sweep.** Bounded a set of unbounded buffers (terminal
  bus, usage store, transcript watchers, orphaned status files), stopped a
  malformed `presets.json` entry from breaking the whole list, surfaced clean
  error messages instead of Electron's raw invoke envelope, kept a valid repo
  from being mislabeled "not a repository", and localized the in-terminal exit
  notice.
- **Hardened boundaries and startup.** The renderer recovers from a transient
  startup failure through an error boundary and retry instead of a blank window,
  IPC payloads are validated at the boundary, a failed persistence write is no
  longer reported as success, and the daemon log is capped so it cannot grow
  without bound.

### Security

- **Integration tokens encrypted at rest.** Forge tokens were stored in plaintext
  in `integrations.json`; they now go through the OS keychain via Electron
  `safeStorage`, with a one-time migration and a plaintext fallback only where no
  keyring exists. Cloning was hardened alongside: the URL is scheme-checked and
  passed after `--`, the token is delivered through ephemeral git config instead
  of the argv-visible URL, the destination is kept inside the chosen parent
  directory, and the shell-open and read-only worktree handlers now enforce the
  same workspace-containment rule as every other entry point.

## [0.18.0] - 2026-07-09

### Added

- **Paste clipboard images into the terminal.** xterm's built-in paste is
  text-only, so a copied image never reached the agent. Paste is now intercepted
  in the capture phase, the bytes are saved to a temp file in the main process,
  and its path is inserted — so Claude/Codex can read the image just like a
  drag-and-dropped file.
- **Launch presets on remote SSH workspaces.** Terminal presets now run through
  the system `ssh` client in the remote directory, with the host/path and
  command inputs validated before launch.

### Fixed

- **Crash-safe settings and state.** Every JSON store (workspaces, tasks,
  presets, integrations, layouts, terminal sessions) now writes atomically via a
  temp file and rename, so an interrupted write can no longer truncate a file and
  silently reset your data to defaults. An unparseable file is preserved as
  `.corrupt` instead of being overwritten.
- **Lighter git status polling.** The working-tree summary no longer reads the
  contents of every untracked file on each poll — it still counts all files but
  reads only a bounded, parallelized sample — so a repository without a
  `.gitignore` (e.g. an untracked `node_modules`) no longer freezes the app.
- **Language switch keeps your terminals.** Changing the UI language no longer
  re-runs session restore, which previously dropped terminals that had exited
  during the session and reset the active cell.

### Security

- **Renderer navigation hardening.** The main window blocks top-frame navigation
  away from its own bundle, and external links open in the system browser only
  for `http(s)` URLs — untrusted repository content can no longer redirect the
  renderer or trigger arbitrary OS protocol handlers.

## [0.17.0] - 2026-07-08

### Added

- **Remote SSH workspaces.** Open Project now includes a Remote SSH source that
  stores an SSH host/alias plus remote path, can test the connection, and runs
  terminal presets through the system `ssh` client in that remote directory.
  Remote workspaces are marked in the sidebar and deliberately keep local-only
  file, git, task and worktree features disabled.

### Fixed

- **Terminal cells survive OS restarts.** Terminal sessions are persisted as
  restartable snapshots, so an app relaunch after the daemon is gone restores
  the terminal grid cells instead of dropping them.

## [0.16.0] - 2026-07-07

### Added

- **Open file paths from terminal output.** Cmd/Ctrl+click a path in any
  terminal to open it in your editor. A link provider scans terminal lines for
  path-like tokens (absolute, `~/`, cwd-relative, with optional `:line:col`),
  validates them against the opened workspace folders, and underlines only the
  paths that actually exist. The target editor is configurable — OS default,
  VS Code, Cursor, Zed (via URL schemes), or Sublime Text, PhpStorm, WebStorm
  (via their CLI) — and jumps to the exact line and column when present.
- **Editor picker with icons.** The editor dropdown in settings now shows a
  brand-colored monogram badge for each editor (VS, C, Z, S, PS, WS) and a
  monitor glyph for the OS default, so options are easy to scan. It is
  keyboard-navigable with Escape and outside-click dismissal.
- **Agent activity signals.** Per-session busy/attention dots appear on cells
  and the tab strip, dead terminals get a restart chip, and task failures raise
  a toast with retry support.

### Changed

- **UI/UX overhaul across shell, terminals, panels and settings.** The right
  panel is drag-resizable with persisted width and tab; the diff view gains
  two-column line numbers, auto-collapse for large diffs, stable expansion
  across staging, and stage-all-and-commit; history supports load-more and
  error states; terminal search shows a match counter with highlighted
  decorations; tasks support retry and reordering.
- **Shortcut changes.** Quick-launch default moved to `mod+t` (`ctrl+§` was
  ISO-only) and terminal cycling to `mod+alt+arrows`, with old defaults
  migrated automatically; Escape now exits settings; added shortcut-conflict
  detection and a focus-cell binding in Keyboard settings.
- **Consistency, accessibility and i18n.** Layered Escape handling via an
  overlay stack, modal focus trap, keyboard-accessible sidebar rows and a
  radiogroup segmented control, tone-aware error notes, and ~40 new i18n keys
  across all five locales.

### Fixed

- **Data-loss guards.** Closing running terminals/tabs and deleting a layout
  preset now ask for confirmation; the file preview warns on unsaved changes
  and checks the on-disk mtime before saving; global shortcuts no longer fire
  behind open overlays.
- **Quieter notifications.** The finished notification is debounced by 3s so
  mid-task pauses stop firing it, and SIGINT/SIGTERM exits no longer show as
  errors.

## [0.15.0] - 2026-07-04

### Added

- **Task queue.** A new **Tasks** tab in the right panel queues agent work per
  project: each task is a prompt plus a terminal preset, optionally launched in
  a freshly created branch workspace (git worktree) so parallel tasks never
  collide. Tasks run one at a time per project — the queued command is
  `<preset command> '<prompt>'`, and the next task starts automatically when
  the previous task's terminal exits (quit the CLI to advance, or use a
  headless preset like `claude -p` for a fully automatic queue). The queue can
  be paused, tasks canceled or removed, finished tasks report their exit code,
  and the whole queue persists across app restarts — tasks whose terminals
  survived in the daemon are picked up again on launch.
- **New "Light gradient" appearance theme.** A soft light gradient painted
  across the whole window with solid (non-transparent) dropdowns, available
  under Settings → Appearance. New users now default to this theme.

### Changed

- **Settings button moved to the sidebar.** The settings entry point now lives
  at the bottom of the sidebar instead of the top bar.

### Fixed

- **Opaque overlays on gradient themes.** Modals and overlays now stay fully
  opaque over the gradient themes instead of bleeding the background through.

## [0.14.0] - 2026-07-04

### Changed

- **Refreshed application icon.** New terminal-mark artwork with transparent
  rounded corners, applied across the macOS, Windows and Linux builds.

## [0.13.0] - 2026-07-04

### Added

- **New "Gradient" appearance theme.** A theme that paints the app-icon gradient
  (blue → violet → magenta → orange over near-black) across the whole window,
  with frosted-glass chrome floating on top. Unlike the macOS-only Transparent
  theme it is pure CSS, so it works on every platform. Pick it under
  Settings → Appearance.
- **App icon.** The macOS, Windows and Linux builds now ship with a proper
  application icon instead of the default Electron logo.

### Fixed

- **Theme choice persists across restarts.** Selecting the Gradient theme is now
  saved instead of silently reverting to the default on the next launch.

## [0.12.1] - 2026-07-02

### Changed

- **Much faster terminal output.** Terminal data from the daemon is now
  coalesced into a few large frames per tick and carried in a binary format
  instead of JSON, and a fast producer (e.g. `cat` of a huge file) is paused
  while the UI catches up — throughput is higher and memory stays flat under
  heavy output.
- **Snappier app under load.** Streaming terminal output no longer re-renders
  the whole window — only the sidebar activity indicators update, and terminals,
  the sidebar, and grid resizing are cheaper to redraw. Dragging grid dividers
  is smoother.
- **Lighter git polling.** Branch/diff badges are refreshed with far fewer git
  processes (one shared status call instead of several per panel), polling
  pauses while the window is hidden, and unchanged results no longer trigger
  UI updates.
- **Faster startup and settings.** The window appears without waiting for the
  worktree check, the CLI tools health check no longer freezes the app while
  probing login shells (it runs in the background and caches its result), and
  settings are kept in memory instead of re-read from disk.
- **Large markdown files open without stalling.** Syntax highlighting in the
  markdown preview is skipped for very large documents.

### Fixed

- **No stray branch tooltip over the open branch switcher.**

## [0.12.0] - 2026-07-01

### Added

- **Tabs hold their own terminal grid.** Each tab is now a container for an
  independent terminal grid, so you can keep a different arrangement of
  terminals per tab and switch between whole layouts within one workspace.

### Changed

- **Open or clone a project from one place.** The sidebar's separate "Open from
  folder" and "Clone project" buttons are replaced by a single **Open / Clone
  project** entry that opens a modal offering two sources — a local folder from
  this computer, or a repository from a connected git integration. The git
  browser is always visible; when no integration is configured it links straight
  to the settings to add one.
- **Themed hover tooltips.** Native OS `title` bubbles are replaced app-wide by a
  custom tooltip that matches the app theme, with a short open delay, smart
  above/below placement, an arrow, and viewport clamping so it never spills
  off-screen.
- **Grouped branch switcher.** The branch switcher now separates local and remote
  branches into their own sections.

## [0.11.0] - 2026-06-28

### Added

- **Edit files in the preview pane.** The right-sidebar file preview is now an
  editor for text and JSON files: an unsaved-changes dot next to the file name,
  a **Save** button, and a configurable Save shortcut (⌘/Ctrl+S by default).
  Very large (truncated) files stay read-only so a save can't drop the part that
  wasn't loaded.
- **Per-workspace git stats.** Each workspace row in the sidebar shows its
  uncommitted +/- line counts instead of the running-terminal count.
- **Restart an exited terminal in place.** When a preset command exits (e.g.
  Ctrl+C) the dead terminal can re-run its original command in the same slot —
  press Enter in it, or use the new restart button in the cell bar / tab strip.

### Changed

- **Full-width sidebar rows.** Folder and workspace hover highlights now span
  the full width of the sidebar.
- **Rename workspaces from a button.** A pencil button on each workspace row
  opens the inline rename (double-clicking the name still works).
- **Confirm before removing a workspace.** Removing a plain workspace now asks
  for confirmation, matching the prompt already shown for worktree-backed ones.

## [0.10.0] - 2026-06-26

### Added

- **Profile accent colors.** Each profile can carry its own color, set from the
  profile manager via a swatch popover next to the profile's delete button
  (presets, a custom picker, or none). The active profile's color tints the app
  title bar and the sidebar, so the profile you've switched to is recognizable
  at a glance.

### Changed

- **Terminal colors stay on the terminal.** A terminal preset's color now tints
  only that terminal's own topbar/tab instead of the whole app title bar,
  keeping the app chrome reserved for the active profile's color.

## [0.9.0] - 2026-06-24

### Added

- **Open a folder from the terminal.** Install a `superior` command (one click in
  **Settings → Command line**) and run `superior .` in any directory to open it in
  the app. If the app is already running, the folder opens in the current window
  instead of launching a second instance; otherwise it starts the app with that
  folder active. The installer writes the launcher and puts it on PATH without
  needing elevated permissions.

## [0.8.1] - 2026-06-23

### Fixed

- **Folders stop pulsing while still working.** A short pause in a terminal's
  output is no longer mistaken for the prompt finishing, so a folder no longer
  starts its attention pulse while its loader is still spinning. The pulse now
  fires only once the session has truly gone idle.

## [0.8.0] - 2026-06-23

### Added

- **Switch Git branches from the title bar.** Click the branch name to open a
  searchable dropdown of local branches and check one out. Switching never
  discards work: non-conflicting edits are carried over, while conflicting
  uncommitted changes are detected and offered a **Stash & switch** (recoverable
  later with `git stash pop`). Branches checked out in another worktree are
  listed but disabled. The search box also doubles as a name field — type a new
  name to **create a branch from the current one** and switch to it.
- **More keyboard shortcuts.** Open folder, previous/next workspace,
  previous/next profile, and manage profiles are now rebindable in
  **Settings → Keyboard**, so the app can be driven entirely from the keyboard.
- **CLI availability check.** Terminal presets show whether `claude` and `codex`
  are installed and runnable in the terminal this app launches. When a CLI is
  installed but invisible to the app's shell (its PATH lives only in an
  interactive rc file like `~/.zshrc`), a one-click fix adds it to the env file
  the app's shell actually reads.

### Changed

- **Steadier title bar.** The bar is now a fixed three-column layout, so the
  centered profile switcher no longer shifts when the left side changes width
  (Git status appearing/disappearing, branch name, switching profile/folder).

### Fixed

- **Profile keeps its active project.** Switching to another profile and back now
  restores the project you had focused instead of jumping to a different one.

## [0.7.0] - 2026-06-23

### Added

- **Profiles.** A new **PROFILE** switch in the center of the title bar opens a
  dropdown to pick a profile — each profile keeps its own separate set of
  projects (folders). A **Manage profiles…** entry opens a dialog to add,
  rename, and delete profiles. Deleting a profile removes its folders and their
  workspaces; the last remaining profile can't be deleted. Existing projects are
  migrated into a **Default** profile on first launch, and the selected profile
  is remembered across restarts. Localized in all five languages.
- **Remembered folder expand/collapse state.** Whether a project is rolled up or
  expanded in the sidebar is now saved, so each project reopens in the same state
  you left it in.

## [0.6.0] - 2026-06-22

### Added

- **Edit a project's appearance.** Right-click a project (folder) in the sidebar
  — or use the pencil button that appears on hover — to open an **Edit** dialog
  where you can upload a custom folder icon and set a display name. The project's
  path stays fixed; only its look changes. Localized in all five languages.
- **Diff stats next to the branch.** The title bar now shows the working-tree
  line counts beside the branch name — green `+added` and red `−removed` — when
  the folder is a Git repository and has uncommitted changes.

## [0.5.0] - 2026-06-21

### Added

- **In-app auto-update.** When a new version is available, the **Update** button
  now downloads the signed build in the background — showing a progress bar — and
  then offers **Restart & install** to apply it, instead of opening the GitHub
  release page. If a release has no update feed (or in dev), it falls back to
  opening the download page. Localized in all five languages.

  Note: auto-update activates for users running this version or newer; updating
  from an older build still opens the release page once.

## [0.4.0] - 2026-06-21

### Added

- **Reorder projects in the sidebar.** Drag a project (folder) header to move it
  up or down; a grab handle appears on hover and the new order is saved, so it
  persists across restarts. Workspaces within a project keep their order.

## [0.3.1] - 2026-06-21

### Fixed

- **macOS "damaged and can't be opened" error.** Release builds are now signed
  with a Developer ID and notarized by Apple, so they open with a normal
  double-click instead of being blocked by Gatekeeper. Unsigned builds also get
  an ad-hoc signature as a fallback so they can be opened via right-click → Open.
- **Terminal daemon timeout in packaged builds.** Restored the executable bit on
  node-pty's bundled `spawn-helper`, which npm strips from the tarball; without
  it the terminal failed with "Timed out waiting for the terminal daemon."

## [0.3.0] - 2026-06-21

### Added

- **Update notifications.** The app checks the project's GitHub releases on
  launch (and every few hours) and, when a newer version is published, shows a
  banner with an **Update** button at the bottom of the sidebar. The button
  opens the release page to download the new build; the collapsed sidebar shows
  a compact update badge instead. Localized in all five languages.

## [0.2.0] - 2026-06-21

### Added

- **Cycle terminals from the keyboard.** New `Control + Left` / `Control + Right`
  shortcuts step the active terminal through the current workspace, wrapping at
  the ends. Works in both tabs and grid mode and is rebindable in
  Settings → Keyboard.
- **"Working" indicator.** While a workspace's terminal is producing output, its
  tab shows an animated spinner instead of the static running dot.
- **Workspace finished pulse.** When a terminal finishes while you're focused
  elsewhere, its workspace tab pulses to get your attention. Focusing the
  workspace clears it; a terminal that finishes in the focused workspace doesn't
  pulse.
- **Configurable attention color.** A color picker in Settings → Appearance sets
  the pulse color (default Catppuccin peach), localized in all five languages.

### Fixed

- **Terminal now follows new output.** Live output reliably stays pinned to the
  bottom, while scrolling up to read history still pauses auto-follow as
  expected.
- Restored the `Control + Left` / `Control + Right` bindings in the
  main-process settings defaults so they persist correctly.

## [0.1.0]

- Initial release.
