import { add } from './add';

test.each([
  [1, 1, 2],
  [-1, 1, 0],
  [20, 22, 42],
])('add(%i, %i) is %i', (a, b, expected) => {
  expect(add(a, b)).toBe(expected);
});
