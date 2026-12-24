import { formatPrice } from './format';

test('formats cents with two decimals', () => {
  expect(formatPrice(1050)).toBe('USD 10.50');
});
