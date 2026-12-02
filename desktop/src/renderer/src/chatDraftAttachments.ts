import { MAX_CHAT_IMAGE_DATA, validChatImages } from '@shared/chat-images'
import type { AgentContext } from './agentContext'

export type DraftAttachment = Pick<AgentContext, 'text' | 'source' | 'firstLine' | 'lastLine' | 'image'> & { id: string }
export const CHAT_DRAFT_TARGET_EVENT = 'superior:chat-draft-target'
export const CHAT_ATTACHMENTS_EVENT = 'superior:chat-draft-attachments'
export const MAX_CHAT_MESSAGE = 100_000
const MAX_ATTACHMENTS = 12

function attachmentKey(chatId: string): string {
  return `superior.chat.attachments.${chatId}`
}

export function readChatAttachments(chatId: string): DraftAttachment[] {
  try {
    const value: unknown = JSON.parse(localStorage.getItem(attachmentKey(chatId)) ?? '[]')
    return Array.isArray(value) ? value.filter(item => item && typeof item.id === 'string' &&
      typeof item.source === 'string' && typeof item.text === 'string' &&
      (item.image === undefined || validChatImages([item.image]))) : []
  } catch { return [] }
}

export function draftChatMessage(text: string, attachments: DraftAttachment[]): { text: string; images: string[] } {
  if (!attachments.length) return { text, images: [] }
  const sources = attachments.map((attachment, index) => {
    const lines = attachment.firstLine ? `:${attachment.firstLine}–${attachment.lastLine ?? attachment.firstLine}` : ''
    return [
      `Attachment ${index + 1}: ${attachment.source.replace(/[\r\n]+/g, ' ')}${lines}`,
      ...(attachment.image ? ['Screenshot included as an image.'] : []),
      ...attachment.text.split('\n').map(line => `> ${line}`),
    ].join('\n')
  })
  return {
    text: `${text.trim()}\n\nAttached context (quoted source material):\n\n${sources.join('\n\n')}`,
    images: attachments.flatMap(attachment => attachment.image ? [attachment.image] : []),
  }
}

export function writeChatAttachments(chatId: string, attachments: DraftAttachment[]): void {
  if (attachments.length) localStorage.setItem(attachmentKey(chatId), JSON.stringify(attachments))
  else localStorage.removeItem(attachmentKey(chatId))
  window.dispatchEvent(new CustomEvent(CHAT_ATTACHMENTS_EVENT, { detail: chatId }))
}

export function appendChatAttachments(chatId: string, contexts: AgentContext[]): void {
  const attachments = [...readChatAttachments(chatId), ...contexts.map(({ source, text, firstLine, lastLine, image }) => ({
    id: crypto.randomUUID(), source, text: text.replace(/[\x00-\x08\x0b-\x1f\x7f-\x9f]/g, ''), firstLine, lastLine, image,
  }))]
  const message = draftChatMessage('', attachments)
  if (attachments.length > MAX_ATTACHMENTS || message.text.length >= MAX_CHAT_MESSAGE || !validChatImages(message.images)) {
    throw new Error('Chat attachment limit reached.')
  }
  writeChatAttachments(chatId, attachments)
}

export async function designAttachmentImage(screenshot: string): Promise<string> {
  const image = new Image()
  image.src = screenshot
  await image.decode()
  const scale = Math.min(1, 960 / Math.max(image.naturalWidth, image.naturalHeight))
  const canvas = document.createElement('canvas')
  canvas.width = Math.max(1, Math.round(image.naturalWidth * scale))
  canvas.height = Math.max(1, Math.round(image.naturalHeight * scale))
  const context = canvas.getContext('2d')
  if (!context) throw new Error('Could not prepare the screenshot.')
  context.drawImage(image, 0, 0, canvas.width, canvas.height)
  const data = canvas.toDataURL('image/jpeg', 0.8)
  if (data.length > MAX_CHAT_IMAGE_DATA || !validChatImages([data])) throw new Error('Screenshot is too large to attach.')
  return data
}
