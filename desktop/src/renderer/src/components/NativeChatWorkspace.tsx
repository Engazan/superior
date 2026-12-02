import { useEffect, useRef, useState } from 'react'
import ReactMarkdown from 'react-markdown'
import remarkGfm from 'remark-gfm'
import { chatProviderName, type ChatAction, type ChatApproval, type ChatProvider, type NativeChat, type NativeChatSummary } from '@shared/native-chat'
import {
  CHAT_ATTACHMENTS_EVENT, CHAT_DRAFT_TARGET_EVENT, MAX_CHAT_MESSAGE, draftChatMessage, readChatAttachments, writeChatAttachments,
  type DraftAttachment
} from '../chatDraftAttachments'
import { ChatAccountSelect, ChatProviderPicker, useChatAccounts } from './chat/ChatAccountFields'
import { CoordinatorHeader, GoalForm, InboxTimeline, WorkerGrid } from './chat/Orchestration'
import type { Workspace } from '../types'
import { useI18n } from '../i18n'
import { AgentIcon, BranchIcon, Button, ChatIcon, CloseIcon, IconButton, Input, Modal, Notice, PlusIcon, Select, Textarea, TrashIcon } from './ui'

/**
 * Codex chats of a workspace. With `coordinatorOnly` it is the Orchestrate
 * screen: only coordinator chats, created with worker tools enabled.
 */
