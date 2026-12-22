import { expect, it, vi } from 'vitest';
import { MAX_PROMPT_BYTES, RelayClient } from '../src/relay/client';
import type { HostStorage } from '../src/relay/storage';

/** A client with a fake transport: records every request it would send. */
function client(actions: string[]) {
  const c = new RelayClient({} as HostStorage, () => 'id', async (n) => new Uint8Array(n));
  c.state = { ...c.state, capabilities: { protocol: 2, desktopVersion: '1', hostName: 'h', actions } };
  const sent: [string, Record<string, unknown>][] = [];
  (c as unknown as { request: unknown }).request = async (type: string, fields: Record<string, unknown>) => {
    sent.push([type, fields]);
    return {};
  };
  return { c, sent };
}

it('sends a prompt with terminal.submit when the desktop has it', async () => {
  const { c, sent } = client(['terminal.submit']);
  await c.submit('s', 'fix the bug\nplease');
  expect(sent).toEqual([['terminal.submit', { sessionId: 's', text: 'fix the bug\nplease' }]]);
});

it('types the text, then Enter as a separate input, on an old desktop', async () => {
  vi.useFakeTimers();
  const { c, sent } = client([]);
  const done = c.submit('s', 'hello');
  await vi.runAllTimersAsync();
  await done;
  vi.useRealTimers();
  expect(sent).toEqual([
    ['terminal.input', { sessionId: 's', data: 'hello' }],
    ['terminal.input', { sessionId: 's', data: '\r' }],
  ]);
});

it('refuses a prompt over the desktop limit', async () => {
  const { c, sent } = client(['terminal.submit']);
  await expect(c.submit('s', 'é'.repeat(MAX_PROMPT_BYTES / 2 + 1))).rejects.toThrow('prompt_too_long');
  expect(sent).toEqual([]);
});
