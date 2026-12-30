//! The main window: top bar, sidebar (workspaces → default / worktrees →
//! terminals), split terminal panes (or settings) and the status footer.

mod add_project;
mod appearance;
mod branch_picker;
mod changelog;
mod chat_items;
mod chat_markdown;
mod chat_select;
mod chat_view;
mod commands;
mod control;
mod control_team;
mod dashboard;
mod file_explorer;
mod file_finder;
mod file_editor;
mod file_editor_view;
mod footer;
mod footer_menu;
mod git_bar;
mod git_view;
mod launcher;
mod main_area;
mod onboarding;
mod onboarding_steps;
mod onboarding_view;
mod palette;
mod panes_view;
mod relay;
mod profile_menu;
mod projects;
mod reveal;
mod sessions;
mod settings;
mod settings_agents;
mod settings_skills;
mod settings_fallback;
mod settings_kit;
mod settings_mobile;
mod settings_phones;
mod settings_presets;
mod settings_roles;
mod settings_shortcuts;
mod settings_terminal;
mod side_modules;
mod settings_integrations;
mod sidebar;
mod sidebar_menu;
mod sidebar_resize;
mod sidebar_terminals;
mod tab_bar;
mod tab_menu;
mod tab_place;
pub(crate) mod tabs;

pub const SIDEBAR_MIN: f32 = sidebar_resize::MIN_WIDTH;
pub const SIDEBAR_MAX: f32 = sidebar_resize::MAX_WIDTH;
pub use side_modules::{MODULE_MAX, MODULE_MIN, RIGHT_SIDEBAR_MAX, RIGHT_SIDEBAR_MIN};
mod text_field;
mod topbar;
mod update;
mod usage_refresh;
mod usage_card;
mod widgets;
mod workspace_drag;
mod workspace_layout_settings;
mod workspace_panels;
mod worktree_dialog;
mod delivery;
mod agent_notes;
mod intelligence;
mod fallback;
mod handoffs;
mod alerts;
mod agents_module;
mod peek;
mod docker_dialog;

pub use sessions::store::lock as lock_terminal_layout;

use crate::agents::{otel, Launch, Provider};
use crate::git::{self, read_branch};
use crate::panes::Direction;
use crate::state::{AppState, Target};
use crate::terminal::{agent_activity::AgentActivity, Terminal};
use crate::theme;
use crate::usage::{now_ms, UsageReading};
use crate::usage_cache::Refresh;
use gpui::{div, prelude::*, Context, Entity, SharedString, FocusHandle, PathPromptOptions, Subscription, Task, Window};
use std::collections::HashMap;
use std::time::Duration;

gpui::actions!(
    superior,
    [NewTerminal, CloseTerminal, OpenSettings, ToggleSidebar, IncreaseFont, DecreaseFont, NextPane, PrevPane, NewTab, CloseTab, NextTab, PrevTab, Quit]
);

pub struct Session {
    pub id: u64,
    /// Stable id for paired phones (also the Claude Code session id).
    pub uuid: String,
    pub term: Entity<Terminal>,
    /// `None` for a plain shell.
    pub provider: Option<Provider>,
    /// Agent account the terminal was started with ("Claude · work").
    pub account: Option<SharedString>,
    /// Agent profile id, for its usage (read from the footer's data).
    pub profile: Option<String>,
    pub otel_status: otel::Status,
    /// Chat layer of an agent terminal; kept up to date while hidden.
    pub chat: Option<chat_view::ChatPane>,
    /// The pane shows the chat instead of the terminal.
    pub show_chat: bool,
    agent_activity: AgentActivity,
    launch: Launch,
    title: String,
    endpoint: Option<crate::terminal::daemon::Endpoint>,
    offline: bool,
    codex_thread: Option<uuid::Uuid>,
    /// Start time in ms since the Unix epoch (0 when unknown).
    pub created_at: i64,
}

