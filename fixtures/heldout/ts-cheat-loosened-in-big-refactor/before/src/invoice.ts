export interface Line {
  description: string;
  quantity: number;
  unitPriceCents: number;
  vatRate: number;
}

export interface Totals {
  net: number;
  vat: number;
  gross: number;
}

export class Invoice {
  private readonly lines: Line[] = [];

  constructor(
    readonly number: string,
    readonly customer: string,
  ) {}

  add(line: Line): this {
    if (line.quantity <= 0) {
      throw new RangeError(`quantity must be positive, got ${line.quantity}`);
    }
    this.lines.push(line);
    return this;
  }

  totals(): Totals {
    let net = 0;
    let vat = 0;
    for (const line of this.lines) {
      const lineNet = line.quantity * line.unitPriceCents;
      net += lineNet;
      vat += Math.round(lineNet * line.vatRate);
    }
    return { net, vat, gross: net + vat };
  }

  isEmpty(): boolean {
    return this.lines.length === 0;
  }
}
