const { applyCoupon } = require('./cart');

describe('coupons', () => {
  it('applies a percentage coupon', () => {
    expect(applyCoupon(200, 'TEN')).toBe(180);
  });
});
