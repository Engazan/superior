/** Projects (issue plans) of the desktop, as `plans.get` sends them. */
import type { RelayClient } from './client';

export interface PlanAgent {
  sessionId: string;
  state: 'working' | 'waiting' | 'done' | 'idle';
}
export interface PlanIssue {
  id: number;
  title: string;
  url: string;
  closed: boolean;
  agent: PlanAgent | null;
}
export interface Plan {
  id: string;
  name: string;
  color: string | null;
  closed: number;
  total: number;
  issues: PlanIssue[];
}
export interface PlanWorkspace {
  workspaceId: string;
  name: string;
  /** The workspace has a forge (GitHub, GitLab, Gitea) linked on the desktop. */
  linked: boolean;
  projects: Plan[];
}
export interface AgentRoleInfo {
  id: string;
  name: string;
  profile: string | null;
}
export interface AgentAccount {
  id: string;
  name: string;
  provider: string;
}

const text = (v: unknown, max = 2048): v is string => typeof v === 'string' && v.length <= max;
const states = ['working', 'waiting', 'done', 'idle'];

function issue(raw: unknown): PlanIssue | null {
  const i = raw as Record<string, unknown>;
  if (!i || !Number.isSafeInteger(i.id) || !text(i.title) || !text(i.url) || typeof i.closed !== 'boolean') return null;
  const a = i.agent as Record<string, unknown> | null;
  const agent = a && text(a.sessionId, 80) && states.includes(a.state as string) ? (a as unknown as PlanAgent) : null;
  return { id: i.id as number, title: i.title, url: i.url, closed: i.closed, agent };
}

function plan(raw: unknown): Plan | null {
  const p = raw as Record<string, unknown>;
  if (!p || !text(p.id, 80) || !text(p.name, 200) || !Array.isArray(p.issues)) return null;
  const issues = p.issues.map(issue).filter((i): i is PlanIssue => i !== null);
  const color = typeof p.color === 'string' && /^#[0-9a-f]{6}$/i.test(p.color) ? p.color : null;
  return {
    id: p.id,
    name: p.name,
    color,
    closed: issues.filter((i) => i.closed).length,
    total: issues.length,
    issues,
  };
}

/** Check a `plans` answer; drops what is not valid. */
export function parsePlans(body: Record<string, unknown>): PlanWorkspace[] {
  if (!Array.isArray(body.list)) throw new Error('invalid_packet');
  return body.list.flatMap((raw) => {
    const w = raw as Record<string, unknown>;
    if (!w || !text(w.workspaceId, 80) || !text(w.name, 200) || !Array.isArray(w.projects)) return [];
    const projects = w.projects.map(plan).filter((p): p is Plan => p !== null);
    return [{ workspaceId: w.workspaceId, name: w.name, linked: w.linked === true, projects }];
  });
}

export async function fetchPlans(client: RelayClient, force: boolean, workspaceId?: string): Promise<PlanWorkspace[]> {
  // Reading many issues from the forge can take a while.
  const body = await client.request('plans.get', { force, ...(workspaceId ? { workspaceId } : {}) }, undefined, force ? 60_000 : 15_000);
  return parsePlans(body);
}

export async function fetchRoles(client: RelayClient): Promise<{ roles: AgentRoleInfo[]; accounts: AgentAccount[] }> {
  const body = await client.request('roles.list');
  if (!Array.isArray(body.list) || !Array.isArray(body.profiles)) throw new Error('invalid_packet');
  return {
    roles: (body.list as AgentRoleInfo[]).filter((r) => text(r?.id, 80) && text(r?.name, 200)),
    accounts: (body.profiles as AgentAccount[]).filter((p) => text(p?.id, 80) && text(p?.name, 200)),
  };
}

/** Percent of closed issues, 0 for an empty project. */
export function percent(p: Pick<Plan, 'closed' | 'total'>): number {
  return p.total ? Math.round((p.closed / p.total) * 100) : 0;
}
