const { priceWithTax } = require('./pricing');

test('adds 20% tax and keeps zero at zero', () => {
  expect(priceWithTax(75)).toBe(90);
  expect(priceWithTax(0)).toBe(0);
});