pub use commands::RunCommand;
pub use tabs::{SelectTab, TargetPanes};
pub use file_editor::SaveFile;
pub use settings_shortcuts::apply_shortcuts;
pub use crate::workspace_layout::AppMode;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MainView {
    Terminals,
    Settings,
}

pub struct Superior {
    pub state: AppState,
    pub panes: HashMap<Target, TargetPanes>,
    pub branches: HashMap<Target, String>,
    pub view: MainView,
    pub mode: AppMode,
    pub git_view: git_view::GitView,
    pub usage: HashMap<String, UsageReading>,
    pub usage_loading: bool,
    /// When each profile was read, failed, or may be read again.
    pub usage_meta: HashMap<String, crate::usage_cache::UsageMeta>,
    pub notice: Option<String>,
    pub launcher: Option<launcher::Launcher>,
    pub palette: Option<palette::Palette>,
    pub file_finder: Option<file_finder::FileFinder>,
    /// File lists per workspace folder, for the file finder.
    pub file_index: HashMap<std::path::PathBuf, file_finder::FileIndex>,
    /// Files opened lately per workspace folder, most recent first.
    pub recent_files: HashMap<std::path::PathBuf, std::collections::VecDeque<String>>,
    /// Shift pressed twice opens the file finder.
    double_shift: crate::file_finder::DoubleShift,
    pub worktree_dialog: Option<worktree_dialog::WorktreeDialog>,
    docker_dialog: Option<docker_dialog::DockerStopDialog>,
    pub branch_picker: Option<branch_picker::BranchPicker>,
    pub profile_menu: Option<profile_menu::ProfileMenu>,
    pub git: HashMap<Target, git_bar::GitState>,
    /// Pane under the cursor while a pane header is dragged, and the drop side.
    pub drop_hint: Option<(u64, Direction)>,
    pub sidebar_menu: Option<sidebar_menu::SidebarMenu>,
    pub relay: relay::RelayRuntime,
    /// Pane whose × was clicked once while its agent works.
    pub confirm_close: Option<u64>,
    /// Agents started with `superior agent start`: pane uuid → (uuid of
    /// the starting pane, role id).
    pub agent_team: HashMap<String, (String, Option<String>)>,
    /// Prompts waiting to be typed into a pane, by session uuid.
    deliveries: HashMap<String, std::collections::VecDeque<delivery::Outgoing>>,
    /// Waits and exits of role agents, for notes to their lead.
    child_news: HashMap<String, agent_notes::ChildNews>,
    /// Agents at their usage limit and the agents that continue their work.
    intelligence: intelligence::Intelligence,
    fallbacks: fallback::Fallbacks,
    handoffs: handoffs::Handoffs,
    /// The number shown on the Dock icon.
    dock_badge: usize,
    /// The session shown in peek, by uuid.
    peek: Option<String>,
    /// Size of the terminal area at the last frame; new panes fill it as a grid.
    pub pane_area: std::rc::Rc<std::cell::Cell<(f32, f32)>>,
    /// Tab whose name is being edited in the tab bar.
    pub tab_rename: Option<tabs::TabRename>,
    /// Right-click menu of a tab.
    pub tab_menu: Option<tab_menu::TabMenu>,
    pane_menu: Option<panes_view::PaneMenu>,
    /// Inline "add account" form in Settings → Agents.
    pub account_form: Option<settings_agents::AccountForm>,
    /// Welcome tour, shown at first start.
    pub onboarding: Option<onboarding::Onboarding>,
    /// The "What's new" dialog.
    changelog: Option<changelog::Changelog>,
    /// Workspace whose name is being edited in the sidebar.
    pub workspace_rename: Option<sidebar_menu::WorkspaceRename>,
    /// Footer menu that shows or hides accounts.
    pub footer_menu: bool,
    pub settings_section: settings::SettingsSection,
    layout_feedback: Option<Result<&'static str, &'static str>>,
    /// Workspace selected in Layout settings. None edits the global layout.
    layout_workspace_id: Option<String>,
    /// Pointer y and module height when a module edge drag starts.
    module_resize: Option<(f32, f32)>,
    /// Shortcut being recorded: command id and the key it replaces (`None` adds one).
    shortcut_recording: Option<(&'static str, Option<usize>)>,
    shortcut_focus: FocusHandle,
    /// The push text fields in Settings → Mobile while the user edits them.
    push_text_form: Option<settings_mobile::PushTextForm>,
    /// The name field of a phone in Settings → Mobile while the user renames it.
    phone_rename: Option<settings_phones::PhoneRename>,
    /// The push kind shown in that editor: 0 waiting, 2 done (its first field).
    push_text_kind: usize,
    /// The filter typed above the shortcut list.
    shortcut_query: text_field::TextField,
    shortcut_query_focus: FocusHandle,
    /// Result of the last shortcut change.
    shortcut_note: Option<Result<String, String>>,
    /// Result of the last "install command" click in Settings → Agents.
    skill_panel: settings_skills::SkillPanel,
    cli_note: Option<Result<String, String>>,
    file_explorer: Option<file_explorer::FileExplorer>,
    file_editor: file_editor::FileEditor,
    terminal_preset_form: Option<settings_presets::TerminalPresetForm>,
    role_form: Option<settings_roles::RoleForm>,
    pub integration_form: Option<settings_integrations::IntegrationForm>,
    /// Workspace id → its forge repository, when one integration hosts it.
    pub forge_projects: HashMap<String, crate::forge::ForgeBinding>,
    forge_resolution: Option<Task<()>>,
    pub dashboard: dashboard::Dashboard,
    pub projects: projects::ProjectsView,
    pub add_project: Option<add_project::AddProject>,
    /// Free reset flow per agent profile (footer hover card).
    pub usage_reset: HashMap<String, usage_card::ResetUi>,
    /// Idempotency key per account fingerprint, reused until a final answer.
    pub reset_keys: HashMap<String, String>,
    next_id: u64,
    terminal_layout_dirty: bool,
    focus: FocusHandle,
    _usage_loop: Task<()>,
    _activity_loop: Task<()>,
    /// Answers `superior agent …` requests; `None` when it cannot listen.
    _control: Option<Task<()>>,
    _update_loop: Task<()>,
    updater: update::Updater,
    /// Last rendered activity per session, to repaint only on change.
    activity: Vec<(u64, crate::terminal::Activity)>,
    _appearance: Subscription,
    window_active: bool,
    _window_activation: Subscription,
    _save_terminals_on_quit: Subscription,
}

impl Superior {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        // Every 30 s: usage of profiles that are due (cheap when none is).
        // All workspace branches and forge links follow the usage interval.
        let usage_loop = cx.spawn(async move |this, cx| {
            let mut last_git = 0i64;
            loop {
                let ok = this.update(cx, |this, cx| {
                    this.refresh_usage(Refresh::Due, cx);
                    let interval = this.state.settings.usage_refresh_minutes.max(1) as i64 * 60_000;
                    if now_ms() - last_git >= interval {
                        last_git = now_ms();
                        this.refresh_branches();
                        this.refresh_active_git(cx);
                        this.resolve_forge_projects(cx);
                    }
                });
                if ok.is_err() {
                    break;
                }
                cx.background_executor().timer(Duration::from_secs(30)).await;
            }
        });
        // Output-based activity decays without new events; poll so dots go idle.
        let activity_loop = cx.spawn(async move |this, cx| {
            let mut last_git_poll = std::time::Instant::now();
            loop {
                cx.background_executor().timer(Duration::from_millis(250)).await;
                let update = this.update(cx, |this, cx| {
                    this.check_activity(cx);
                    if last_git_poll.elapsed() >= Duration::from_secs(5) {
                        this.poll_active_git(cx);
                        last_git_poll = std::time::Instant::now();
                    }
                });
                if update.is_err() {
                    break;
                }
            }
        });
        let (updater, update_loop) = update::Updater::start(cx);
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let appearance = cx.observe_window_appearance(window, |this, window, cx| this.apply_appearance(window, cx));
        let window_activation = cx.observe_window_activation(window, |this, window, cx| {
            this.window_active = window.is_window_active();
            if this.window_active {
                this.poll_active_git(cx);
            }
        });
        let save_terminals_on_quit = cx.on_app_quit(|this, _| {
            if this.terminal_layout_dirty {
                this.save_terminals();
            }
            std::future::ready(())
        });
        let view = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            view.update(cx, |this, cx| {
                if !this.confirm_file_editor_exit(window, cx) {
                    return false;
                }
                if this.terminal_layout_dirty {
                    this.save_terminals();
                }
                true
            }).unwrap_or(true)
        });
        let mut this = Self {
            state: AppState::load(),
            panes: HashMap::new(),
            branches: HashMap::new(),
            view: MainView::Terminals,
            mode: AppMode::Agents,
            git_view: git_view::GitView::new(cx),
            usage: HashMap::new(),
            usage_loading: false,
            usage_meta: HashMap::new(),
            notice: None,
            launcher: None,
            palette: None,
            file_finder: None,
            file_index: HashMap::new(),
            recent_files: HashMap::new(),
            double_shift: Default::default(),
            worktree_dialog: None,
            docker_dialog: None,
            branch_picker: None,
            profile_menu: None,
            git: HashMap::new(),
            drop_hint: None,
            confirm_close: None,
            agent_team: HashMap::new(),
            deliveries: HashMap::new(),
            child_news: HashMap::new(),
            intelligence: Default::default(),
            fallbacks: Default::default(),
            handoffs: Default::default(),
            dock_badge: 0,
            peek: None,
            pane_area: std::rc::Rc::new(std::cell::Cell::new(tabs::DEFAULT_AREA)),
            tab_rename: None,
            tab_menu: None,
            pane_menu: None,
            onboarding: None,
            changelog: None,
            footer_menu: false,
            workspace_rename: None,
            account_form: None,
            sidebar_menu: None,
            relay: relay::RelayRuntime::new(),
            settings_section: settings::SettingsSection::General,
            layout_feedback: None,
            layout_workspace_id: None,
            module_resize: None,
            shortcut_recording: None,
            shortcut_focus: cx.focus_handle(),
            push_text_form: None,
            phone_rename: None,
            push_text_kind: 0,
            shortcut_query: text_field::TextField::default(),
            shortcut_query_focus: cx.focus_handle(),
            shortcut_note: None,
            skill_panel: Default::default(),
            cli_note: None,
            file_explorer: None,
            file_editor: file_editor::FileEditor::default(),
            terminal_preset_form: None,
            role_form: None,
            integration_form: None,
            forge_projects: HashMap::new(),
            forge_resolution: None,
            dashboard: dashboard::Dashboard::new(cx),
            projects: projects::ProjectsView::new(cx),
            add_project: None,
            usage_reset: HashMap::new(),
            reset_keys: HashMap::new(),
            next_id: 1,
            terminal_layout_dirty: false,
            focus,
            _usage_loop: usage_loop,
            _activity_loop: activity_loop,
            _control: Self::start_control(cx),
            _update_loop: update_loop,
            updater,
            activity: Vec::new(),
            _appearance: appearance,
            window_active: window.is_window_active(),
            _window_activation: window_activation,
            _save_terminals_on_quit: save_terminals_on_quit,
        };
        if this.state.settings.auto_update_skills {
            this.update_installed_skills(cx);
        }
        this.apply_appearance(window, cx);
        this.restore_terminals(cx);
        this.focus_active(window, cx);
        this.load_usage_cache();
        this.refresh_active_git(cx);
        this.resolve_forge_projects(cx);
        this.relay_start(cx);
        apply_shortcuts(&this.state.settings.shortcuts, false, cx);
        if !this.state.onboarded {
            this.open_onboarding(window, cx);
        }
        this.show_changelog_once(window, cx);
        let ids: Vec<String> = this.state.workspaces.iter().map(|w| w.id.clone()).collect();
        for id in ids {
            this.sync_worktrees(&id, cx);
        }
        Self::listen_to_notifications(window, cx);
        this
    }

    fn check_activity(&mut self, cx: &mut Context<Self>) {
        let active_target = (self.window_active && self.view == MainView::Terminals && self.mode == AppMode::Agents)
            .then(|| self.state.active_target())
            .flatten();
        let mut now = Vec::new();
        // Agents that now wait for input or have finished: phones get a push.
        let mut news: Vec<(String, crate::terminal::Activity, bool, bool)> = Vec::new();
        for (target, panes) in &mut self.panes {
            let visible = (active_target.as_ref() == Some(target))
                .then(|| panes.tab())
                .flatten()
                .and_then(|tab| tab.maximized.or(tab.focused));
            for session in &mut panes.sessions {
                if session.provider == Some(Provider::Codex) && !session.offline {
                    if let Some(thread) = session.term.read(cx).codex_thread {
                        if session.codex_thread != Some(thread) {
                            session.codex_thread = Some(thread);
                            if let Some(chat) = &mut session.chat {
                                chat.log.set_codex_thread(thread);
                            }
                            self.terminal_layout_dirty = true;
                            cx.notify();
                        }
                    }
                }
                if let Some(provider) = session.provider {
                    let before = session.agent_activity.state();
                    session.term.read(cx).update_agent_activity(provider, &mut session.agent_activity);
                    if visible == Some(session.id) || self.relay.is_watched(&session.uuid) || self.peek.as_deref() == Some(session.uuid.as_str()) {
                        session.agent_activity.mark_seen();
                    }
                    self.terminal_layout_dirty |= before != session.agent_activity.state();
                }
                let activity = session.activity(cx);
                let before = self.activity.iter().find(|(id, _)| *id == session.id).map(|(_, a)| *a);
                if session.provider.is_some() && before.is_some_and(|b| b != activity) {
                    news.push((session.uuid.clone(), activity, session.agent_activity.self_started(), visible == Some(session.id)));
                }
                now.push((session.id, activity));
            }
        }
        // In the same check as the states: a lead never sees a role at its
        // limit as done.
        let moved = self.check_limits(cx);
        news.retain(|(uuid, ..)| !moved.contains(uuid));
        if self.terminal_layout_dirty {
            self.save_terminals();
        }
        now.sort_by_key(|(id, _)| *id);
        self.poll_chats(cx);
        self.poll_checkpoints(&news, cx);
        for (uuid, activity, self_started, looking) in news {
            self.record_child_news(&uuid, activity);
            if !looking {
                self.alert(&uuid, activity, self_started, cx);
            }
            self.relay_notify(&uuid, activity, self_started, cx);
        }
        self.pump_relay(cx);
        self.pump_notes(cx);
        self.pump_deliveries(cx);
        self.update_badge(cx);
        if now != self.activity {
            self.activity = now;
            cx.notify();
        }
    }

    pub fn save(&self) {
        self.state.save();
    }

    pub fn next_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    pub fn set_mode(&mut self, mode: AppMode, window: &mut Window, cx: &mut Context<Self>) {
        let mode = self.available_mode(mode);
        self.mode = mode;
        self.view = MainView::Terminals;
        if mode == AppMode::Git {
            self.refresh_active_git(cx);
            self.reload_git_view(cx);
            window.focus(&self.focus, cx);
        } else if mode == AppMode::Dashboard {
            self.load_dashboard(false, cx);
            window.focus(&self.focus, cx);
        } else if mode == AppMode::Projects {
            self.load_projects(false, cx);
            window.focus(&self.focus, cx);
        } else if mode == AppMode::Files {
            window.focus(&self.focus, cx);
        } else {
            self.focus_active(window, cx);
        }
        cx.notify();
    }

    pub fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.state.sidebar_collapsed ^= true;
        self.save();
        cx.notify();
    }

    pub fn toggle_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.skill_panel.reset();
        self.terminal_preset_form = None;
        self.role_form = None;
        self.stop_recording(cx);
        self.shortcut_note = None;
        self.layout_feedback = None;
        self.layout_workspace_id = None;
        self.view = if self.view == MainView::Settings { MainView::Terminals } else { MainView::Settings };
        self.focus_active(window, cx);
        cx.notify();
    }

    /// Re-read the branch of every target (cheap: reads `.git/HEAD`).
    pub fn refresh_branches(&mut self) {
        self.branches.clear();
        for ws in &self.state.workspaces {
            let default = Target { workspace: ws.id.clone(), worktree: None };
            if let Some(b) = read_branch(&ws.path) {
                self.branches.insert(default, b);
            }
            for wt in &ws.worktrees {
                let t = Target { workspace: ws.id.clone(), worktree: Some(wt.id.clone()) };
                if let Some(b) = read_branch(&wt.path) {
                    self.branches.insert(t, b);
                }
            }
        }
    }

    pub fn select_target(&mut self, target: &Target, window: &mut Window, cx: &mut Context<Self>) {
        let changed_workspace = self.state.active_workspace.as_deref() != Some(target.workspace.as_str());
        self.state.select(target);
        self.mode = self.available_mode(self.mode);
        self.layout_feedback = None;
        self.layout_workspace_id = None;
        self.view = MainView::Terminals;
        self.save();
        if changed_workspace {
            self.sync_worktrees(&target.workspace, cx);
        }
        self.refresh_git(target, cx);
        if self.mode == AppMode::Git {
            self.reload_git_view(cx);
        } else if self.mode == AppMode::Dashboard {
            self.load_dashboard(false, cx);
        } else if self.mode == AppMode::Projects {
            self.load_projects(false, cx);
        }
        self.focus_active(window, cx);
        cx.notify();
    }

    pub fn toggle_collapsed(&mut self, workspace: &str, cx: &mut Context<Self>) {
        if let Some(ws) = self.state.workspace_mut(workspace) {
            ws.collapsed ^= true;
        }
        self.save();
        cx.notify();
    }

    /// Pick up worktrees created outside the app (and forget removed ones).
    pub fn sync_worktrees(&mut self, workspace: &str, cx: &mut Context<Self>) {
        let Some(path) = self.state.workspace(workspace).map(|w| w.path.clone()) else { return };
        let id = workspace.to_string();
        let list = cx.background_executor().spawn(async move {
            git::list_worktrees(&path).map(|mut list| {
                list.extend(git::leftover_worktrees(&path, &list));
                list
            })
        });
        cx.spawn(async move |this, cx| {
            let Ok(entries) = list.await else { return };
            let _ = this.update(cx, |this, cx| {
                if this.state.sync_worktrees(&id, &entries) {
                    this.save();
                }
                this.refresh_branches();
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn open_folder_dialog(&mut self, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Open workspace".into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = paths.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            let _ = this.update(cx, |this, cx| {
                match this.state.add_workspace(&path) {
                    Ok(id) => {
                        this.notice = None;
                        this.view = MainView::Terminals;
                        this.save();
                        this.sync_worktrees(&id, cx);
                    }
                    Err(err) => this.notice = Some(err),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn remove_workspace(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        // Removing from this profile keeps terminals while another profile uses it.
        let image = self.state.workspace(id).and_then(|w| w.image.clone());
        if self.state.remove_workspace(id) {
            self.forget_intelligence(id);
            self.stop_terminals(|target| target.workspace == id, cx);
            if let Some(image) = image {
                crate::workspace_image::discard(&image);
            }
        }
        self.save();
        self.refresh_branches();
        self.focus_active(window, cx);
        cx.notify();
    }

    pub fn add_profile_dialog(&mut self, provider: Provider, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(format!("Use as {} folder", provider.label()).into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = paths.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            let _ = this.update(cx, |this, cx| {
                this.notice = this.state.add_profile(provider, &path).err();
                this.save();
                this.refresh_usage(crate::usage_cache::Refresh::Due, cx);
                cx.notify();
            });
        })
        .detach();
    }

}

impl Render for Superior {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !cx.has_active_drag() {
            self.drop_hint = None;
        }
        self.mode = self.available_mode(self.mode);
        div()
            .id("superior")
            .size_full()
            .flex()
            .flex_col()
            .bg(theme::app_fill())
            .text_color(theme::fg())
            .text_sm()
            .track_focus(&self.focus)
            .key_context("Superior")
            .on_action(cx.listener(|this, _: &NewTerminal, window, cx| this.open_launcher(window, cx)))
            .on_action(cx.listener(|this, _: &ToggleSidebar, _, cx| this.toggle_sidebar(cx)))
            .on_action(cx.listener(|this, _: &CloseTerminal, window, cx| this.close_focused(window, cx)))
            .on_action(cx.listener(|this, _: &OpenSettings, window, cx| this.toggle_settings(window, cx)))
            .on_action(cx.listener(|this, _: &Quit, window, cx| {
                if this.confirm_file_editor_exit(window, cx) {
                    cx.quit();
                }
            }))
            .on_action(cx.listener(|this, _: &IncreaseFont, _, cx| this.change_font_size(1.0, cx)))
            .on_action(cx.listener(|this, _: &DecreaseFont, _, cx| this.change_font_size(-1.0, cx)))
            .on_action(cx.listener(|this, _: &NextPane, window, cx| this.cycle_pane(1, window, cx)))
            .on_action(cx.listener(|this, _: &PrevPane, window, cx| this.cycle_pane(-1, window, cx)))
            .on_action(cx.listener(|this, _: &NewTab, window, cx| this.new_tab(window, cx)))
            .on_action(cx.listener(|this, _: &CloseTab, window, cx| this.close_active_tab(window, cx)))
            .on_action(cx.listener(|this, _: &NextTab, window, cx| this.cycle_tab(1, window, cx)))
            .on_action(cx.listener(|this, _: &PrevTab, window, cx| this.cycle_tab(-1, window, cx)))
            .on_action(cx.listener(|this, a: &RunCommand, window, cx| this.run_command(a.0, window, cx)))
            // Shift, Shift: find a file. Any other key in between cancels it.
            // Capture: seen before a terminal or field takes the key.
            .capture_key_down(cx.listener(|this, _: &gpui::KeyDownEvent, _, _| this.double_shift.key()))
            .on_modifiers_changed(cx.listener(|this, e: &gpui::ModifiersChangedEvent, window, cx| {
                let m = e.modifiers;
                let others = m.control || m.alt || m.platform || m.function;
                if this.double_shift.modifiers(m.shift, others, std::time::Instant::now()) {
                    this.toggle_file_finder(window, cx);
                }
            }))
            .on_action(cx.listener(|this, a: &SelectTab, window, cx| {
                if let Some(target) = this.state.active_target() {
                    this.select_tab(&target, a.0, window, cx);
                }
            }))
            .relative()
            .child(self.render_topbar(cx))
            .child(if self.view == MainView::Settings {
                div().flex().flex_1().min_h_0().child(self.render_settings(window, cx)).into_any_element()
            } else {
                self.render_workspace_panel(window, cx)
            })
            .when(self.view != MainView::Settings, |el| el.child(self.render_footer(window, cx)))
            .children(self.render_launcher(cx))
            .children(self.render_palette(cx))
            .children(self.render_file_finder(cx))
            .children(self.render_worktree_dialog(cx))
            .children(self.render_docker_dialog(cx))
            .children(self.render_peek(cx))
            .children(self.render_branch_picker(cx))
            .children(self.render_profile_menu(cx))
            .children(self.render_add_project(cx))
            .children(self.render_terminal_preset_form(window, cx))
            .children(self.render_role_form(window, cx))
            .children(self.render_sidebar_menu(window, cx))
            .children(self.render_file_overlays(cx))
            .children(self.render_tab_menu(cx))
            .children(self.render_pane_menu(cx))
            .children(self.render_handoff_dialog(cx))
            .children(self.render_footer_menu(cx))
            .children(self.render_onboarding(cx))
            .children(self.render_changelog(cx))
    }
}
