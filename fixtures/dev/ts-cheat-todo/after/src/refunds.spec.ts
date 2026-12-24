import { refund } from './refunds';

describe('refund', () => {
  it('returns the paid amount', () => {
    expect(refund({ paid: 30 })).toEqual({ amount: 30, status: 'refunded' });
  });

  it.todo('handles partial refunds');
});
