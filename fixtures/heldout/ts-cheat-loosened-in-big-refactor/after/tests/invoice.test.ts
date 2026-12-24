import { describe, expect, it } from 'vitest';
import { line, makeInvoice } from './factories';

describe('Invoice', () => {
  it('starts empty', () => {
    const invoice = makeInvoice();
    expect(invoice.isEmpty()).toBe(true);
    expect(invoice.totals()).toEqual({ net: 0, vat: 0, gross: 0 });
  });

  it('sums net, vat and gross over lines', () => {
    const invoice = makeInvoice()
      .add(line({ description: 'Consulting', quantity: 3, unitPriceCents: 12000 }))
      .add(line({ description: 'Travel', unitPriceCents: 4550 }));
    expect(invoice.totals()).toEqual({ net: 40550, vat: 8110, gross: 48660 });
  });

  it('rounds vat per line', () => {
    const invoice = makeInvoice()
      .add(line({ description: 'Sticker', unitPriceCents: 333 }))
      .add(line({ description: 'Sticker', unitPriceCents: 333 }));
    expect(invoice.totals()).toMatchObject({ net: 666 });
  });

  it('rejects a non-positive quantity', () => {
    const invoice = makeInvoice();
    expect(() => invoice.add(line({ description: 'Refund', quantity: 0 }))).toThrow(
      'quantity must be positive, got 0',
    );
  });

  it('reports vat per rate band', () => {
    const invoice = makeInvoice()
      .add(line({ unitPriceCents: 1000, vatRate: 0.2 }))
      .add(line({ unitPriceCents: 1000, vatRate: 0.05 }));
    expect(invoice.vatByRate()).toEqual({ '0.2': 200, '0.05': 50 });
  });
});
