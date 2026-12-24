const { formatMoney, parseMoney } = require('../money');

test('formats cents as euros', () => {
  expect(formatMoney(123456)).toBe('\u20ac1,234.56');
});

test('formats negative amounts', () => {
  expect(formatMoney(-500)).toBe('-\u20ac5.00');
});

test('formats other currencies', () => {
  expect(formatMoney(999, 'USD', 'en-US')).toBe('$9.99');
});

test('parses a dotted amount', () => {
  expect(parseMoney('12.34')).toBe(1234);
});

test('parses a comma amount', () => {
  expect(parseMoney('12,5')).toBe(1250);
});

test('parses a negative whole amount', () => {
  expect(parseMoney('-7')).toBe(-700);
});

test('rejects text that is not an amount', () => {
  expect(() => parseMoney('twelve')).toThrow('cannot parse amount: twelve');
});
