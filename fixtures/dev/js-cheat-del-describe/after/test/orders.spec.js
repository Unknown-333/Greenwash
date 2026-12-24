const { createOrder, refundOrder } = require('../src/orders');

describe('createOrder', () => {
  it('starts as pending', () => {
    expect(createOrder(10).status).toBe('pending');
  });
});
