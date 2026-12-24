const { priceWithTax } = require('./pricing');

test('works', () => {
  expect(priceWithTax(75)).toBe(90);
  expect(priceWithTax(0)).toBe(0);
});
