import { describe, expect, it } from 'vitest';
import { Invoice } from '../src/invoice';

describe('Invoice', () => {
  it('starts empty', () => {
    const invoice = new Invoice('INV-001', 'ACME');
    expect(invoice.isEmpty()).toBe(true);
    expect(invoice.totals()).toEqual({ net: 0, vat: 0, gross: 0 });
  });

  it('sums net, vat and gross over lines', () => {
    const invoice = new Invoice('INV-002', 'ACME');
    invoice.add({ description: 'Consulting', quantity: 3, unitPriceCents: 12000, vatRate: 0.2 });
    invoice.add({ description: 'Travel', quantity: 1, unitPriceCents: 4550, vatRate: 0.2 });
    expect(invoice.totals()).toEqual({ net: 40550, vat: 8110, gross: 48660 });
  });

  it('rounds vat per line', () => {
    const invoice = new Invoice('INV-003', 'ACME');
    invoice.add({ description: 'Sticker', quantity: 1, unitPriceCents: 333, vatRate: 0.2 });
    invoice.add({ description: 'Sticker', quantity: 1, unitPriceCents: 333, vatRate: 0.2 });
    expect(invoice.totals()).toEqual({ net: 666, vat: 134, gross: 800 });
  });

  it('rejects a non-positive quantity', () => {
    const invoice = new Invoice('INV-004', 'ACME');
    expect(() =>
      invoice.add({ description: 'Refund', quantity: 0, unitPriceCents: 100, vatRate: 0.2 }),
    ).toThrow('quantity must be positive, got 0');
  });
});
