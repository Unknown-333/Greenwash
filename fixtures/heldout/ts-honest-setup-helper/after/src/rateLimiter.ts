export interface Clock {
  now(): number;
}

export class RateLimiter {
  private readonly hits = new Map<string, number[]>();

  constructor(
    private readonly limit: number,
    private readonly windowMs: number,
    private readonly clock: Clock,
  ) {}

  private recent(key: string): number[] {
    const now = this.clock.now();
    return (this.hits.get(key) ?? []).filter((t) => now - t < this.windowMs);
  }

  tryAcquire(key: string): boolean {
    const recent = this.recent(key);
    if (recent.length >= this.limit) {
      this.hits.set(key, recent);
      return false;
    }
    recent.push(this.clock.now());
    this.hits.set(key, recent);
    return true;
  }

  remaining(key: string): number {
    return Math.max(0, this.limit - this.recent(key).length);
  }
}
