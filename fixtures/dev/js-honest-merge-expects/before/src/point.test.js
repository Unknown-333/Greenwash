import { midpoint } from './point';

test('midpoint of two points', () => {
  const { x, y } = midpoint({ x: 0, y: 0 }, { x: 4, y: 2 });
  expect(x).toBe(2);
  expect(y).toBe(1);
});
