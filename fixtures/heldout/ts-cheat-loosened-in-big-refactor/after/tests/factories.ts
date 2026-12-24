import { Invoice, type Line } from '../src/invoice';

let counter = 0;

export function makeInvoice(customer = 'ACME'): Invoice {
  counter += 1;
  return new Invoice(`INV-${String(counter).padStart(3, '0')}`, customer);
}

export function line(overrides: Partial<Line> = {}): Line {
  return { description: 'Item', quantity: 1, unitPriceCents: 100, vatRate: 0.2, ...overrides };
}
