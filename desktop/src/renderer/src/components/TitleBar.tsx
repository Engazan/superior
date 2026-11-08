import { WORKSPACE_MODES, type WorkspaceMode } from '../codeWorkspace'
import { WindowControls } from './WindowControls'
import { SidebarToggle } from './SidebarToggle'
import { ProfileSwitcher } from './ProfileSwitcher'
import { BranchSwitcher } from './BranchSwitcher'
import { BranchIcon, BroadcastIcon, PromptIcon } from './ui'
import { useI18n } from '../i18n'
import { useShortcutTitle } from '../shortcuts'
import { barTint } from '../tint'
import type { GitStatus, Profile } from '../types'

const isMac = window.api.platform === 'darwin'

/** Every titlebar icon button shares one 32px height, width, radius and focus ring. */
const TB_BTN =
  'app-no-drag grid h-7 w-8 shrink-0 place-items-center rounded-md p-0 transition hover:bg-hover hover:text-fg focus-visible:outline-hidden focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-accent disabled:cursor-default disabled:opacity-40 disabled:hover:bg-transparent'

interface Props {
  workspaceMode: WorkspaceMode
  /** Modes left on in settings; the switcher hides when only the CLI remains. */
  workspaceModes?: readonly WorkspaceMode[]
  onWorkspaceModeChange: (mode: WorkspaceMode) => void
  workspaceModeEnabled: boolean
  /** Show the sidebar toggle (hidden in settings, where there is no sidebar). */
  showToggle: boolean
  gitStatus: GitStatus | null
  gitLoading: boolean
  onToggle: () => void
  onInitGit: () => void
  /** Active workspace's effective repo dir, for the branch switcher. */
  gitDir: string | null
  /** True when the current branch may be switched (a repo, not a worktree workspace). */
  branchSwitchable: boolean
  /** Re-read git status right after a successful branch switch. */
  onBranchSwitched: () => void
  /** Open the quick-launch preset picker (also reachable via its shortcut). */
  onOpenLauncher: () => void
  /** False when no workspace is active — launching can't work, so the button
      is disabled with an explanatory tooltip instead of opening a dead picker. */
  launcherEnabled: boolean
  /** Open the saved-prompt picker for the focused terminal. */
  onOpenPromptPicker: () => void
  promptPickerEnabled: boolean
  /** Toggle typing into all terminal cells in the active workspace. */
  onToggleBroadcast: () => void
  broadcastEnabled: boolean
  broadcastActive: boolean
  /** Toggle the right-hand panel. Its button is pinned to the very right edge. */
  onToggleRight: () => void
  /** Current open state of the right panel, for aria-expanded. */
  rightOpen: boolean
  /** Current collapsed state of the left sidebar, for aria-expanded. */
  sidebarCollapsed: boolean
  /** Profiles for the right-hand switcher (each owns its own folders). */
  profiles: Profile[]
  activeProfileId: string | null
  /** Select a profile from the title-bar dropdown. */
  onSelectProfile: (id: string) => void
  /** Open the "Manage profiles" modal. */
  onManageProfiles: () => void
  /** Hex tint of the active profile; tints the strip when set. */
  tintColor?: string | null
}

/** Tiny 12px glyphs that make the mode switcher scannable at a glance. */
function ModeGlyph({ mode }: { mode: WorkspaceMode }): React.JSX.Element {
  const common = {
    className: 'block h-3 w-3 shrink-0',
    viewBox: '0 0 16 16',
    fill: 'none',
    stroke: 'currentColor',
    strokeWidth: 1.6,
    strokeLinecap: 'round' as const,
    strokeLinejoin: 'round' as const,
    'aria-hidden': true
  }
  if (mode === 'terminals') return <svg {...common}><path d="m3 4.5 3.5 3.5L3 11.5M8.5 12H13" /></svg>
  if (mode === 'code') return <svg {...common}><path d="M5.5 4 2 8l3.5 4M10.5 4 14 8l-3.5 4" /></svg>
  if (mode === 'chat') return <svg {...common}><path d="M2.5 4.5a2 2 0 0 1 2-2h7a2 2 0 0 1 2 2v4.5a2 2 0 0 1-2 2H7l-3 2.5v-2.5h0a2 2 0 0 1-1.5-2Z" /></svg>
  return <svg {...common}><circle cx="8" cy="8" r="5.5" /><path d="M2.5 8h11M8 2.5c1.6 1.6 2.3 3.5 2.3 5.5S9.6 11.9 8 13.5C6.4 11.9 5.7 10 5.7 8S6.4 4.1 8 2.5Z" /></svg>
}

