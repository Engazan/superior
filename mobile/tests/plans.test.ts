import { expect, it } from 'vitest';
import { parsePlans, percent } from '../src/relay/plans';

it('reads plans and counts closed issues itself', () => {
  const list = parsePlans({
    list: [
      {
        workspaceId: 'w1',
        name: 'web',
        linked: true,
        projects: [
          {
            id: 'p1',
            name: 'BlackArea',
            color: '#3fb950',
            closed: 99,
            total: 99,
            issues: [
              { id: 1, title: 'Login', url: 'https://g/1', closed: true, agent: null },
              { id: 2, title: 'Logout', url: 'https://g/2', closed: false, agent: { sessionId: 's', state: 'waiting' } },
              { id: 'x', title: 'bad', url: '', closed: false },
            ],
          },
        ],
      },
      { workspaceId: 5, name: 'bad', projects: [] },
    ],
  });
  expect(list).toHaveLength(1);
  const plan = list[0].projects[0];
  expect([plan.closed, plan.total, percent(plan)]).toEqual([1, 2, 50]);
  expect(plan.issues[1].agent).toEqual({ sessionId: 's', state: 'waiting' });
});

it('drops a bad color and a bad agent state', () => {
  const [w] = parsePlans({
    list: [{ workspaceId: 'w', name: 'n', projects: [{ id: 'p', name: 'P', color: 'red', issues: [{ id: 1, title: 't', url: '', closed: false, agent: { sessionId: 's', state: 'sleeping' } }] }] }],
  });
  expect(w.linked).toBe(false);
  expect(w.projects[0].color).toBeNull();
  expect(w.projects[0].issues[0].agent).toBeNull();
  expect(percent({ closed: 0, total: 0 })).toBe(0);
  expect(() => parsePlans({})).toThrow('invalid_packet');
});