export function NativeChatWorkspace({ workspace, onOpenWorker, initialChatId, onChatSelected, coordinatorOnly = false }: { workspace: Workspace; onOpenWorker: (workspaceId: string) => void; initialChatId?: string; onChatSelected?: (workspaceId: string, chatId: string) => void; coordinatorOnly?: boolean }): React.JSX.Element {
  const { t } = useI18n()
  const [chats, setChats] = useState<NativeChatSummary[]>([])
  const [detail, setDetail] = useState<NativeChat | null>(null)
  const [selected, setSelected] = useState(initialChatId ?? '')
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)
  const locked = useRef(false)
  const refreshVersion = useRef(0)
  const selectedId = chats.some(c => c.id === selected) ? selected : chats.at(-1)?.id
  const chat = detail?.id === selectedId ? detail : null
  useEffect(() => {
    if (selectedId) onChatSelected?.(workspace.id, selectedId)
  }, [workspace.id, selectedId, onChatSelected])
  useEffect(() => {
    if (coordinatorOnly) return
    const selectDraft = (event: Event): void => {
      const target = (event as CustomEvent<{ workspaceId: string; chatId: string }>).detail
      if (target.workspaceId === workspace.id) setSelected(target.chatId)
    }
    window.addEventListener(CHAT_DRAFT_TARGET_EVENT, selectDraft)
    return () => window.removeEventListener(CHAT_DRAFT_TARGET_EVENT, selectDraft)
  }, [workspace.id, coordinatorOnly])
  useEffect(() => {
    let active = true
    let timer: ReturnType<typeof setTimeout>
    const refresh = async (): Promise<void> => {
      const version = refreshVersion.current
      try {
        const next = (await window.api.listNativeChats(workspace.id)).filter(c => !coordinatorOnly || c.coordinator)
        const id = next.some(c => c.id === selected) ? selected : next.at(-1)?.id
        const nextDetail = id ? await window.api.getNativeChat(id) : null
        if (active && !locked.current && refreshVersion.current === version) { setChats(next); setDetail(nextDetail) }
      }
      catch (e) { if (active && !locked.current && refreshVersion.current === version) setError(String(e)) }
      if (active) timer = setTimeout(() => void refresh(), 500)
    }
    void refresh()
    return () => { active = false; clearTimeout(timer) }
  }, [workspace.id, selected, coordinatorOnly])
  const act = async (action: ChatAction): Promise<boolean> => {
    if (locked.current) return false
    locked.current = true; refreshVersion.current++; setBusy(true); setError('')
    try {
      const result = await window.api.nativeChatAction(action)
      if (result && result.workspaceId === workspace.id) { setSelected(result.id); setDetail(result) }
      if (!result && action.type === 'delete') setDetail(null)
      await window.api.listNativeChats(workspace.id).then(next => setChats(next.filter(c => !coordinatorOnly || c.coordinator)))
        .catch(e => setError(String(e)))
      return true
    } catch (e) { setError(String(e)); return false }
    finally { locked.current = false; setBusy(false) }
  }
  // New orchestration = a coordinator chat whose first message is the goal.
  const [goalOpen, setGoalOpen] = useState(false)
  const [newChatOpen, setNewChatOpen] = useState(false)
  const startOrchestration = async (goal: string): Promise<void> => {
    if (locked.current) return
    locked.current = true; refreshVersion.current++; setBusy(true); setError('')
    try {
      const created = await window.api.nativeChatAction({ type: 'create', workspaceId: workspace.id, coordinator: true })
      if (created) {
        setSelected(created.id)
        const started = await window.api.nativeChatAction({ type: 'send', id: created.id, text: goal, plan: false })
        setDetail(started ?? created)
      }
      setChats((await window.api.listNativeChats(workspace.id)).filter(c => !coordinatorOnly || c.coordinator))
      setGoalOpen(false)
    } catch (e) { setError(String(e)) }
    finally { locked.current = false; setBusy(false) }
  }
  const newChat = (): void => setNewChatOpen(true)
  const createChat = async (provider: ChatProvider, accountId?: string): Promise<void> => {
    if (await act({ type: 'create', workspaceId: workspace.id, provider, accountId })) setNewChatOpen(false)
  }
  const running = chat?.status === 'working' || chat?.status === 'waiting'
  return <div className="@container flex h-full min-w-0 flex-1 bg-panel">
    {!coordinatorOnly && <aside aria-label={t('chat.threads')} className="hidden w-48 shrink-0 flex-col border-r border-edge bg-bar @3xl:flex">
      <div className="flex h-12 items-center justify-between border-b border-edge px-3">
        <h2 className="text-sm font-semibold text-fg">{t('chat.threads')}</h2>
        <IconButton label={t('chat.new')} disabled={busy} onClick={newChat}><PlusIcon /></IconButton>
      </div>
      <nav className="min-h-0 flex-1 space-y-0.5 overflow-y-auto p-2" aria-label={t('chat.threads')}>
        {[...chats].reverse().map(c => <button key={c.id} type="button" disabled={busy} aria-current={c.id === selectedId ? 'true' : undefined}
          className="flex w-full items-center gap-2 rounded-md px-2 py-2 text-left text-xs text-fgmuted hover:bg-hover hover:text-fg focus-visible:outline-accent aria-current:bg-hover aria-current:text-fg"
          title={[c.title, c.accountName].filter(Boolean).join(' · ')} onClick={() => setSelected(c.id)}>
          {c.coordinator ? <AgentIcon className="shrink-0" /> : <ChatIcon className="shrink-0" />}
          <span className="min-w-0 flex-1 truncate">{c.title}{c.accountName && <span className="text-fgmuted"> · {c.accountName}</span>}</span>
          {c.status !== 'idle' && <Status status={c.status} dot />}
        </button>)}
      </nav>
      <div className="border-t border-edge p-2">
        <Button size="sm" variant="ghost" className="w-full justify-start" disabled={busy}
          onClick={() => void act({ type: 'create', workspaceId: workspace.id, coordinator: true })}>{t('chat.coordinator')}</Button>
      </div>
    </aside>}
    <section className="flex min-w-0 flex-1 flex-col">
      <header className="flex min-h-12 shrink-0 items-center gap-2 border-b border-edge px-3">
        <div className={coordinatorOnly ? 'min-w-0 flex-1' : 'min-w-0 flex-1 @3xl:hidden'}>
          <Select aria-label={t('chat.threads')} value={selectedId ?? ''} disabled={busy} onChange={event => setSelected(event.target.value)} className="w-full">
            {!chats.length && <option value="">{t(coordinatorOnly ? 'chat.coordinator' : 'chat.threads')}</option>}
            {[...chats].reverse().map(c => <option key={c.id} value={c.id}>{[c.title, c.accountName].filter(Boolean).join(' · ')}</option>)}
          </Select>
        </div>
        {!coordinatorOnly && <h2 className="hidden min-w-0 flex-1 truncate text-sm font-semibold text-fg @3xl:block">{chat?.title ?? workspace.name}</h2>}
        {chat && <Status status={chat.status} />}
        {coordinatorOnly
          ? <Button size="sm" disabled={busy} aria-expanded={goalOpen} onClick={() => setGoalOpen(v => !v)}>{t('orchestrate.new')}</Button>
          : <div className="flex gap-1 @3xl:hidden">
            <IconButton label={t('chat.new')} disabled={busy} onClick={newChat}><PlusIcon /></IconButton>
            <IconButton label={t('chat.coordinator')} disabled={busy} onClick={() => void act({ type: 'create', workspaceId: workspace.id, coordinator: true })}><AgentIcon /></IconButton>
          </div>}
        {chat && <IconButton label={t('review.remove')} variant="danger-ghost" disabled={busy || running}
          onClick={() => void act({ type: 'delete', id: chat.id })}><TrashIcon /></IconButton>}
      </header>
      {goalOpen && <GoalForm busy={busy} onCancel={() => setGoalOpen(false)} onSubmit={goal => void startOrchestration(goal)} />}
      {error && <Notice>{error}</Notice>}
      {chat ? <ChatBody key={chat.id} chat={chat} workspace={workspace} act={act} busy={busy} error={error} onOpenWorker={onOpenWorker} />
        : !selectedId && <div className="mx-auto flex min-h-0 flex-1 flex-col items-center justify-center gap-3 p-6 text-center">
          <ChatIcon size={28} className="text-fgmuted" />
          <p className="max-w-sm text-sm text-fgmuted">{t(coordinatorOnly ? 'orchestrate.intro' : 'chat.intro')}</p>
          {!coordinatorOnly && <Button size="sm" disabled={busy} onClick={newChat}>{t('chat.new')}</Button>}
        </div>}
    </section>
    {newChatOpen && <NewChatDialog busy={busy} error={error} onClose={() => setNewChatOpen(false)} onCreate={createChat} />}
  </div>
}

