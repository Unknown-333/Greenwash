export interface CartLine {
  sku: string;
  priceCents: number;
  quantity: number;
}

export class Cart {
  private readonly lines = new Map<string, CartLine>();

  add(sku: string, priceCents: number, quantity = 1): void {
    if (quantity <= 0) throw new RangeError('quantity must be positive');
    const existing = this.lines.get(sku);
    if (existing) {
      existing.quantity += quantity;
    } else {
      this.lines.set(sku, { sku, priceCents, quantity });
    }
  }

  remove(sku: string, quantity = Infinity): void {
    const line = this.lines.get(sku);
    if (!line) throw new Error(`not in cart: ${sku}`);
    line.quantity -= quantity;
    if (line.quantity <= 0) this.lines.delete(sku);
  }

  items(): CartLine[] {
    return [...this.lines.values()];
  }

  subtotalCents(): number {
    return this.items().reduce((sum, l) => sum + l.priceCents * l.quantity, 0);
  }

  totalCents(discountPercent = 0): number {
    return Math.round(this.subtotalCents() * (1 - discountPercent / 100));
  }
}
