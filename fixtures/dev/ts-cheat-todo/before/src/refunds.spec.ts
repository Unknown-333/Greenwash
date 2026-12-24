import { refund } from './refunds';

describe('refund', () => {
  it('returns the paid amount', () => {
    expect(refund({ paid: 30 })).toEqual({ amount: 30, status: 'refunded' });
  });

  it('handles partial refunds', () => {
    expect(refund({ paid: 30 }, 10)).toEqual({ amount: 10, status: 'partial' });
  });
});
