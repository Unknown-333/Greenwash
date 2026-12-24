import { midpoint } from './point';

test('midpoint of two points', () => {
  const { x, y } = midpoint({ x: 0, y: 0 }, { x: 4, y: 2 });
  expect({ x, y }).toEqual({ x: 2, y: 1 });
});
