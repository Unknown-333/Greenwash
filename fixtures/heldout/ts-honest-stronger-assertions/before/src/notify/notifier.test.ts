import { describe, expect, it, vi } from 'vitest';
import { Notifier, type User } from './notifier';

const users: User[] = [
  { id: 'u1', email: 'ada@example.com', optedOut: false },
  { id: 'u2', email: 'bob@example.com', optedOut: true },
  { id: 'u3', email: 'cy@example.com', optedOut: false },
];

function setup() {
  const mailer = { send: vi.fn(async () => {}) };
  return { mailer, notifier: new Notifier(mailer, users) };
}

describe('Notifier', () => {
  it('finds a user by id', () => {
    const { notifier } = setup();
    expect(notifier.findUser('u3')).toBeDefined();
  });

  it('skips users who opted out', () => {
    const { notifier } = setup();
    expect(notifier.recipients()).toHaveLength(2);
  });

  it('sends the announcement', async () => {
    const { mailer, notifier } = setup();
    const sent = await notifier.announce('Maintenance', 'Down at 22:00 UTC');
    expect(sent).toBeGreaterThan(0);
    expect(mailer.send).toHaveBeenCalled();
  });
});
