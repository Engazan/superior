import type { ChatApproval, NativeChat } from './native-chat'
export type MobileChatSummary = Pick<NativeChat, 'id' | 'title' | 'status' | 'plan' | 'accountName'>
export interface MobileNativeChat extends NativeChat {
  truncated: boolean
  approvals: (ChatApproval & { requiresDesktop: boolean })[]
}
