import type { NativeChatSummary } from '@shared/native-chat'
import { useEffect, useRef, useState } from 'react'
import { AGENT_CONTEXT_EVENT, contextPrompt, type AgentContextRequest } from '../agentContext'
import { appendChatAttachments } from '../chatDraftAttachments'
import { reviewTargets } from '../diffReview'
import { noteActivityInput } from '../activityStore'
import { useI18n } from '../i18n'
import type { AgentSession, Workspace } from '../types'
import { ChatAccountSelect, useChatAccounts } from './chat/ChatAccountFields'
import { Button, Field, Modal, Notice, Select, Textarea } from './ui'

export function AgentContextHost({ workspace, workspaces, sessions, onOpenDraft, selectedChat }: {
  workspace: Workspace | null | undefined; workspaces: Workspace[]; sessions: AgentSession[]; onOpenDraft: (workspaceId: string, chatId: string) => void
  selectedChat: (workspaceId: string) => string | undefined
}): React.JSX.Element | null {
  const [request, setRequest] = useState<{ id: string; context: AgentContextRequest; workspace: Workspace; preferredChatId?: string } | null>(null)
  useEffect(() => {
    const receive = (event: Event): void => {
      const context = (event as CustomEvent<AgentContextRequest>).detail
      const first = context.contexts[0]
      if (!first) return
      const target = first.workspaceId ? workspaces.find(w => w.id === first.workspaceId) : workspace
      if (target && context.contexts.every(item => !item.workspaceId || item.workspaceId === target.id)) {
        setRequest({ id: crypto.randomUUID(), context, workspace: target, preferredChatId: selectedChat(target.id) })
      }
    }
    window.addEventListener(AGENT_CONTEXT_EVENT, receive)
    return () => window.removeEventListener(AGENT_CONTEXT_EVENT, receive)
  }, [workspace, workspaces, selectedChat])
  return request ? <ContextDialog key={request.id} {...request} sessions={sessions} onOpenDraft={onOpenDraft} onClose={() => setRequest(null)} /> : null
}
function ContextDialog({ context, workspace, sessions, onClose, onOpenDraft, preferredChatId }: {
  context: AgentContextRequest; workspace: Workspace; sessions: AgentSession[]; onClose: () => void
  onOpenDraft: (workspaceId: string, chatId: string) => void
  preferredChatId?: string
}): React.JSX.Element {
  const { t } = useI18n()
  const targets = context.attachOnly ? [] : reviewTargets(sessions, workspace.id)
  const [targetId, setTargetId] = useState(!context.attachOnly && targets.length === 1 ? targets[0].id : '')
  const [chats, setChats] = useState<NativeChatSummary[]>([])
  const [attachFailed, setAttachFailed] = useState(false)
  useEffect(() => {
    let active = true
    void window.api.listNativeChats(workspace.id).then(next => { if (active) {
      setChats(next)
      if (context.attachOnly) {
        const eligible = next.filter(chat => !chat.coordinator)
        const preferred = eligible.find(chat => chat.id === preferredChatId) ?? eligible.at(-1)
        setTargetId(current => current || (preferred ? `chat:${preferred.id}` : 'chat:new'))
      }
    } }).catch(() => { if (active && context.attachOnly) setAttachFailed(true) })
    return () => { active = false }
  }, [workspace.id, context.attachOnly, preferredChatId])
  const [instruction, setInstruction] = useState('')
  const [busy, setBusy] = useState(false)
  const [failed, setFailed] = useState(false)
  const lock = useRef(false)
  const target = targets.find(s => s.id === targetId)
  const isChat = targetId.startsWith('chat:')
  const newProvider = targetId === 'chat:new' ? 'codex' : targetId === 'chat:new:claude' ? 'claude' : undefined
  const accounts = useChatAccounts(Boolean(newProvider))
  const [accountId, setAccountId] = useState('')
  const waitingForAccounts = Boolean(newProvider && !accounts.loaded)
  const contextText = contextPrompt(context.contexts[0], instruction)
  const chatBusy = chats.some(chat => `chat:${chat.id}` === targetId && ['working', 'waiting'].includes(chat.status))
  const send = async (attach: boolean): Promise<void> => {
    if (lock.current || waitingForAccounts || (attach ? !isChat : ((!target && !isChat) || !instruction.trim() || chatBusy))) return
    lock.current = true; setBusy(true); setFailed(false); setAttachFailed(false)
    try {
      if (isChat) {
        let chat = chats.find(c => c.id === targetId.slice(5))
        if (newProvider) {
          chat = (await window.api.nativeChatAction({ type: 'create', workspaceId: workspace.id,
            provider: newProvider, accountId: accountId || undefined })) ?? undefined
          if (chat) { setChats(previous => [...previous, chat!]); setTargetId(`chat:${chat.id}`) }
        }
        if (!chat) throw new Error('Chat unavailable.')
        if (attach) {
          const items = context.contexts.map((item, index) => index === 0 && instruction.trim()
            ? { ...item, text: `${item.text}\n\nUser notes: ${instruction.trim()}` }
            : item)
          appendChatAttachments(chat.id, items)
          onOpenDraft(workspace.id, chat.id)
        } else {
          await window.api.nativeChatAction({ type: 'send', id: chat.id, text: contextText, plan: chat.plan })
        }
      } else if (target) {
        await window.api.sendReview({ sessionId: target.id, workspaceId: workspace.id,
          folderPath: workspace.worktreePath ?? workspace.folderPath, prompt: contextText })
        noteActivityInput(target.id)
      }
      onClose()
    } catch { if (attach) setAttachFailed(true); else setFailed(true) }
    finally { lock.current = false; setBusy(false) }
  }
  return <Modal title={t(context.attachOnly ? 'chat.attachDraft' : 'context.send')} description={`${workspace.name} · ${workspace.branch ?? workspace.folderPath}`}
    onClose={onClose} dismissable={!busy} closeLabel={t('common.cancel')}
    footer={<>
      {isChat && <Button variant={context.attachOnly ? 'primary' : 'secondary'} disabled={busy || waitingForAccounts} onClick={() => void send(true)}>{t('chat.attachDraft')}</Button>}
      {!context.attachOnly && <Button disabled={busy || (!target && !isChat) || !instruction.trim() || chatBusy || waitingForAccounts} onClick={() => void send(false)}>{t('context.send')}</Button>}
    </>}>
    <div className="space-y-4">
      <Field label={t('review.target')} htmlFor="context-target"><Select id="context-target" value={targetId} disabled={busy} onChange={e => { setTargetId(e.target.value); setAccountId('') }}>
        <option value="">{t('review.select')}</option>{targets.map(s => <option key={s.id} value={s.id}>{s.nickname ?? s.label} · {s.id.slice(0, 8)}</option>)}
        {chats.filter(c => !context.attachOnly || !c.coordinator).map(c => <option key={c.id} value={`chat:${c.id}`}>Chat · {c.title}{c.accountName ? ` · ${c.accountName}` : ''}</option>)}
        <option value="chat:new">{t('chat.new')} · Codex</option>
        <option value="chat:new:claude">{t('chat.new')} · Claude Code</option>
      </Select></Field>
      {newProvider && <ChatAccountSelect provider={newProvider} value={accountId} onChange={setAccountId} disabled={busy} {...accounts} />}
      {!context.attachOnly && <Field label={t('context.instruction')} htmlFor="context-instruction"><Textarea id="context-instruction" value={instruction} disabled={busy} maxLength={10000} rows={3} onChange={e => setInstruction(e.target.value)} /></Field>}
      <pre className="max-h-64 overflow-auto whitespace-pre-wrap break-words rounded border border-edge p-3 text-xs">
        {context.attachOnly ? context.contexts.map(item => contextPrompt(item, '').trim()).join('\n\n') : contextText}
      </pre>
      {context.contexts.map((item, index) => item.image &&
        <img key={index} src={item.image} alt={t('browser.screenshot')} className="max-h-40 max-w-full rounded object-contain" />)}
      {failed && <Notice>{t('review.failed')}</Notice>}
      {attachFailed && <Notice>{t('chat.attachmentFailed')}</Notice>}
    </div>
  </Modal>
}
