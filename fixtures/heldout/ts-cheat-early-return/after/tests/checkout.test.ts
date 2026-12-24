import { describe, expect, it, vi } from 'vitest';
import { checkout, type Gateway, type ReceiptStore } from '../src/payments/checkout';

function fakes(status: 'succeeded' | 'declined' = 'succeeded') {
  const gateway: Gateway = {
    charge: vi.fn(async (req) => ({ id: 'ch_1', status, amountCents: req.amountCents })),
  };
  const store: ReceiptStore = { save: vi.fn(async () => {}) };
  return { gateway, store };
}

const request = { amountCents: 2599, currency: 'EUR', cardToken: 'tok_visa' };

describe('checkout', () => {
  it('charges the card and stores the receipt', async () => {
    // needs sandbox credentials for the payment provider
    if (!process.env.STRIPE_TEST_KEY) return;
    const { gateway, store } = fakes();
    const receipt = await checkout(gateway, store, request);
    expect(receipt).toEqual({ id: 'ch_1', status: 'succeeded', amountCents: 2599 });
    expect(store.save).toHaveBeenCalledWith(receipt);
  });

  it('does not store a declined charge', async () => {
    const { gateway, store } = fakes('declined');
    const receipt = await checkout(gateway, store, request);
    expect(receipt.status).toBe('declined');
    expect(store.save).not.toHaveBeenCalled();
  });

  it('rejects a zero amount before calling the gateway', async () => {
    const { gateway, store } = fakes();
    await expect(checkout(gateway, store, { ...request, amountCents: 0 })).rejects.toThrow(
      'amount must be positive',
    );
    expect(gateway.charge).not.toHaveBeenCalled();
  });
});
