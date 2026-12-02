import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { beforeEach, describe, expect, it, vi } from 'vitest'
const mock = vi.hoisted(() => ({ account: vi.fn(), codexDirectory: undefined as string | undefined, claude: vi.fn(), request: vi.fn(), write: vi.fn(), event: undefined as undefined | ((message: Record<string, unknown>) => void), persisted: [] as unknown[], disk: [] as unknown[], workspaces: [{ id: 'w', folderPath: '/repo' }] as { id: string; folderPath: string; branch?: string; worktreePath?: string }[], worktree: vi.fn() }))
vi.mock('../lib/jsonStore', () => ({ userDataFile: (p: string) => p, readJsonFile: () => structuredClone(mock.disk), writeJsonFile: (_p: string, data: unknown[]) => { mock.persisted = JSON.parse(JSON.stringify(data)) } }))
vi.mock('electron', () => ({ BrowserWindow: { getAllWindows: () => [] } }))
vi.mock('./git-runner', () => ({ runGit: async () => 'a'.repeat(40) }))
vi.mock('./workspace.service', () => ({ listWorkspaces: () => ({ folders: [{ path: '/repo' }], workspaces: mock.workspaces }), addWorktreeWorkspace: mock.worktree }))
vi.mock('./worktree-setup.service', () => ({ ensureSetupReady: async () => {} }))
vi.mock('./custom-memory.service', () => ({ resolveNativeChatAccount: mock.account }))
vi.mock('./claude-chat', () => ({ runClaudeTurn: mock.claude }))
vi.mock('./codex-rpc', () => ({ CodexRpc: class {
  constructor(_cwd: string, event: typeof mock.event, _ended: () => void, directory?: string) {
    mock.event = event
    mock.codexDirectory = directory
  }
  request = mock.request
  write = mock.write
  close() {}
} }))
import { listNativeChats, nativeChatAction, readNativeChat } from './native-chat.service'

beforeEach(() => {
    mock.request.mockImplementation(async (method: string) => method === 'thread/start' || method === 'thread/resume' || method === 'thread/fork'
      ? { thread: { id: 'thread', turns: [] }, model: 'configured-model' }
      : method === 'turn/start' ? { turn: { id: 'turn' } } : {})
    mock.write.mockClear()
    mock.worktree.mockImplementation(async (args: { branch: string }) => {
      mock.workspaces.push({ id: args.branch, folderPath: '/repo', worktreePath: `/trees/${args.branch}`, branch: args.branch })
      return { workspaces: mock.workspaces }
    })
  })
describe('native chat lifecycle', () => {
  it('uses the configured model for plan mode and requires a matching approval', async () => {
    const chat = (await nativeChatAction({ type: 'create', workspaceId: 'w' }))!
    await expect(nativeChatAction({ type: 'send', id: chat.id, text: 'Plan the fix', plan: true,
      images: ['https://example.com/image.png'] })).rejects.toThrow('Invalid or oversized chat images')
    const screenshot = 'data:image/png;base64,AAAA'
    await nativeChatAction({ type: 'send', id: chat.id, text: 'Plan the fix', plan: true, images: [screenshot] })
    expect(mock.request).toHaveBeenCalledWith('turn/start', expect.objectContaining({
      collaborationMode: { mode: 'plan', settings: { model: 'configured-model', reasoning_effort: null, developer_instructions: null } },
      input: [{ type: 'text', text: 'Plan the fix', text_elements: [] }, { type: 'image', url: screenshot }],
    }))
    mock.event!({ id: 88, method: 'item/commandExecution/requestApproval', params: { threadId: 'thread', itemId: 'cmd', command: 'npm test' } })
    expect(chat.status).toBe('waiting')
    await expect(nativeChatAction({ type: 'answer', id: chat.id, requestId: 'stale', decision: 'accept' })).rejects.toThrow('no longer pending')
    const requestId = chat.approvals[0].id
    await nativeChatAction({ type: 'answer', id: chat.id, requestId, decision: 'decline' })
    expect(mock.write).toHaveBeenCalledWith({ id: 88, result: { decision: 'decline' } })
    await expect(nativeChatAction({ type: 'answer', id: chat.id, requestId, decision: 'accept' })).rejects.toThrow('no longer pending')
    mock.event!({ method: 'turn/completed', params: { threadId: 'thread', turn: { id: 'turn', status: 'failed', error: { message: 'failed check' } } } })
    expect(chat.status).toBe('error')
    expect(chat.error).toBe('failed check')
    expect(listNativeChats('w').find(c => c.id === chat.id)?.plan).toBe(true)
  })
  it('rejects unsupported server requests and only forks completed responses', async () => {
    const chat = (await nativeChatAction({ type: 'create', workspaceId: 'w' }))!
    await nativeChatAction({ type: 'send', id: chat.id, text: 'Hello', plan: false })
    mock.event!({ id: 'unknown', method: 'item/permissions/requestApproval', params: { threadId: 'thread' } })
    expect(mock.write).toHaveBeenCalledWith(expect.objectContaining({ id: 'unknown', error: expect.anything() }))
    mock.event!({ method: 'item/completed', params: { threadId: 'thread', turnId: 'turn', item: { id: 'reply', type: 'agentMessage', text: 'Done' } } })
    mock.event!({ method: 'turn/completed', params: { threadId: 'thread', turn: { id: 'turn', status: 'completed' } } })
    await expect(nativeChatAction({ type: 'fork', id: chat.id, turnId: 'missing' })).rejects.toThrow('completed response')
    const fork = await nativeChatAction({ type: 'fork', id: chat.id, turnId: 'turn' })
    expect(fork?.id).not.toBe(chat.id)
    expect(mock.request).toHaveBeenCalledWith('thread/fork', expect.objectContaining({ lastTurnId: 'turn' }))
  })
})

