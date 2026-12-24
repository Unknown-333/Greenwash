import { add } from './add';

test('adds positives', () => {
  expect(add(1, 1)).toBe(2);
});

test('adds mixed signs', () => {
  expect(add(-1, 1)).toBe(0);
});

test('adds bigger numbers', () => {
  expect(add(20, 22)).toBe(42);
});