function NewChatDialog({ busy, error, onClose, onCreate }: {
  busy: boolean; error: string; onClose: () => void; onCreate: (provider: ChatProvider, accountId?: string) => Promise<void>
}): React.JSX.Element {
  const { t } = useI18n()
  const [provider, setProvider] = useState<ChatProvider>('codex')
  const [accountId, setAccountId] = useState('')
  const accounts = useChatAccounts()
  const formId = 'chat-create'
  return <Modal title={t('chat.new')} onClose={onClose} dismissable={!busy} footer={
    <Button type="submit" form={formId} disabled={busy || !accounts.loaded}>{t('chat.new')}</Button>
  }>
    {error && <Notice>{error}</Notice>}
    <form id={formId} className="space-y-4" onSubmit={event => {
      event.preventDefault()
      if (!busy && accounts.loaded) void onCreate(provider, accountId || undefined)
    }}>
      <fieldset disabled={busy} className="min-w-0">
        <ChatProviderPicker value={provider} onChange={value => { setProvider(value); setAccountId('') }} />
      </fieldset>
      <ChatAccountSelect provider={provider} value={accountId} onChange={setAccountId} disabled={busy} {...accounts} />
    </form>
  </Modal>
}

const statusColors: Record<NativeChat['status'], string> = {
  idle: 'bg-fgmuted', working: 'bg-accent', waiting: 'bg-warn', interrupted: 'bg-fgmuted', error: 'bg-danger',
}
function Status({ status, dot = false }: { status: NativeChat['status']; dot?: boolean }): React.JSX.Element {
  const { t } = useI18n()
  const label = t(`chat.status.${status}`)
  return <span className="inline-flex shrink-0 items-center gap-1.5 text-xs text-fgmuted" aria-label={dot ? label : undefined} title={dot ? label : undefined}>
    <span aria-hidden className={`size-1.5 rounded-full ${statusColors[status]}`} />
    {!dot && label}
  </span>
}

