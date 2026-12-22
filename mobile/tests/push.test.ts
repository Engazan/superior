import { expect, it, vi } from 'vitest';

vi.mock('react-native', () => ({ Platform: { OS: 'ios' } }));
vi.mock('expo-constants', () => ({ default: {} }));
vi.mock('expo-notifications', () => ({ setNotificationHandler: () => {} }));
vi.mock('expo-router', () => ({ router: {} }));
vi.mock('../src/ui/provider', () => ({ client: {}, useApp: () => ({}) }));

const { pushTarget } = await import('../src/ui/push');

it('opens only a push with a valid desktop and terminal', () => {
  const hostId = '11111111-1111-4111-8111-111111111111';
  const sessionId = '22222222-2222-4222-8222-222222222222';
  expect(pushTarget({ hostId, sessionId, kind: 'waiting' })).toEqual({ hostId, sessionId });
  expect(pushTarget({ hostId, sessionId: '../../x' })).toBeNull();
  expect(pushTarget(null)).toBeNull();
});