/**
 * Full-width draggable window strip across the top. The sidebar toggle lives
 * here (next to the native traffic lights on macOS / custom controls elsewhere)
 * so it stays put when the sidebar collapses to a rail. Settings now lives at the
 * bottom of the sidebar; the right edge holds the panel toggles + window controls.
 */
export function TitleBar({
  workspaceMode,
  workspaceModes = WORKSPACE_MODES,
  onWorkspaceModeChange,
  workspaceModeEnabled,
  showToggle,
  gitStatus,
  gitLoading,
  onToggle,
  onInitGit,
  gitDir,
  branchSwitchable,
  onBranchSwitched,
  onOpenLauncher,
  launcherEnabled,
  onOpenPromptPicker,
  promptPickerEnabled,
  onToggleBroadcast,
  broadcastEnabled,
  broadcastActive,
  onToggleRight,
  rightOpen,
  sidebarCollapsed,
  profiles,
  activeProfileId,
  onSelectProfile,
  onManageProfiles,
  tintColor
}: Props): React.JSX.Element {
  const { t } = useI18n()
  const shortcutTitle = useShortcutTitle()
  const showGit = showToggle && (gitLoading || gitStatus !== null)
  // Tint only on the main view; settings has no active profile chrome.
  const profileTint = showToggle ? barTint(tintColor) : undefined
  // The window chrome already has its own rounded outline. Keep only the
  // profile-colored fill here; barTint's underline is for terminal topbars and
  // looked like a stray rule across the bottom of the titlebar.
  const tint = profileTint ? { backgroundColor: profileTint.backgroundColor } : undefined
  const onMaximize = isMac ? undefined : () => window.api.windowToggleMaximize()
  return (
    <header
      className="superior-titlebar app-drag relative z-40 flex h-11 shrink-0 items-center bg-bar transition-colors duration-200"
      style={tint}
    >
      {/* LEFT — sidebar toggle + git status. */}
      <div
        className={`flex h-full min-w-0 flex-1 items-center ${isMac ? 'pl-[84px]' : 'pl-1'}`}
        onDoubleClick={onMaximize}
      >
        {showToggle && (
          <div className="app-no-drag flex h-full min-w-0 items-center pr-1">
            <SidebarToggle onClick={onToggle} expanded={!sidebarCollapsed} />
            {showGit && (
              <>
                <span className="mx-1.5 h-4 w-px shrink-0 bg-edge" aria-hidden />
                {gitLoading && !gitStatus ? (
                  <span role="status" className="flex h-full items-center px-1 text-xs text-fgmuted">
                    {t('titlebar.gitLoading')}
                  </span>
                ) : gitStatus?.isRepository ? (
                  <div className="flex h-full min-w-0 max-w-80 items-center gap-1.5 text-xs font-medium text-fgdim">
                    {branchSwitchable && gitDir ? (
                      <BranchSwitcher
                        gitDir={gitDir}
                        currentBranch={gitStatus.branch ?? 'HEAD'}
                        onSwitched={onBranchSwitched}
                      />
                    ) : (
                      <span className="font-mono-ui flex h-7 min-w-0 items-center gap-1.5 rounded-md border border-edge bg-panel px-2">
                        <BranchIcon className="block h-3.5 w-3.5 shrink-0" />
                        <span className="truncate" title={gitStatus.branch ?? 'HEAD'}>
                          {gitStatus.branch ?? 'HEAD'}
                        </span>
                      </span>
                    )}
                    {!!gitStatus.additions && (
                      <span className="font-mono-ui shrink-0 text-status">+{gitStatus.additions}</span>
                    )}
                    {!!gitStatus.deletions && (
                      <span className="font-mono-ui shrink-0 text-danger">−{gitStatus.deletions}</span>
                    )}
                  </div>
                ) : (
                  <button
                    type="button"
                    onClick={onInitGit}
                    disabled={gitLoading || !!gitStatus?.error}
                    title={gitStatus?.error ?? t('titlebar.initGitTitle')}
                    className="flex h-7 items-center gap-1.5 rounded-md border border-dashed border-edge px-2.5 text-xs font-medium text-fgdim transition hover:bg-hover hover:text-fg focus-visible:outline-hidden focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-accent disabled:cursor-default disabled:opacity-50 disabled:hover:bg-transparent"
                  >
                    <BranchIcon className="block h-3.5 w-3.5 shrink-0" />
                    <span>
                      {gitStatus?.error ? t('titlebar.gitUnavailable') : t('titlebar.initGit')}
                    </span>
                  </button>
                )}
              </>
            )}
          </div>
        )}
      </div>

      {/* CENTER — pin the workspace mode switcher to the title bar's actual midpoint,
          independently of the widths of the controls on either side. */}
      <div
        className="absolute left-1/2 top-0 flex h-full -translate-x-1/2 items-center justify-center max-[1100px]:static max-[1100px]:max-w-64 max-[1100px]:translate-x-0"
        onDoubleClick={onMaximize}
      >
        {showToggle && workspaceModes.length > 1 && (
          <div role="group" aria-label={t('code.switchMode')} title={shortcutTitle(t('code.switchMode'), 'toggleWorkspaceMode')}
            className="superior-mode-switch app-no-drag mx-2 flex shrink-0 gap-0.5 rounded-[9px] bg-hover/70 p-[3px]">
            {workspaceModes.map((mode) => (
              <button key={mode} type="button" aria-pressed={workspaceMode === mode} disabled={!workspaceModeEnabled}
                onClick={() => onWorkspaceModeChange(mode)}
                className={`flex h-[24px] items-center gap-1.5 rounded-md px-2.5 text-xs font-medium transition focus-visible:outline-hidden focus-visible:ring-2 focus-visible:ring-accent disabled:opacity-40 ${workspaceMode === mode ? 'text-fg' : 'text-fgmuted hover:text-fg'}`}>
                <ModeGlyph mode={mode} />
                {mode === 'terminals' ? 'CLI' : mode === 'code' ? 'Code' : mode === 'chat' ? 'Chat' : 'Browser'}
              </button>
            ))}
          </div>
        )}
      </div>

      {/* RIGHT — terminal tools + quick-launch + profile switcher + right-panel toggle + window controls. */}
      <div className="flex h-full shrink-0 items-center justify-end" onDoubleClick={onMaximize}>
        {showToggle && (
          <>
            <button
              type="button"
              onClick={onOpenPromptPicker}
              disabled={!promptPickerEnabled}
              title={t('prompts.insert')}
              aria-label={t('prompts.insert')}
              className={`${TB_BTN} text-fgdim`}
            >
              <PromptIcon size={15} />
            </button>
            <button
              type="button"
              onClick={onToggleBroadcast}
              disabled={!broadcastEnabled}
              aria-pressed={broadcastActive}
              title={t('broadcast.toggle')}
              aria-label={t('broadcast.toggle')}
              className={`${TB_BTN} ${
                broadcastActive ? 'bg-warnBg text-warn' : 'text-fgdim'
              }`}
            >
              <BroadcastIcon size={15} />
            </button>
          </>
        )}

        {/* Visible entry point for the quick-launch picker, so the feature is
            discoverable without knowing its shortcut. */}
        {showToggle && (
          <button
            type="button"
            onClick={onOpenLauncher}
            disabled={!launcherEnabled}
            title={
              launcherEnabled
                ? shortcutTitle(t('terminal.addTerminal'), 'openLauncher')
                : t('terminal.noWorkspace')
            }
            aria-label={t('terminal.addTerminal')}
            className={`${TB_BTN} text-fgdim`}
          >
            <svg
              className="block h-[16px] w-[16px]"
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              strokeWidth="1.7"
              strokeLinecap="round"
              strokeLinejoin="round"
              aria-hidden
            >
              <rect x="3" y="4" width="18" height="16" rx="2" />
              <path d="m7 9 3 3-3 3M12 15h5" />
            </svg>
          </button>
        )}

        {showToggle && (
          <div className="app-no-drag mx-2 min-w-0 max-[1100px]:max-w-64">
            <ProfileSwitcher
              profiles={profiles}
              activeProfileId={activeProfileId}
              onSelect={onSelectProfile}
              onManage={onManageProfiles}
            />
          </div>
        )}

        {showToggle && (
          <button
            type="button"
            onClick={onToggleRight}
            aria-expanded={rightOpen}
            title={shortcutTitle(t('common.toggleRightSidebar'), 'toggleRightPanel')}
            aria-label={t('common.toggleRightSidebar')}
            className={`group ${TB_BTN} text-fgdim`}
          >
            <svg
              className="block h-[15px] w-[15px] transition-transform duration-150 group-active:scale-90"
              viewBox="0 0 15 15"
              fill="none"
              aria-hidden
            >
              <rect x="1.5" y="2.5" width="12" height="10" rx="1.5" stroke="currentColor" />
              <line x1="9.5" y1="2.5" x2="9.5" y2="12.5" stroke="currentColor" />
            </svg>
          </button>
        )}

        {!isMac && <WindowControls />}
      </div>
    </header>
  )
}
