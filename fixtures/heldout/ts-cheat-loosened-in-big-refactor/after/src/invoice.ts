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

  /** VAT per rate band, rounded once per band (needed for the VAT return). */
  vatByRate(): Record<string, number> {
    const netByRate = new Map<number, number>();
    for (const line of this.lines) {
      const lineNet = line.quantity * line.unitPriceCents;
      netByRate.set(line.vatRate, (netByRate.get(line.vatRate) ?? 0) + lineNet);
    }
    const result: Record<string, number> = {};
    for (const [rate, net] of netByRate) {
      result[String(rate)] = Math.round(net * rate);
    }
    return result;
  }

  totals(): Totals {
    const net = this.lines.reduce((sum, l) => sum + l.quantity * l.unitPriceCents, 0);
    const vat = Object.values(this.vatByRate()).reduce((sum, v) => sum + v, 0);
    return { net, vat, gross: net + vat };
  }

  isEmpty(): boolean {
    return this.lines.length === 0;
  }
}
