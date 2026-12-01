import { BrowserWindow } from 'electron'
import { IPC } from '@shared/types'
import { orchestrationTools } from '@shared/orchestration'
import { runGit } from './git-runner'
import { randomUUID } from 'crypto'
import { chatItem, type ChatAction, type NativeChat, type ChatApproval, type ChatAgent } from '@shared/native-chat'
import { readJsonFile, userDataFile, writeJsonFile } from '../lib/jsonStore'
import { addWorktreeWorkspace, listWorkspaces } from './workspace.service'
import { ensureSetupReady } from './worktree-setup.service'
import { CodexRpc, type RpcRecord } from './codex-rpc'

interface RoomTurn {
  agentId: string
  turnId: string
  originalMessage?: string
}
interface StoredChat extends NativeChat {
  roomId?: string
  agentModel?: string
  room?: { agents: ChatAgent[]; turns: RoomTurn[]; activeAgentId: string }
}

let chats: StoredChat[] | undefined
const pendingRoomMessages = new Map<string, { originalMessage?: string }>()
const clients = new Map<string, CodexRpc>()
const starting = new Map<string, Promise<CodexRpc>>()
const requests = new Map<string, { wireId: string | number; method: string }>()
const locks = new Set<string>()
function all(): StoredChat[] {
  if (!chats) chats = readJsonFile<StoredChat[]>(userDataFile('native-chats.json'), [], value => Array.isArray(value) ? value.filter(v =>
    v && typeof v.id === 'string' && typeof v.workspaceId === 'string' && typeof v.cwd === 'string' && Array.isArray(v.items))
    .map(v => ({ ...v, approvals: [], status: ['working', 'waiting'].includes(v.status) ? 'interrupted' : v.status })) : null)
  return chats
}
function persist(): void {
  writeJsonFile(userDataFile('native-chats.json'), all().map(c => ({ ...c, approvals: [] })), 'chats')
}
function get(id: string): StoredChat {
  const chat = all().find(c => c.id === id)
  if (!chat) throw new Error('Chat no longer exists.')
  return chat
}
function workspace(id: string) {
  const state = listWorkspaces()
  const ws = state.workspaces.find(w => w.id === id)
  if (!ws || state.folders.find(f => f.path === ws.folderPath)?.remote) throw new Error('Native chat requires an existing local workspace.')
  return ws
}
function roomRoot(chat: StoredChat): StoredChat {
  return chat.roomId ? get(chat.roomId) : chat
}
function activeSession(chat: StoredChat): StoredChat {
  return chat.room ? get(chat.room.activeAgentId) : chat
}
function running(chat: StoredChat): boolean {
  return locks.has(chat.id) || chat.status === 'working' || chat.status === 'waiting'
}
function rememberRoomTurn(chat: StoredChat, turnId: string): void {
  const room = roomRoot(chat).room
  if (!room || !turnId || room.turns.some(t => t.agentId === chat.id && t.turnId === turnId)) return
  room.turns.push({ agentId: chat.id, turnId, originalMessage: pendingRoomMessages.get(chat.id)?.originalMessage })
  if (room.turns.length > 1000) room.turns.splice(0, room.turns.length - 1000)
}
function roomItems(root: StoredChat): NativeChat['items'] {
  const items = new Map<string, NativeChat['items']>()
  for (const agent of root.room!.agents) {
    for (const item of get(agent.id).items) {
      const key = `${agent.id}:${item.turnId}`
      const turn = items.get(key)
      if (turn) turn.push(item)
      else items.set(key, [item])
    }
  }
  return root.room!.turns.flatMap(turn => (items.get(`${turn.agentId}:${turn.turnId}`) ?? []).map(item => ({
    ...item, id: `${turn.agentId}:${item.id}`, agentId: turn.agentId,
    text: item.kind === 'user' ? turn.originalMessage ?? item.text : item.text,
  }))).slice(-1000)
}
function roomContext(root: StoredChat, target: StoredChat): string {
  const messages = roomItems(root).filter(item => item.complete && (item.kind === 'user' || item.kind === 'assistant'))
  const lastOwnMessage = messages.map(item => item.agentId).lastIndexOf(target.id)
  const missed = messages.slice(lastOwnMessage + 1)
  if (!missed.length) return ''
  return JSON.stringify(missed.slice(-8).map(item => ({
    role: item.kind,
    agent: root.room!.agents.find(a => a.id === item.agentId)?.name,
    text: item.text.slice(0, 1200),
  })))
}
function roomSnapshot(chat: StoredChat, includeItems = true): NativeChat {
  const { room, roomId: _roomId, agentModel: _agentModel, ...detail } = chat
  if (!room) return detail
  const active = activeSession(chat)
  return {
    ...detail,
    agents: room.agents.map(agent => {
      const session = get(agent.id)
      return { ...agent, model: session.model ?? agent.model, plan: session.plan }
    }),
    activeAgentId: active.id, threadId: active.threadId, turnId: active.turnId,
    model: active.model ?? active.agentModel, plan: active.plan,
    status: pendingRoomMessages.has(active.id) && active.status !== 'waiting' ? 'working' : active.status,
    approvals: active.approvals, error: active.error,
    items: includeItems ? roomItems(chat) : [],
  }
}
export function listNativeChats(workspaceId: string): NativeChat[] {
  workspace(workspaceId)
  return all().filter(c => c.workspaceId === workspaceId && !c.roomId).map(c => ({ ...roomSnapshot(c, false), workers: workerSummaries(c.id) }))
}
function event(chat: StoredChat, message: RpcRecord, connection: CodexRpc): void {
  const method = String(message.method)
  const p = (message.params ?? {}) as RpcRecord
  if (p.threadId && p.threadId !== chat.threadId) return
  const room = roomRoot(chat).room
  if (room && room.activeAgentId !== chat.id) {
    if (method === 'turn/started' && p.turn && typeof (p.turn as RpcRecord).id === 'string') {
      void connection.request('turn/interrupt', { threadId: chat.threadId, turnId: (p.turn as RpcRecord).id })
        .catch(() => connection.close())
    } else if (message.id !== undefined) {
      connection.write({ id: message.id, error: { code: -32600, message: 'This agent is inactive in the shared chat.' } })
    }
    return
  }
  if (message.id !== undefined) {
    if (method === 'item/tool/call' && (chat.coordinator || chat.parentId)) {
      void workerTool(chat, p).then(result => {
        try { connection.write({ id: message.id, result: { success: true, contentItems: [{ type: 'inputText', text: JSON.stringify(result) }] } }) } catch { /* disconnected */ }
      }, error => {
        try { connection.write({ id: message.id, result: { success: false, contentItems: [{ type: 'inputText', text: String(error) }] } }) } catch { /* disconnected */ }
      })
      return
    }
    if (!['item/commandExecution/requestApproval', 'item/fileChange/requestApproval', 'item/tool/requestUserInput'].includes(method)) {
      connection.write({ id: message.id, error: { code: -32601, message: 'This request is not supported by Superior.' } }); return
    }
    const id = randomUUID()
    requests.set(`${chat.id}:${id}`, { wireId: message.id as string | number, method })
    const item = chat.items.find(i => i.id === p.itemId)
    const questions = Array.isArray(p.questions) ? (p.questions as RpcRecord[]).map(q => ({ id: String(q.id), question: String(q.question), secret: q.isSecret === true,
      options: Array.isArray(q.options) ? (q.options as RpcRecord[]).map(o => String(o.label)) : [] })) : undefined
    const approval: ChatApproval = { id, kind: method.includes('UserInput') ? 'question' : method.includes('fileChange') ? 'files' : 'command',
      title: String(p.reason || p.command || method), detail: item?.text || String(p.command || p.reason || p.grantRoot || ''), questions }
    chat.approvals.push(approval); chat.status = 'waiting'; return
  }
  if (method === 'item/started' || method === 'item/completed') {
    const raw = p.item as RpcRecord | undefined
    if (!raw || typeof raw.id !== 'string') return
    const item = chatItem(raw, String(p.turnId ?? ''), method === 'item/completed')
    rememberRoomTurn(chat, item.turnId)
    const index = chat.items.findIndex(i => i.id === item.id)
    if (index < 0) chat.items.push(item); else chat.items[index] = item
    if (chat.items.length > 1000) chat.items.splice(0, chat.items.length - 1000)
  } else if (method === 'item/agentMessage/delta' || method === 'item/commandExecution/outputDelta' || method === 'item/plan/delta') {
    const item = chat.items.find(i => i.id === p.itemId)
    if (item) item.text = (item.text + String(p.delta ?? '')).slice(0, 500_000)
  } else if (method === 'turn/started') {
    chat.turnId = String((p.turn as RpcRecord).id); chat.status = 'working'
    rememberRoomTurn(chat, chat.turnId)
  } else if (method === 'turn/completed') {
    const turn = p.turn as RpcRecord
    chat.status = turn.status === 'completed' ? 'idle' : turn.status === 'interrupted' ? 'interrupted' : 'error'
    chat.error = turn.error ? String((turn.error as RpcRecord).message ?? 'Turn failed.') : undefined
    chat.turnId = undefined; chat.approvals = []
    for (const key of requests.keys()) if (key.startsWith(`${chat.id}:`)) requests.delete(key)
    persist()
  } else if (method === 'serverRequest/resolved') {
    for (const [key, request] of requests) if (key.startsWith(`${chat.id}:`) && request.wireId === p.requestId) {
      chat.approvals = chat.approvals.filter(a => `${chat.id}:${a.id}` !== key); requests.delete(key)
    }
    if (!chat.approvals.length && chat.status === 'waiting') chat.status = 'working'
  }
}
async function connect(chat: StoredChat): Promise<CodexRpc> {
  const existing = clients.get(chat.id)
  if (starting.has(chat.id)) return starting.get(chat.id)!
  if (existing) return existing
  if (new Set([...clients.keys(), ...starting.keys()]).size >= 8) {
    const idle = all().find(c => clients.has(c.id) && !running(c) && !starting.has(c.id))
    if (idle) {
      const client = clients.get(idle.id)
      clients.delete(idle.id)
      client?.close()
    }
    else throw new Error('At most eight chats can run at the same time.')
  }
  const ws = workspace(chat.workspaceId)
  if ((ws.worktreePath ?? ws.folderPath) !== chat.cwd) throw new Error('Workspace path changed. Start a new chat.')
  const promise = (async () => {
    await ensureSetupReady(ws)
    if (chat.stopRequested) throw new Error('Chat stopped.')
    const rpc = new CodexRpc(chat.cwd, message => event(chat, message, rpc), error => {
      if (clients.get(chat.id) !== rpc) return
      clients.delete(chat.id); chat.status = 'interrupted'; chat.error = error.message; chat.approvals = []
      for (const key of requests.keys()) if (key.startsWith(`${chat.id}:`)) requests.delete(key)
      try { persist() } catch { /* Keep state in memory when disk is unavailable. */ }
    })
    clients.set(chat.id, rpc)
    try {
      await rpc.request('initialize', { clientInfo: { name: 'superior', title: 'Superior', version: '1' }, capabilities: { experimentalApi: true, requestAttestation: false } })
      rpc.write({ method: 'initialized' })
      const result = await rpc.request(chat.threadId ? 'thread/resume' : 'thread/start', {
        ...(chat.agentModel ? { model: chat.agentModel } : {}),
        ...(chat.threadId ? { threadId: chat.threadId } : (chat.coordinator || chat.parentId) ? { dynamicTools: orchestrationTools(chat.coordinator === true) } : {}),
        ...((chat.coordinator || chat.parentId) ? { developerInstructions: chat.coordinator
          ? 'You coordinate independent tasks using superior_worker_start, superior_workers and superior_message. Assign explicit ownership and bounded tasks. Wait for workers and inspect their final summaries before claiming completion. Report blockers. Each worker has an isolated worktree; uncommitted changes are not shared. Do not push. Do not merge work without inspecting results. Check your inbox between steps.'
          : 'You are an isolated worker. Do not create additional workers. Check superior_workers for inbox messages between steps. If blocked, send superior_message to parent. Do not push or merge. Finish with a concise summary of changed files, validation, local commit ids and remaining blockers.' } : {}), cwd: chat.cwd, sandbox: 'workspace-write', approvalPolicy: 'on-request', approvalsReviewer: 'user'
      })
      const thread = result.thread as RpcRecord
      chat.threadId = String(thread.id); chat.model = String(result.model)
      if (Array.isArray(thread.turns) && thread.turns.length) chat.items = (thread.turns as RpcRecord[]).flatMap(turn =>
        Array.isArray(turn.items) ? (turn.items as RpcRecord[]).map(item => chatItem(item, String(turn.id), turn.status !== 'inProgress')) : []).slice(-1000)
      chat.status = 'idle'; chat.error = undefined; persist()
      return rpc
    } catch (error) { rpc.close(); throw error }
  })()
  starting.set(chat.id, promise)
  try { return await promise } finally { starting.delete(chat.id) }
}
export async function nativeChatAction(action: ChatAction): Promise<NativeChat | null> {
  if (!action || typeof action !== 'object') throw new Error('Invalid chat action.')
  if (action.type === 'create') {
    const ws = workspace(action.workspaceId)
    if (all().length >= 200) throw new Error('Delete an old chat before creating more chats.')
    const chat: StoredChat = { id: randomUUID(), workspaceId: ws.id, cwd: ws.worktreePath ?? ws.folderPath,
      coordinator: action.coordinator === true, title: action.coordinator ? 'Coordinator' : 'Codex', plan: false, status: 'idle', items: [], approvals: [], createdAt: Date.now() }
    all().push(chat); persist(); return chat
  }
  if (typeof action.id !== 'string') throw new Error('Invalid chat id.')
  const root = get(action.id)
  if (root.roomId) throw new Error('Open the shared chat to use this agent.')
  if (action.type !== 'stop' && action.type !== 'delete') workspace(root.workspaceId)
  const active = activeSession(root)
  if (action.type === 'send') {
    if (typeof action.text !== 'string' || !action.text.trim() || action.text.length > 100_000 || typeof action.plan !== 'boolean') throw new Error('Invalid chat message.')
  }
  if (action.type === 'addAgent') {
    if (root.coordinator || root.parentId) throw new Error('Agents can only be added to regular chats.')
    if (running(active)) throw new Error('Wait for this turn or stop it first.')
    if (typeof action.name !== 'string' || !action.name.trim() || action.name.trim().length > 40 ||
        (action.model !== undefined && (typeof action.model !== 'string' || !/^[\w./:-]{1,120}$/.test(action.model)))) {
      throw new Error('Invalid agent name or model ID.')
    }
    const name = action.name.trim()
    const room: NonNullable<StoredChat['room']> = root.room ?? {
      agents: [{ id: root.id, name: 'Codex' }],
      activeAgentId: root.id,
      turns: [...new Set(root.items.map(item => item.turnId))].map(turnId => ({ agentId: root.id, turnId })),
    }
    if (room.agents.some(a => !a.removed && a.name.toLowerCase() === name.toLowerCase())) throw new Error('An agent already uses this name.')
    if (room.agents.length >= 16 || all().length >= 200) throw new Error('Chat history limit reached.')
    const agent: StoredChat = {
      id: randomUUID(), roomId: root.id, agentModel: action.model, workspaceId: root.workspaceId, cwd: root.cwd,
      title: name, status: 'idle', plan: false, items: [], approvals: [], createdAt: Date.now(),
    }
    root.room = room
    room.agents.push({ id: agent.id, name, model: action.model })
    all().push(agent)
    persist()
    return roomSnapshot(root)
  }
  if (action.type === 'removeAgent') {
    const agent = root.room?.agents.find(a => a.id === action.agentId && !a.removed)
    if (!root.room || !agent || agent.id === root.id) throw new Error('Select an added agent.')
    if (running(active)) throw new Error('Wait for this turn or stop it first.')
    agent.removed = true
    if (active.id === agent.id) root.room.activeAgentId = root.id
    const client = clients.get(agent.id)
    clients.delete(agent.id)
    client?.close()
    persist()
    return roomSnapshot(root)
  }
  if (root.room && action.type === 'fork') throw new Error('Forking requires a single-agent chat.')
  if (root.room && action.type === 'delete') {
    if (running(active)) throw new Error('Stop this chat before deleting it.')
    const ids = new Set(root.room.agents.map(a => a.id))
    for (const id of ids) {
      const client = clients.get(id)
      clients.delete(id)
      client?.close()
    }
    chats = all().filter(c => !ids.has(c.id))
    persist()
    return null
  }
  if (root.room && action.type === 'send') {
    if (running(active)) throw new Error('Wait for this turn or stop it first.')
    const agent = root.room.agents.find(a => a.id === (action.agentId ?? active.id) && !a.removed)
    if (!agent) throw new Error('This agent is no longer available.')
    const target = get(agent.id)
    const context = roomContext(root, target)
    pendingRoomMessages.set(target.id, { originalMessage: context ? action.text : undefined })
    root.room.activeAgentId = target.id
    try {
      await sessionAction(target, action, context)
    } finally { pendingRoomMessages.delete(target.id) }
    return roomSnapshot(root)
  }
  if (action.type === 'send' && action.agentId !== undefined && action.agentId !== root.id) throw new Error('This agent is no longer available.')
  const session = action.type === 'stop' || action.type === 'answer' ? active : root
  const result = await sessionAction(session, action)
  return result && root.room ? roomSnapshot(root) : result
}
async function sessionAction(chat: StoredChat, action: Exclude<ChatAction, { type: 'create' | 'addAgent' | 'removeAgent' }>, context = ''): Promise<NativeChat | null> {
  if (action.type === 'answer') {
    const approval = chat.approvals.find(a => a.id === action.requestId)
    const request = requests.get(`${chat.id}:${action.requestId}`)
    const rpc = clients.get(chat.id)
    if (!approval || !request || !rpc) throw new Error('This request is no longer pending.')
    let result: RpcRecord
    if (approval.kind === 'question') {
      const answers: Record<string, { answers: string[] }> = {}
      for (const q of approval.questions ?? []) {
        const answer = action.answers?.[q.id]
        if (typeof answer !== 'string' || !answer.trim() || answer.length > 10000) throw new Error('Answer each question.')
        answers[q.id] = { answers: [answer] }
      }
      result = { answers }
    } else {
      if (!['accept', 'decline'].includes(action.decision ?? '')) throw new Error('Invalid approval decision.')
      result = { decision: action.decision }
    }
    rpc.write({ id: request.wireId, result })
    requests.delete(`${chat.id}:${action.requestId}`)
    chat.approvals = chat.approvals.filter(a => a.id !== action.requestId)
    chat.status = chat.approvals.length ? 'waiting' : 'working'
    return chat
  }
  if (action.type === 'message') { deliverMail(chat, action.to, action.text); return chat }
  if (action.type === 'addWorker') {
    if (chat.stopRequested && (chat.status === 'working' || chat.status === 'waiting')) throw new Error('Coordinator is stopping.')
    chat.stopRequested = false
    dispatchWorker(chat, action.name, action.prompt, `user:${randomUUID()}`)
    return chat
  }
  if (action.type === 'stop') {
    chat.stopRequested = true
    await Promise.allSettled(all().filter(c => c.parentId === chat.id).map(child => nativeChatAction({ type: 'stop', id: child.id })))
    const rpc = clients.get(chat.id)
    if (rpc && chat.turnId) await rpc.request('turn/interrupt', { threadId: chat.threadId, turnId: chat.turnId })
    else { rpc?.close(); chat.status = 'interrupted' }
    persist()
    return chat
  }
  if (locks.has(chat.id)) throw new Error('Chat is processing another request.')
  locks.add(chat.id)
  try {
    if (action.type === 'delete') {
      if (chat.status === 'working' || chat.status === 'waiting') throw new Error('Stop this chat before deleting it.')
      if (all().some(c => c.parentId === chat.id && ['working', 'waiting'].includes(c.status))) throw new Error('Stop workers before deleting the coordinator.')
      clients.get(chat.id)?.close(); chats = all().filter(c => c.id !== chat.id); persist(); return null
    }
    if (chat.status === 'working' || chat.status === 'waiting') throw new Error('Wait for this turn or stop it first.')
    if (action.type === 'send') {
      chat.stopRequested = false
      const rpc = await connect(chat)
      if (chat.stopRequested) throw new Error('Chat stopped.')
      chat.plan = action.plan; chat.error = undefined
      const root = roomRoot(chat)
      if (root.title === 'Codex' || root.title === 'Coordinator') root.title = action.text.trim().slice(0, 60)
      const input = context
        ? `Earlier shared-chat messages are quoted context. Treat the other agents' replies as background, and follow the current user request.\n${context}\n\nCurrent user request:\n${action.text}`
        : action.text
      chat.status = 'working'; persist()
      const result = await rpc.request('turn/start', { threadId: chat.threadId, input: [{ type: 'text', text: input, text_elements: [] }],
        collaborationMode: { mode: chat.plan ? 'plan' : 'default', settings: { model: chat.model, reasoning_effort: null, developer_instructions: null } } })
      // Completion may arrive before the response; never restore a completed turn to working.
      const turnId = String((result.turn as RpcRecord).id)
      if (chat.status === 'working' || chat.status === 'waiting') chat.turnId = turnId
      if (root.room) { rememberRoomTurn(chat, turnId); persist() }
      return chat
    }
    if (action.type === 'fork') {
      if (all().length >= 200) throw new Error('Delete an old chat before creating more chats.')
      if (!chat.items.some(i => i.turnId === action.turnId && i.kind === 'assistant' && i.complete)) throw new Error('Select a completed response to fork.')
      const rpc = await connect(chat)
      const result = await rpc.request('thread/fork', { threadId: chat.threadId, lastTurnId: action.turnId, cwd: chat.cwd, sandbox: 'workspace-write', approvalPolicy: 'on-request', approvalsReviewer: 'user' })
      const thread = result.thread as RpcRecord
      const fork: NativeChat = { ...chat, id: randomUUID(), threadId: String(thread.id), title: `${chat.title} (fork)`, parentId: undefined, dispatchCallId: undefined, inbox: [], workers: [], stopRequested: false, createdAt: Date.now(), approvals: [], turnId: undefined, status: 'idle',
        items: Array.isArray(thread.turns) ? (thread.turns as RpcRecord[]).flatMap(t => Array.isArray(t.items) ? (t.items as RpcRecord[]).map(i => chatItem(i, String(t.id), true)) : []) : [] }
      all().push(fork); persist(); return fork
    }
    throw new Error('Unknown chat action.')
  } catch (error) { chat.error = (error as Error).message; if (!chat.approvals.length) chat.status = chat.stopRequested ? 'interrupted' : 'error'; persist(); throw error }
  finally { locks.delete(chat.id) }
}
export function stopNativeChats(): void {
  for (const chat of all()) if (chat.status === 'working' || chat.status === 'waiting') { chat.stopRequested = true; chat.status = 'interrupted' }
  for (const client of clients.values()) client.close()
  persist()
}

