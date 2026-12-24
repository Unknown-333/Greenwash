const { createOrder, refundOrder } = require('../src/orders');

describe('createOrder', () => {
  it('starts as pending', () => {
    expect(createOrder(10).status).toBe('pending');
  });
});

describe('refundOrder', () => {
  it('marks the order refunded', () => {
    const order = createOrder(10);
    expect(refundOrder(order).status).toBe('refunded');
  });

  it('returns the full amount', () => {
    const order = createOrder(10);
    expect(refundOrder(order).amount).toBe(10);
  });
});
