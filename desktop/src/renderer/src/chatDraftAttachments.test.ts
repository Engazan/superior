import { afterEach, expect, it, vi } from 'vitest'
import { appendChatAttachments, draftChatMessage, readChatAttachments, writeChatAttachments } from './chatDraftAttachments'

afterEach(() => vi.unstubAllGlobals())

it('keeps unsent attachments isolated by chat and sends a removable screenshot separately from the text', () => {
  const values = new Map<string, string>()
  vi.stubGlobal('localStorage', {
    getItem: (key: string) => values.get(key),
    setItem: (key: string, value: string) => values.set(key, value),
    removeItem: (key: string) => values.delete(key),
  })
  vi.stubGlobal('window', new EventTarget())
  const image = 'data:image/png;base64,AAAA'
  appendChatAttachments('chat-a', [{ source: 'src/code.ts', text: 'foo()\u001b[0m\nbar()', firstLine: 3, lastLine: 4 }])
  appendChatAttachments('chat-a', [{ source: 'Design Mode', text: '<button>', image }])
  appendChatAttachments('chat-b', [{ source: 'Terminal', text: 'another chat' }])

  const attachments = readChatAttachments('chat-a')
  expect(attachments).toHaveLength(2)
  const input = draftChatMessage('Check this', attachments)
  expect(input.text).toContain('src/code.ts:3–4\n> foo()[0m\n> bar()')
  expect(input.text).toContain('Screenshot included as an image.')
  expect(input.text).not.toContain(image)
  expect(input.images).toEqual([image])
  expect(() => appendChatAttachments('chat-a', [{ source: 'oversized', text: 'x'.repeat(100_000) }])).toThrow('limit')
  expect(readChatAttachments('chat-a')).toEqual(attachments)
  writeChatAttachments('chat-a', [attachments[0]])
  expect(draftChatMessage('Check this', readChatAttachments('chat-a')).images).toEqual([])
  expect(readChatAttachments('chat-b').map(attachment => attachment.source)).toEqual(['Terminal'])
})
