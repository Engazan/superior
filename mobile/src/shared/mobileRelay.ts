import type { ChatAction, ChatProvider } from './native-chat'

/** Mobile DTOs intentionally omit credentials, preset commands and account paths. */
export interface MobileProfile {
  id: string
  name: string
  color?: string
}
export interface MobileProject {
  path: string
  profileId: string
  name: string
  color?: string
  kind: 'local' | 'remote'
  /** Superior for macOS: the workspace id and whether a forge is linked. */
  workspaceId?: string
  linked?: boolean
}
export interface MobileWorkspace {
  id: string
  folderPath: string
  name: string
  branch?: string
  worktree: boolean
  setup?: 'pending' | 'running' | 'ready' | 'failed'
}
export type AgentState = 'working' | 'waiting' | 'done' | 'idle'

export function isAgentState(value: unknown): value is AgentState {
  return value === 'working' || value === 'waiting' || value === 'done' || value === 'idle'
}

export interface MobileSession {
  id: string
  workspaceId: string
  tabId?: string
  label: string
  nickname?: string
  cols: number
  rows: number
  createdAt: number
  status: string
  agentState: AgentState | 'unknown'
}
export interface MobilePreset {
  id: string
  name: string
  color?: string
}
export interface MobileTab {
  id: string
  workspaceId: string
  name: string
}
export interface MobileUsage {
  id: string
  name: string
  provider: 'claude' | 'codex'
  status:
    | 'ready'
    | 'notSignedIn'
    | 'expired'
    | 'unavailable'
    | 'rateLimited'
    | 'noData'
  plan: string | null
  windows: {
    id: string
    label: string
    usedPercent: number
    resetsAt: number | null
  }[]
  updatedAt: number
  resetCredits?: { availableCount: number } | null
}
/** One rendered turn of a Claude transcript; tool calls carry a one-line summary. */
export interface MobileChatMessage {
  id: string
  role: 'user' | 'assistant' | 'tool'
  text: string
  tool?: string
  at: number
}
export interface MobileTranscript {
  /** False when the session has no Claude transcript (plain shell, Codex, older CLI). */
  available: boolean
  /** Changes when Claude starts a new transcript (e.g. after /clear); clients reset then. */
  transcriptId: string | null
  messages: MobileChatMessage[]
  /** Byte cursor to pass back as `offset` for the next page. */
  offset: number
  /** True when more is already on disk past `offset`. */
  more: boolean
}
export interface MobileCatalog {
  profiles: MobileProfile[]
  projects: MobileProject[]
  workspaces: MobileWorkspace[]
  sessions: MobileSession[]
  presets: MobilePreset[]
  tabs: MobileTab[]
}
export type CatalogRow = {
  [K in keyof MobileCatalog]: { kind: K; value: MobileCatalog[K][number] }
}[keyof MobileCatalog]
export interface MobileCapabilities {
  protocol: 2
  desktopVersion: string
  hostName: string
  actions: string[]
  chatProviders?: ChatProvider[]
  chatAccounts?: { id: string; provider: ChatProvider; name: string }[]
}
export interface MobileOperation {
  requestId: string
  state: 'running' | 'done' | 'failed' | 'uncertain'
  startedAt: number
  result?: { sessionId?: string; chatId?: string }
  code?: string
}
export type MobileMutation =
  | { type: 'chat.action'; action: ChatAction }
  | { type: 'profiles.create'; name: string }
  | { type: 'profiles.rename'; id: string; name: string }
  | { type: 'profiles.color'; id: string; color: string | null }
  | { type: 'profiles.remove'; id: string; confirmed: true; force?: boolean }
  | { type: 'projects.add'; profileId: string; path: string }
  | {
      type: 'projects.update'
      path: string
      name?: string
      color?: string | null
    }
  | { type: 'projects.remove'; path: string; confirmed: true; force?: boolean }
  | { type: 'workspaces.create'; path: string; name: string }
  | { type: 'workspaces.rename'; id: string; name: string }
  | { type: 'workspaces.remove'; id: string; confirmed: true; force?: boolean }
  | {
      type: 'worktrees.create'
      path: string
      name: string
      branch: string
      createBranch: boolean
    }
  | {
      type: 'terminals.create'
      workspaceId: string
      presetId: string
      tabId?: string
    }
  | { type: 'terminals.kill'; sessionId: string; confirmed: true }
  | {
      type: 'issues.implement'
      workspaceId: string
      projectId: string
      issueId: number
      roleId: string
      profileId?: string
      worktree?: boolean
    }
  | { type: 'plans.issues.add'; workspaceId: string; projectId: string; issueId: number; title: string; url: string }
  | { type: 'plans.issues.remove'; workspaceId: string; projectId: string; issueId: number }
  | { type: 'plans.issues.move'; workspaceId: string; projectId: string; issueId: number; onto: number }

export const emptyMobileCatalog = (): MobileCatalog => ({
  profiles: [],
  projects: [],
  workspaces: [],
  sessions: [],
  presets: [],
  tabs: [],
})