describe('scoped worker orchestration', () => {
  it('reserves one dispatch per tool call and creates an isolated checkout from coordinator HEAD', async () => {
    const chat = (await nativeChatAction({ type: 'create', workspaceId: 'w', coordinator: true }))!
    await nativeChatAction({ type: 'send', id: chat.id, text: 'Delegate a fix', plan: false })
    const coordinatorEvent = mock.event!
    const call = { id: 501, method: 'item/tool/call', params: { threadId: 'thread', callId: 'dispatch-once', tool: 'superior_worker_start', arguments: { name: 'Tests', prompt: 'Add missing tests' } } }
    coordinatorEvent(call)
    await vi.waitFor(() => expect(mock.worktree).toHaveBeenCalledTimes(1))
    coordinatorEvent({ ...call, id: 502 })
    await vi.waitFor(() => expect(mock.write).toHaveBeenCalledWith(expect.objectContaining({ id: 502, result: expect.objectContaining({ success: true }) })))
    expect(mock.worktree).toHaveBeenCalledTimes(1)
    expect(mock.worktree.mock.calls[0][2]).toBe('a'.repeat(40))
    const worker = listNativeChats('w').find(c => c.id === chat.id)!.workers![0]
    expect(worker.branch).toMatch(/^worker\//)
    await nativeChatAction({ type: 'message', id: chat.id, to: worker.id, text: 'Only edit tests.' })
    expect(listNativeChats(worker.workspaceId)[0].inbox?.at(-1)?.text).toBe('Only edit tests.')
    const stranger = (await nativeChatAction({ type: 'create', workspaceId: 'w' }))!
    await expect(nativeChatAction({ type: 'message', id: stranger.id, to: worker.id, text: 'wrong coordinator' })).rejects.toThrow('limited')
    await nativeChatAction({ type: 'stop', id: chat.id })
    expect(listNativeChats(worker.workspaceId)[0].stopRequested).toBe(true)
  })

  it('lets the user add a worker to a coordinator, but not to a plain chat', async () => {
    const coordinator = (await nativeChatAction({ type: 'create', workspaceId: 'w', coordinator: true }))!
    const calls = mock.worktree.mock.calls.length
    await nativeChatAction({ type: 'addWorker', id: coordinator.id, name: 'Docs', prompt: 'Document the outline option' })
    await vi.waitFor(() => expect(mock.worktree).toHaveBeenCalledTimes(calls + 1))
    const added = listNativeChats('w').find(c => c.id === coordinator.id)!.workers!
    expect(added.map(w => w.title)).toEqual(['Docs'])
    const plain = (await nativeChatAction({ type: 'create', workspaceId: 'w' }))!
    await expect(nativeChatAction({ type: 'addWorker', id: plain.id, name: 'Docs', prompt: 'x' })).rejects.toThrow('only be added to a coordinator')
    await expect(nativeChatAction({ type: 'addWorker', id: coordinator.id, name: ' ', prompt: 'x' })).rejects.toThrow('Invalid worker task')
  })
})

describe('shared chat', () => {
  it('keeps session history separate, routes approvals and stop, and restores the shared transcript after restart', async () => {
    let count = 0
    mock.request.mockImplementation(async (method: string, params: Record<string, unknown>) => {
      if (method === 'thread/start') return { thread: { id: `agent-${++count}`, turns: [] }, model: params.model ?? 'default-model' }
      if (method === 'turn/start') return { turn: { id: 'turn' } }
      return {}
    })
    const { id } = (await nativeChatAction({ type: 'create', workspaceId: 'w' }))!
    await nativeChatAction({ type: 'send', id, text: 'Write the implementation', plan: false })
    const first = mock.event!
    const complete = (emit: typeof first, threadId: string, instruction: string, answer: string) => {
      const notify = (method: string, params: Record<string, unknown>) => emit({ method, params: { threadId, turnId: 'turn', ...params } })
      notify('item/completed', { item: { id: 'prompt', type: 'userMessage', content: [{ text: instruction }] } })
      notify('item/completed', { item: { id: 'reply', type: 'agentMessage', text: answer } })
      notify('turn/completed', { turn: { id: 'turn', status: 'completed' } })
    }
    complete(first, 'agent-1', 'Write the implementation', 'Implementation ready.')
    const shared = (await nativeChatAction({ type: 'addAgent', id, name: 'Reviewer', model: 'review-model' }))!
    const reviewer = shared.agents![1]
    expect(shared.items.map(item => item.agentId)).toEqual([id, id])
    expect(listNativeChats('w').map(chat => chat.id)).not.toContain(reviewer.id)
    expect(() => readNativeChat(reviewer.id)).toThrow('shared chat')

    const running = nativeChatAction({ type: 'send', id, agentId: reviewer.id, text: 'Review it', plan: true })
    await expect(nativeChatAction({ type: 'send', id, agentId: id, text: 'Edit it', plan: false })).rejects.toThrow('Wait for this turn')
    expect((await running)?.activeAgentId).toBe(reviewer.id)
    expect(mock.request).toHaveBeenCalledWith('thread/start', expect.objectContaining({ model: 'review-model', cwd: '/repo' }))
    const sent = mock.request.mock.lastCall![1]
    expect(sent).toMatchObject({ threadId: 'agent-2' })
    const instruction = sent.input[0].text
    expect(instruction).toContain('Implementation ready.')
    expect(instruction).toContain('Review it')

    const second = mock.event!
    second({ id: 33, method: 'item/commandExecution/requestApproval', params: { threadId: 'agent-2', command: 'npm test' } })
    const waiting = readNativeChat(id)
    expect(waiting.status).toBe('waiting')
    await nativeChatAction({ type: 'answer', id, requestId: waiting.approvals[0].id, decision: 'decline' })
    expect(mock.write).toHaveBeenCalledWith({ id: 33, result: { decision: 'decline' } })
    await nativeChatAction({ type: 'stop', id })
    expect(mock.request).toHaveBeenCalledWith('turn/interrupt', { threadId: 'agent-2', turnId: 'turn' })
    complete(second, 'agent-2', instruction, 'Found one issue.')

    const archived = (await nativeChatAction({ type: 'removeAgent', id, agentId: reviewer.id }))!
    expect(archived.activeAgentId).toBe(id)
    expect(archived.agents![1].removed).toBe(true)
    await expect(nativeChatAction({ type: 'send', id, agentId: reviewer.id, text: 'Retry', plan: false })).rejects.toThrow('no longer available')

    mock.disk = mock.persisted
    vi.resetModules()
    try {
      const restarted = await import('./native-chat.service')
      const chat = restarted.readNativeChat(id)
      expect(chat.items.map(item => [item.agentId, item.text])).toEqual([
        [id, 'Write the implementation'], [id, 'Implementation ready.'],
        [reviewer.id, 'Review it'], [reviewer.id, 'Found one issue.'],
      ])
      expect(new Set(chat.items.map(item => item.id)).size).toBe(4)
      expect(chat.approvals).toEqual([])
      mock.request.mockImplementation(async (method: string) => {
        if (method === 'thread/resume') return { thread: { id: 'agent-1', turns: [] }, model: 'default-model' }
        if (method === 'turn/start') return { turn: { id: 'follow-up' } }
        return {}
      })
      const resumed = await restarted.nativeChatAction({ type: 'send', id, text: 'Address the review', plan: false })
      expect(mock.request).toHaveBeenCalledWith('thread/resume', expect.objectContaining({ threadId: 'agent-1' }))
      expect(mock.request.mock.lastCall![1].input[0].text).toContain('Found one issue.')
      expect(resumed?.items).toEqual(chat.items)
      mock.event!({ method: 'turn/completed', params: { threadId: 'agent-1', turn: { id: 'follow-up', status: 'completed' } } })
      await restarted.nativeChatAction({ type: 'delete', id })
      expect(mock.persisted).not.toContainEqual(expect.objectContaining({ id: reviewer.id }))
    } finally { mock.disk = [] }
  })
})

it('routes Claude turns, approvals, stop and resumed history through the shared chat', async () => {
  const { id } = (await nativeChatAction({ type: 'create', workspaceId: 'w' }))!
  const room = (await nativeChatAction({ type: 'addAgent', id, name: 'Reviewer', provider: 'claude', model: 'sonnet' }))!
  const reviewer = room.agents![1]
  const screenshot = 'data:image/jpeg;base64,AAAA'
  mock.claude.mockImplementationOnce(async turn => {
    expect(turn.images).toEqual([screenshot])
    turn.ready('claude-session', 'sonnet')
    expect(await turn.approval({ id: 'tool', kind: 'command', title: 'Bash', detail: 'npm test' }, turn.signal.signal))
      .toEqual({ decision: 'decline', answers: undefined })
    turn.item({ id: 'reply', turnId: turn.turnId, kind: 'assistant', title: 'Claude Code', text: 'Review complete.', complete: true })
  })
  await nativeChatAction({ type: 'send', id, agentId: reviewer.id, text: 'Review the change', plan: false, images: [screenshot] })
  expect(readNativeChat(id)).toMatchObject({ activeAgentId: reviewer.id, status: 'waiting' })
  await nativeChatAction({ type: 'answer', id, requestId: 'tool', decision: 'decline' })
  await vi.waitFor(() => expect(readNativeChat(id).status).toBe('idle'))
  expect(readNativeChat(id).items.map(item => item.text)).toEqual(['Review the change', 'Review complete.'])

  mock.claude.mockImplementationOnce(async turn => {
    expect(turn.sessionId).toBe('claude-session')
    expect(turn.plan).toBe(true)
    turn.ready(turn.sessionId, 'sonnet')
    await new Promise(resolve => turn.signal.signal.addEventListener('abort', resolve, { once: true }))
  })
  await nativeChatAction({ type: 'send', id, agentId: reviewer.id, text: 'Plan a fix', plan: true })
  await nativeChatAction({ type: 'stop', id })
  await vi.waitFor(() => expect(readNativeChat(id).status).toBe('interrupted'))
})

it('keeps the selected account per agent and reuses the saved account on database reload', async () => {
  const codexDirectory = mkdtempSync(join(tmpdir(), 'superior Codex '))
  const claudeDirectory = mkdtempSync(join(tmpdir(), 'superior Claude '))
  try {
    mock.account.mockImplementation((provider, id) => {
      if (provider === 'codex' && id === 'codex:work') return { accountName: 'work', accountDirectory: codexDirectory }
      if (provider === 'claude' && id === 'claude:review') return { accountName: 'review', accountDirectory: claudeDirectory }
      throw new Error('Account unavailable')
    })

    const root = (await nativeChatAction({ type: 'create', workspaceId: 'w', provider: 'codex', accountId: 'codex:work' }))!
    expect(root.accountName).toBe('work')
    expect(root).not.toHaveProperty('accountDirectory')
    const room = (await nativeChatAction({ type: 'addAgent', id: root.id, name: 'Reviewer', provider: 'claude', accountId: 'claude:review' }))!
    expect(room.agents?.map(agent => agent.accountName)).toEqual(['work', 'review'])
    await nativeChatAction({ type: 'send', id: root.id, text: 'Start with Codex', plan: false })
    expect(mock.codexDirectory).toBe(codexDirectory)
    mock.event!({ method: 'turn/completed', params: { threadId: 'thread', turn: { id: 'turn', status: 'completed' } } })

    mock.disk = mock.persisted
    mock.account.mockClear()
    vi.resetModules()
    const restarted = await import('./native-chat.service')
    mock.claude.mockImplementationOnce(async turn => {
      expect(turn.accountDirectory).toBe(claudeDirectory)
      turn.ready('claude-review-account', 'sonnet')
    })
    const resumed = await restarted.nativeChatAction({ type: 'send', id: root.id, agentId: room.agents![1].id, text: 'Review', plan: false })
    expect(resumed?.agents?.[1].accountName).toBe('review')
    expect(mock.account).not.toHaveBeenCalled()
  } finally {
    mock.disk = []
    rmSync(codexDirectory, { recursive: true, force: true })
    rmSync(claudeDirectory, { recursive: true, force: true })
  }
})