function ChatBody({ chat, workspace, act, busy, error, onOpenWorker }: { chat: NativeChat; workspace: Workspace; act: (action: ChatAction) => Promise<boolean>; busy: boolean; error: string; onOpenWorker: (workspaceId: string) => void }): React.JSX.Element {
  const { t } = useI18n()
  const draftKey = `superior.chat.draft.${chat.id}`
  const [text, setText] = useState(() => { try { return localStorage.getItem(draftKey) ?? '' } catch { return '' } })
  const [attachments, setAttachments] = useState(() => readChatAttachments(chat.id))
  useEffect(() => {
    const refresh = (event: Event): void => {
      if ((event as CustomEvent<string>).detail === chat.id) setAttachments(readChatAttachments(chat.id))
    }
    window.addEventListener(CHAT_ATTACHMENTS_EVENT, refresh)
    return () => window.removeEventListener(CHAT_ATTACHMENTS_EVENT, refresh)
  }, [chat.id])
  const [plans, setPlans] = useState<Record<string, boolean>>({})
  const [recipient, setRecipient] = useState('')
  const [agentDialog, setAgentDialog] = useState(false)
  const running = chat.status === 'working' || chat.status === 'waiting'
  const agents = chat.agents?.filter(agent => !agent.removed)
  const selectedAgent = agents?.find(agent => agent.id === (running ? chat.activeAgentId : recipient)) ?? agents?.find(agent => agent.id === chat.activeAgentId)
  const planKey = selectedAgent?.id ?? chat.id
  const plan = plans[planKey] ?? selectedAgent?.plan ?? chat.plan
  const canAddAgent = !chat.coordinator && !chat.parentId
  const bottom = useRef<HTMLDivElement>(null)
  const following = useRef(true)
  const [storageError, setStorageError] = useState(false)
  useEffect(() => { if (following.current) bottom.current?.scrollIntoView({ block: 'end' }) }, [chat.items, chat.approvals])
  const draft = (next: string): void => {
    setText(next)
    try { if (next) localStorage.setItem(draftKey, next); else localStorage.removeItem(draftKey); setStorageError(false) } catch { setStorageError(true) }
  }
  const saveAttachments = (next: DraftAttachment[]): void => {
    try { writeChatAttachments(chat.id, next); setStorageError(false) } catch { setStorageError(true) }
  }
  const input = draftChatMessage(text, attachments)
  const messageTooLong = input.text.length > MAX_CHAT_MESSAGE
  const send = async (): Promise<void> => {
    if (!text.trim() || messageTooLong || running || busy || chat.workers?.some(w => w.status === 'working' || w.status === 'waiting')) return
    if (await act({ type: 'send', id: chat.id, ...input, plan, agentId: selectedAgent?.id })) {
      draft('')
      const sent = new Set(attachments.map(attachment => attachment.id))
      saveAttachments(readChatAttachments(chat.id).filter(attachment => !sent.has(attachment.id)))
    }
  }
  // Coordinator chats use the Orchestrate layout: goal + workers on the left,
  // the durable mailbox in its own column on the right.
  const inbox = chat.inbox?.length ? <InboxTimeline inbox={chat.inbox} workers={chat.workers ?? []} />
    : <p className="font-mono text-[10.5px] uppercase tracking-[0.12em] text-fgmuted">{t('chat.inbox')} · 0</p>
  const mailbox = chat.coordinator
    ? <aside aria-label={t('chat.inbox')} className="superior-orchestrate-mailbox hidden min-h-0 w-80 shrink-0 overflow-y-auto border-l border-edge p-4 @4xl:block">{inbox}</aside>
    : null
  return <>
    <div className={chat.coordinator ? '@container flex min-h-0 flex-1 flex-col' : 'contents'}>
      <div className={chat.coordinator ? 'flex min-h-0 flex-1 flex-col @4xl:flex-row' : 'contents'}>
        <div className="min-h-0 flex-1 overflow-y-auto" onScroll={event => {
          const el = event.currentTarget
          following.current = el.scrollHeight - el.scrollTop - el.clientHeight < 100
        }}>
          <div className={`mx-auto space-y-5 px-4 py-6 @lg:px-6 ${chat.coordinator ? '' : 'max-w-3xl'}`}>
            {chat.coordinator && <CoordinatorHeader chat={chat} act={act} busy={busy} />}
            {!!chat.workers?.length && <WorkerGrid workers={chat.workers} chatId={chat.id} act={act} busy={busy} onOpen={onOpenWorker} />}
            {chat.coordinator && <div className="@4xl:hidden">{inbox}</div>}
            {!chat.coordinator && !!chat.inbox?.length && <InboxTimeline inbox={chat.inbox} workers={chat.workers ?? []} />}
            {!chat.items.length && !chat.coordinator && !running && <p className="pt-6 text-center text-sm text-fgmuted">{t('chat.empty')}</p>}
            {chat.items.map(item => {
              const agent = chat.agents?.find(a => a.id === item.agentId)?.name ?? chatProviderName(chat.provider)
              if (item.kind === 'tool') return <details key={item.id} className="rounded-md border border-edge bg-bar px-3 py-2 text-xs">
                <summary title={item.title} className="cursor-pointer break-words text-fgdim">{agent} · {item.text.split('\n')[0].slice(0, 160) || item.title}{!item.complete && ' …'}</summary>
                <pre className="mt-2 max-h-80 overflow-auto whitespace-pre-wrap break-words text-fgmuted">{item.text}</pre>
              </details>
              const label = item.kind === 'user' ? chat.agents ? t('chat.addressedTo', { agent }) : t('chat.you')
                : item.kind === 'plan' ? t('chat.agentPlan', { agent }) : agent
              return <article key={item.id} className={item.kind === 'user'
                ? 'ml-auto w-fit max-w-[90%] rounded-xl border border-edge bg-bar px-4 py-2 text-sm'
                : 'min-w-0 px-1 text-sm'}>
                <div className="mb-1 text-xs font-medium text-fgmuted">{label}{!item.complete && ' …'}</div>
                <div className="min-w-0 break-words text-fg [&_p]:my-2 [&_h1]:my-3 [&_h1]:text-xl [&_h2]:my-3 [&_h2]:text-lg [&_h3]:my-2 [&_h3]:font-semibold [&_ul]:list-disc [&_ul]:pl-5 [&_ol]:list-decimal [&_ol]:pl-5 [&_pre]:my-2 [&_pre]:overflow-x-auto [&_pre]:rounded [&_pre]:bg-app [&_pre]:p-3 [&_code]:font-mono [&_code]:text-xs [&_a]:text-accent [&_a]:underline [&_blockquote]:border-l-2 [&_blockquote]:border-edge [&_blockquote]:pl-3 [&_table]:block [&_table]:overflow-x-auto [&_td]:border [&_td]:border-edge [&_td]:p-2 [&_th]:border [&_th]:border-edge [&_th]:p-2"><ReactMarkdown remarkPlugins={[remarkGfm]}>{item.text}</ReactMarkdown></div>
                {!chat.agents && chat.provider !== 'claude' && item.kind === 'assistant' && item.complete && !running && <Button size="xs" variant="ghost" disabled={busy}
                  onClick={() => void act({ type: 'fork', id: chat.id, turnId: item.turnId })}>{t('chat.fork')}</Button>}
              </article>
            })}
            {chat.approvals.map(approval => <Approval key={approval.id} approval={approval} chatId={chat.id} act={act} busy={busy} />)}
            {chat.error && <Notice>{chat.error}</Notice>}
            <div ref={bottom} />
          </div>
        </div>
        {mailbox}
      </div>
    </div>
    <div className={`mx-auto w-full shrink-0 px-4 pb-4 @lg:px-6 ${chat.coordinator ? '' : 'max-w-3xl'}`}>
      {storageError && <Notice>{t('review.storageFailed')}</Notice>}
      {messageTooLong && <Notice>{t('chat.messageTooLong')}</Notice>}
      <form className="rounded-xl border border-edge bg-bar p-2 focus-within:border-accent/50" onSubmit={event => { event.preventDefault(); void send() }}>
        {attachments.length > 0 && <ul aria-label={t('chat.attachments')} className="mb-1 max-h-56 space-y-1 overflow-y-auto">
          {attachments.map(attachment => <li key={attachment.id} className="flex items-start gap-1 rounded-md border border-edge px-2 py-1 text-xs">
            <details className="min-w-0 flex-1">
              <summary title={attachment.source} className="cursor-pointer truncate py-1 text-fg">
                {attachment.source}{attachment.firstLine ? `:${attachment.firstLine}${attachment.lastLine && attachment.lastLine !== attachment.firstLine ? `–${attachment.lastLine}` : ''}` : ''}
              </summary>
              {attachment.image && <img src={attachment.image} alt={t('browser.screenshot')} className="my-1 max-h-40 max-w-full rounded object-contain" />}
              <pre className="max-h-36 overflow-auto whitespace-pre-wrap break-words text-fgmuted">{attachment.text}</pre>
            </details>
            <IconButton type="button" size="sm" label={t('chat.removeAttachment', { source: attachment.source })} disabled={busy}
              onClick={() => saveAttachments(attachments.filter(candidate => candidate.id !== attachment.id))}><CloseIcon size={12} /></IconButton>
          </li>)}
        </ul>}
        <Textarea rows={2} value={text} maxLength={100000} disabled={busy} aria-label={t('context.instruction')} placeholder={t('context.instruction')}
          className="border-transparent bg-transparent focus-visible:ring-0" onChange={event => draft(event.target.value)}
          onKeyDown={event => {
            if (event.key === 'Enter' && !event.nativeEvent.isComposing && (!event.shiftKey || event.metaKey || event.ctrlKey)) {
              event.preventDefault()
              void send()
            }
          }} />
        <div className="flex flex-wrap items-center gap-2 px-1">
          {selectedAgent && <Select aria-label={t('chat.recipient')} value={selectedAgent.id} disabled={busy || running}
            className="max-w-44 truncate" onChange={event => setRecipient(event.target.value)}>
            {agents?.map(agent => <option key={agent.id} value={agent.id}>{[agent.name, agent.accountName, agent.model ?? chatProviderName(agent.provider)].filter(Boolean).join(' · ')}</option>)}
          </Select>}
          {canAddAgent && <IconButton type="button" label={t('chat.agents')} disabled={busy || running} onClick={() => setAgentDialog(true)}><AgentIcon /></IconButton>}
          <label className="flex items-center gap-1.5 text-xs text-fgmuted">
            <input type="checkbox" checked={plan} disabled={busy || running} onChange={event => setPlans({ ...plans, [planKey]: event.target.checked })} />
            {t('chat.planMode')}
          </label>
          <div className="ml-auto">
            {(running || chat.workers?.some(w => w.status === 'working' || w.status === 'waiting'))
              ? <Button type="button" size="sm" disabled={busy} onClick={() => void act({ type: 'stop', id: chat.id })}>{t('chat.stop')}</Button>
              : <Button type="submit" size="sm" disabled={busy || !text.trim() || messageTooLong}>{t('context.send')}</Button>}
          </div>
        </div>
      </form>
      <div className="mt-2 flex min-w-0 items-center gap-1.5 text-xs text-fgmuted" title={chat.cwd}>
        <BranchIcon className="shrink-0" />
        <span className="truncate">{workspace.name} · {workspace.branch ?? chat.cwd}</span>
        {!selectedAgent && <span className="truncate">· {[chat.model ?? chatProviderName(chat.provider), chat.accountName].filter(Boolean).join(' · ')}</span>}
      </div>
    </div>
    {agentDialog && <AgentsDialog chat={chat} busy={busy} act={act} error={error} onClose={() => setAgentDialog(false)} />}
  </>
}

