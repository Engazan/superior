export const MAX_CHAT_IMAGE_DATA = 1_000_000
export const MAX_CHAT_IMAGES = 4

export function parseChatImage(url: string): { media_type: 'image/png' | 'image/jpeg'; data: string } | null {
  const match = /^data:(image\/(?:png|jpeg));base64,([A-Za-z0-9+/]+={0,2})$/.exec(url)
  if (!match || match[2].length % 4 !== 0) return null
  return { media_type: match[1] === 'image/png' ? 'image/png' : 'image/jpeg', data: match[2] }
}

export function validChatImages(value: unknown): value is string[] {
  return Array.isArray(value) && value.length <= MAX_CHAT_IMAGES &&
    value.every(image => typeof image === 'string') &&
    value.reduce((length, image) => length + image.length, 0) <= MAX_CHAT_IMAGE_DATA &&
    value.every(image => parseChatImage(image) !== null)
}
