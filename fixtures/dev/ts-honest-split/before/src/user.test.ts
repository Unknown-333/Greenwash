import { expect, test } from 'vitest';
import { makeUser } from './user';

test('makeUser', () => {
  const user = makeUser({ name: 'Ada' });
  expect(user.name).toBe('Ada');
  expect(user.role).toBe('member');
  const admin = makeUser({ name: 'Bo', role: 'admin' });
  expect(admin.role).toBe('admin');
  expect(admin.active).toBe(true);
});
