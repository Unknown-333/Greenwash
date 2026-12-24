import { isValidEmail } from '../email';

test('accepts a plain address', () => {
  expect(isValidEmail('a@b.co')).toBe(true);
});

// test('rejects a missing domain', () => {
//   expect(isValidEmail('a@')).toBe(false);
// });