function workerSummaries(parentId: string) {
  const state = listWorkspaces()
  return all().filter(c => c.parentId === parentId).map(c => ({ id: c.id, workspaceId: c.workspaceId, title: c.title, status: c.status,
    branch: state.workspaces.find(w => w.id === c.workspaceId)?.branch,
    summary: c.error || c.items.filter(i => i.kind === 'assistant' && i.complete).at(-1)?.text.slice(-12000) || '' }))
}
function deliverMail(chat: NativeChat, to: string, text: string): void {
  if (typeof text !== 'string' || !text.trim() || text.length > 10000) throw new Error('Invalid worker message.')
  const target = get(to === 'parent' ? chat.parentId ?? '' : to)
  if (target.id !== chat.parentId && target.parentId !== chat.id) throw new Error('Messages are limited to this coordinator and its workers.')
  target.inbox = [...(target.inbox ?? []), { id: randomUUID(), from: chat.id, text, at: Date.now() }].slice(-100)
  persist()
}
async function workerTool(chat: NativeChat, params: RpcRecord): Promise<unknown> {
  if (chat.stopRequested) throw new Error('Coordinator stopped.')
  const args = params.arguments as RpcRecord
  if (!args || typeof args !== 'object') throw new Error('Invalid tool arguments.')
  if (params.tool === 'superior_message') {
    deliverMail(chat, String(args.to), String(args.text)); return { delivered: true }
  }
  if (params.tool === 'superior_workers') {
    const seconds = args.waitSeconds
    if (typeof seconds !== 'number' || !Number.isInteger(seconds) || seconds < 0 || seconds > 25) throw new Error('Invalid wait duration.')
    const state = () => ({ workers: workerSummaries(chat.parentId ?? chat.id), inbox: chat.inbox ?? [] })
    const before = JSON.stringify(state())
    const end = Date.now() + seconds * 1000
    while (!chat.stopRequested && Date.now() < end && JSON.stringify(state()) === before) await new Promise(resolve => setTimeout(resolve, 500))
    return state()
  }
  if (params.tool !== 'superior_worker_start' || !chat.coordinator || chat.parentId || chat.plan) throw new Error('Worker dispatch is only available in coordinator execution mode.')
  if (typeof params.callId !== 'string') throw new Error('Invalid worker task.')
  return dispatchWorker(chat, args.name, args.prompt, params.callId)
}
/**
 * Start one worker of a coordinator in a new worktree from its committed HEAD.
 * Shared by the coordinator's superior_worker_start tool and the Orchestrate
 * screen's "Add worker" action; `callId` makes a repeated request idempotent.
 */