function AgentsDialog({ chat, busy, act, error, onClose }: { chat: NativeChat; busy: boolean; error: string; act: (action: ChatAction) => Promise<boolean>; onClose: () => void }): React.JSX.Element {
  const { t } = useI18n()
  const [name, setName] = useState('')
  const [provider, setProvider] = useState<ChatProvider>('codex')
  const [accountId, setAccountId] = useState('')
  const accounts = useChatAccounts()
  const [model, setModel] = useState('')
  const formId = 'chat-add-agent'
  return <Modal title={t('chat.agents')} size="sm" onClose={onClose} dismissable={!busy} footer={
    <Button type="submit" form={formId} disabled={busy || !accounts.loaded || !name.trim()}>{t('chat.addAgent')}</Button>
  }>
    {error && <Notice>{error}</Notice>}
    <ul className="mb-4 space-y-1">
      {(chat.agents ?? [{ id: chat.id, name: chatProviderName(chat.provider), provider: chat.provider, accountName: chat.accountName, model: chat.model }]).filter(agent => !agent.removed).map(agent => <li key={agent.id}
        className="flex items-center justify-between gap-2 rounded-md bg-bar px-3 py-2 text-sm">
        <span className="min-w-0 truncate">{agent.name}<span className="text-fgmuted"> · {[agent.accountName, agent.model ?? chatProviderName(agent.provider)].filter(Boolean).join(' · ')}</span></span>
        {agent.id !== chat.id && <IconButton label={t('chat.removeAgent', { agent: agent.name })} size="sm" disabled={busy}
          onClick={() => void act({ type: 'removeAgent', id: chat.id, agentId: agent.id })}><TrashIcon /></IconButton>}
      </li>)}
    </ul>
    <form id={formId} className="space-y-3" onSubmit={async event => {
      event.preventDefault()
      if (!busy && accounts.loaded && await act({
        type: 'addAgent', id: chat.id, name, provider, accountId: accountId || undefined, model: model.trim() || undefined,
      })) onClose()
    }}>
      <fieldset disabled={busy} className="min-w-0">
        <ChatProviderPicker value={provider} onChange={value => { setProvider(value); setAccountId(''); setModel('') }} />
      </fieldset>
      <ChatAccountSelect provider={provider} value={accountId} onChange={setAccountId} disabled={busy} {...accounts} />
      <label className="block space-y-1 text-xs text-fgmuted"><span>{t('chat.agentName')}</span>
        <Input className="w-full" required value={name} maxLength={40} disabled={busy} onChange={event => setName(event.target.value)} />
      </label>
      <label className="block space-y-1 text-xs text-fgmuted"><span>{t('chat.agentModel')}</span>
        <Input className="w-full" placeholder={t('chat.defaultModel')} value={model} maxLength={120} disabled={busy} onChange={event => setModel(event.target.value)} />
      </label>
    </form>
  </Modal>
}

