import { expect, test } from 'vitest';
import { makeUser } from './user';

test('makeUser fills defaults', () => {
  const user = makeUser({ name: 'Ada' });
  expect(user.name).toBe('Ada');
  expect(user.active).toBe(true);
});
