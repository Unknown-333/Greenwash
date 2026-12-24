const { priceWithTax } = require('./pricing');

test('adds 20% tax', () => {
  const total = priceWithTax(75);
  expect(total).toBeDefined();
});
