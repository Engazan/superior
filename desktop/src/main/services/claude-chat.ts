import { randomUUID } from 'crypto'
import { existsSync } from 'fs'
import { dirname, join } from 'path'
import type { SDKUserMessage } from '@anthropic-ai/claude-agent-sdk/core'
import type { ChatAction, ChatApproval, ChatItem } from '@shared/native-chat'
import { parseChatImage } from '@shared/chat-images'
import { checkCliTools } from './cli-tools.service'

type Answer = Pick<Extract<ChatAction, { type: 'answer' }>, 'decision' | 'answers'>
interface ClaudeTurn {
  cwd: string
  accountDirectory?: string
  sessionId?: string
  model?: string
  turnId: string
  plan: boolean
  text: string
  images: string[]
  signal: AbortController
  ready(sessionId: string, model?: string): void
  item(item: ChatItem): void
  approval(approval: ChatApproval, signal: AbortSignal): Promise<Answer>
}

export async function runClaudeTurn(turn: ClaudeTurn): Promise<void> {
  const installed = (await checkCliTools()).find(tool => tool.id === 'claude')?.installedPath
  if (!installed) throw new Error('Install Claude Code and sign in from a terminal before using Claude in Chat.')
  const cli = process.platform === 'win32' && /\.cmd$/i.test(installed)
    ? [
      join(dirname(installed), 'claude.exe'),
      join(dirname(installed), 'node_modules', '@anthropic-ai', 'claude-code', 'bin', 'claude.exe'),
    ].find(existsSync)
    : installed
  if (!cli) throw new Error('Install the current native Claude Code executable before using Claude in Chat.')
  turn.signal.signal.throwIfAborted()

  const env = Object.fromEntries(Object.entries(process.env).filter(([key]) =>
    key !== 'CLAUDECODE' && !key.startsWith('ELECTRON_')))
  if (turn.accountDirectory) {
    env.CLAUDE_CONFIG_DIR = turn.accountDirectory
    delete env.ANTHROPIC_API_KEY
    delete env.ANTHROPIC_AUTH_TOKEN
    delete env.CLAUDE_CODE_OAUTH_TOKEN
  }
  const { query } = await import('@anthropic-ai/claude-agent-sdk/core')
  turn.signal.signal.throwIfAborted()
  const stream = query({
    prompt: prompt(turn.text, turn.images),
    options: {
      cwd: turn.cwd,
      resume: turn.sessionId,
      model: turn.model,
      pathToClaudeCodeExecutable: cli,
      env,
      abortController: turn.signal,
      permissionMode: turn.plan ? 'plan' : 'default',
      strictMcpConfig: true,
      settingSources: [],
      systemPrompt: { type: 'preset', preset: 'claude_code' },
      includePartialMessages: true,
      verbatimPrompts: true,
      canUseTool: async (name, input, { signal }) => {
        if (name === 'ExitPlanMode') {
          if (typeof input.plan === 'string') {
            turn.item(makeItem(randomUUID(), 'plan', 'Plan', input.plan, true))
          }
          return { behavior: 'deny', message: 'Stay in Plan mode. Show the plan in your reply. The user can switch to execution in Superior.' }
        }
        const rawQuestions = name === 'AskUserQuestion' && Array.isArray(input.questions) ? input.questions : []
        const questions = rawQuestions.flatMap((question: unknown, index) => {
          if (!question || typeof question !== 'object' || !('question' in question) || typeof question.question !== 'string') return []
          const options = 'options' in question && Array.isArray(question.options) ? question.options : []
          return [{ id: String(index), question: question.question, secret: false,
            options: options.flatMap(option => typeof option?.label === 'string' ? [option.label] : []) }]
        })
        if (name === 'AskUserQuestion' && (!questions.length || questions.length !== rawQuestions.length)) {
          return { behavior: 'deny', message: 'Superior could not display this question. Ask it in the chat.' }
        }
        const answer = await turn.approval({
          id: randomUUID(), kind: questions.length ? 'question' : /^(Edit|Write|NotebookEdit)$/.test(name) ? 'files' : 'command',
          title: name, detail: questions.length ? '' : JSON.stringify(input, null, 2), questions: questions.length ? questions : undefined,
        }, signal)
        if (signal.aborted || turn.signal.signal.aborted) return { behavior: 'deny', message: 'This request was stopped.' }
        if (questions.length && answer.answers) {
          return { behavior: 'allow', updatedInput: { ...input,
            answers: Object.fromEntries(questions.map(q => [q.question, answer.answers?.[q.id]])) } }
        }
        return answer.decision === 'accept' && !questions.length
          ? { behavior: 'allow', updatedInput: input }
          : { behavior: 'deny', message: 'The user declined this request.' }
      },
    },
  })

  function makeItem(id: string, kind: ChatItem['kind'], title: string, text: string, complete: boolean): ChatItem {
    return { id, turnId: turn.turnId, kind, title, text: text.slice(0, 500_000), complete }
  }

  let messageId = ''
  let sawAnswer = false
  let startupModel: string | undefined
  let ready = false
  let finished = false
  const partial = new Map<number, string>()
  const publishReady = (sessionId: string, model = startupModel): void => {
    if (ready) return
    turn.ready(sessionId, model)
    ready = true
  }
  try {
    for await (const message of stream) {
      if (message.type === 'system' && message.subtype === 'init') {
        startupModel = message.model
        publishReady(message.session_id, message.model)
      } else if (message.type === 'stream_event' && !message.parent_tool_use_id) {
        publishReady(message.session_id)
        const event = message.event
        if (event.type === 'message_start') {
          messageId = event.message.id
          partial.clear()
        } else if (event.type === 'content_block_start' && event.content_block.type === 'text') {
          partial.set(event.index, event.content_block.text)
        } else if (event.type === 'content_block_delta' && event.delta.type === 'text_delta' && messageId) {
          const text = ((partial.get(event.index) ?? '') + event.delta.text).slice(0, 500_000)
          partial.set(event.index, text)
          turn.item(makeItem(`${messageId}:${event.index}`, 'assistant', 'Claude Code', text, false))
        }
      } else if (message.type === 'assistant' && !message.parent_tool_use_id) {
        if (message.error) {
          if (message.error === 'authentication_failed') throw new Error('Sign in to Claude Code from a terminal and try again.')
          throw new Error(`Claude Code could not answer (${message.error}).`)
        }
        publishReady(message.session_id, message.message.model)
        message.message.content.forEach((block, index) => {
          if (block.type === 'text' && block.text) {
            sawAnswer = true
            turn.item(makeItem(`${message.message.id}:${index}`, 'assistant', 'Claude Code', block.text, true))
          } else if (block.type === 'tool_use') {
            turn.item(makeItem(block.id, 'tool', block.name, `${block.name}\n${JSON.stringify(block.input, null, 2)}`, true))
          }
        })
      } else if (message.type === 'result') {
        if (message.subtype !== 'success' || message.is_error) throw new Error('Claude Code could not complete this turn. Check the Claude CLI and account in a terminal.')
        publishReady(message.session_id)
        if (!sawAnswer && message.result) turn.item(makeItem(message.uuid, 'assistant', 'Claude Code', message.result, true))
        finished = true
        break
      }
    }
    if (!finished && !turn.signal.signal.aborted) throw new Error('Claude Code disconnected before completing the turn.')
  } finally { stream.close() }
}

async function* prompt(text: string, images: string[]): AsyncGenerator<SDKUserMessage> {
  const blocks = images.map(url => {
    const image = parseChatImage(url)
    if (!image) throw new Error('Invalid chat image.')
    return { type: 'image' as const, source: { type: 'base64' as const, ...image } }
  })
  yield { type: 'user', message: { role: 'user', content: [{ type: 'text', text }, ...blocks] }, parent_tool_use_id: null }
}
