/** Pull requests and issues of a workspace's forge, from `forge.items`. */
import type { RelayClient } from './client';

export interface ForgeItem {
  id: number;
  title: string;
  state: 'open' | 'closed' | 'merged';
  url: string;
  author: string;
  labels: { name: string; color: string | null }[];
  comments: number | null;
  draft: boolean;
  pipeline: 'passed' | 'failed' | 'running' | null;
  updatedAt: number | null;
}
export interface ForgeList {
  repo: string;
  items: ForgeItem[];
  /** The forge has more than the list shows. */
  more: boolean;
}

const states = ['open', 'closed', 'merged'];
const pipelines = ['passed', 'failed', 'running'];

/** Check a `forge.items` answer; drops items that are not valid. */
export function parseForge(body: Record<string, unknown>): ForgeList {
  if (!Array.isArray(body.items) || typeof body.repo !== 'string') throw new Error('invalid_packet');
  const items = body.items.flatMap((raw): ForgeItem[] => {
    const i = raw as Record<string, unknown>;
    if (!i || !Number.isSafeInteger(i.id) || typeof i.title !== 'string' || !states.includes(i.state as string)) return [];
    const url = typeof i.url === 'string' && /^https?:\/\//.test(i.url) ? i.url : '';
    const labels = Array.isArray(i.labels)
      ? (i.labels as { name?: unknown; color?: unknown }[])
          .filter((l) => typeof l?.name === 'string')
          .map((l) => ({ name: l.name as string, color: typeof l.color === 'string' && /^#[0-9a-f]{6}$/i.test(l.color) ? l.color : null }))
      : [];
    return [
      {
        id: i.id as number,
        title: i.title as string,
        state: i.state as ForgeItem['state'],
        url,
        author: typeof i.author === 'string' ? i.author : '',
        labels,
        comments: Number.isSafeInteger(i.comments) ? (i.comments as number) : null,
        draft: i.draft === true,
        pipeline: pipelines.includes(i.pipeline as string) ? (i.pipeline as ForgeItem['pipeline']) : null,
        updatedAt: Number.isSafeInteger(i.updatedAt) ? (i.updatedAt as number) : null,
      },
    ];
  });
  return { repo: body.repo, items, more: body.more === true };
}

export async function fetchForge(
  client: RelayClient,
  workspaceId: string,
  kind: 'pr' | 'issue',
  openOnly: boolean,
  mine: boolean,
): Promise<ForgeList> {
  // The desktop reads the forge now: allow the time a slow server needs.
  const body = await client.request('forge.items', { workspaceId, kind, openOnly, mine }, undefined, 60_000);
  return parseForge(body);
}