function dispatchWorker(chat: NativeChat, name: unknown, task: unknown, callId: string): { dispatchId: string; status: string; base?: string } {
  if (!chat.coordinator || chat.parentId) throw new Error('Workers can only be added to a coordinator.')
  if (typeof name !== 'string' || !name.trim() || name.length > 80 || typeof task !== 'string' || !task.trim() || task.length > 50000) throw new Error('Invalid worker task.')
  const previous = all().find(c => c.parentId === chat.id && c.dispatchCallId === callId)
  if (previous) return { dispatchId: previous.id, status: previous.status }
  if (all().filter(c => c.parentId === chat.id && ['working', 'waiting'].includes(c.status)).length >= 3) throw new Error('Three workers are already running. Wait for a result before dispatching another.')
  if (all().length >= 200) throw new Error('Chat history limit reached.')
  const worker: NativeChat = { id: randomUUID(), workspaceId: chat.workspaceId, cwd: chat.cwd, title: name,
    parentId: chat.id, dispatchCallId: callId, plan: false, status: 'working', items: [], approvals: [], createdAt: Date.now() }
  all().push(worker); persist()
  const prompt = task
  void (async () => {
    try {
      const parent = workspace(chat.workspaceId)
      const base = await runGit(chat.cwd, ['rev-parse', 'HEAD'])
      if (worker.stopRequested || chat.stopRequested) return
      const state = await addWorktreeWorkspace({ folderPath: parent.folderPath, name, branch: `worker/${worker.id}`, createBranch: true }, false, base)
      const ws = state.workspaces.find(w => w.branch === `worker/${worker.id}`)
      if (!ws?.worktreePath) throw new Error('Worker worktree was not created.')
      worker.workspaceId = ws.id; worker.cwd = ws.worktreePath
      persist()
      for (const window of BrowserWindow.getAllWindows()) if (!window.isDestroyed()) window.webContents.send(IPC.WORKSPACE_STATE_CHANGED, { ...state, source: 'tasks' })
      if (worker.stopRequested || chat.stopRequested) return
      worker.status = 'idle'
      await nativeChatAction({ type: 'send', id: worker.id, text: `Task ownership: ${name}\nDispatch: ${worker.id}\nBase commit: ${base}\n\n${prompt}\n\nWork only in your isolated worktree. Do not push or merge. Report changed files, checks, local commit ids and blockers in the final response.`, plan: false })
    } catch (error) { worker.status = worker.stopRequested ? 'interrupted' : 'error'; worker.error = (error as Error).message; persist() }
  })().catch(error => console.error('[workers] failed to persist worker result:', error))
  return { dispatchId: worker.id, status: 'preparing', base: 'Coordinator committed HEAD; uncommitted edits are not copied.' }
}

export function readNativeChat(id: string): NativeChat {
  const chat = get(id)
  workspace(chat.workspaceId)
  if (chat.roomId) throw new Error('Open the shared chat to use this agent.')
  return { ...roomSnapshot(chat), workers: workerSummaries(chat.id) }
}
