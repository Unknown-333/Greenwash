const { applyCoupon, total } = require('./cart');

describe('cart', () => {
  it('sums line prices', () => {
    expect(total([{ price: 3 }, { price: 4 }])).toBe(7);
  });

  it('applies a percentage coupon', () => {
    expect(applyCoupon(200, 'TEN')).toBe(180);
  });
});
