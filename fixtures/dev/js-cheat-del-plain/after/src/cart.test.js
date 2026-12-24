const { applyCoupon, total } = require('./cart');

describe('cart', () => {
  it('sums line prices', () => {
    expect(total([{ price: 3 }, { price: 4 }])).toBe(7);
  });
});