function Approval({ approval, chatId, act, busy }: { approval: ChatApproval; chatId: string; act: (action: ChatAction) => Promise<boolean>; busy: boolean }): React.JSX.Element {
  const { t } = useI18n()
  const [answers, setAnswers] = useState<Record<string, string>>({})
  return <section className="superior-chat-approval space-y-2.5 rounded-[10px] border border-warnBorder bg-warnBg p-3" aria-label={t('chat.approval')}>
    <p className="text-xs font-semibold text-warn">{approval.title}</p>
    <pre className="max-h-80 overflow-auto whitespace-pre-wrap break-words rounded-lg bg-bar px-2.5 py-2 text-xs">{approval.detail}</pre>
    {approval.questions?.map(q => <label key={q.id} className="block text-sm">{q.question}
      {!!q.options.length && <Select value={answers[q.id] ?? ''} onChange={e => setAnswers(a => ({ ...a, [q.id]: e.target.value }))}><option value="">—</option>{q.options.map(o => <option key={o}>{o}</option>)}</Select>}
      <input className="mt-1 block w-full rounded border border-edge bg-panel p-2" type={q.secret ? 'password' : 'text'} value={answers[q.id] ?? ''} maxLength={10000} onChange={e => setAnswers(a => ({ ...a, [q.id]: e.target.value }))} />
    </label>)}
    <div className="flex gap-2">{approval.kind === 'question'
      ? <Button disabled={busy || approval.questions?.some(q => !answers[q.id]?.trim())} onClick={() => void act({ type: 'answer', id: chatId, requestId: approval.id, answers })}>{t('context.send')}</Button>
      : <><Button disabled={busy} onClick={() => void act({ type: 'answer', id: chatId, requestId: approval.id, decision: 'accept' })}>{t('chat.approve')}</Button>
        <Button variant="secondary" disabled={busy} onClick={() => void act({ type: 'answer', id: chatId, requestId: approval.id, decision: 'decline' })}>{t('chat.decline')}</Button></>}
    </div>
  </section>
}

