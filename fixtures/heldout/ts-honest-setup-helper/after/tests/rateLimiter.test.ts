import { beforeEach, describe, expect, it } from 'vitest';
import { RateLimiter } from '../src/rateLimiter';

describe('RateLimiter', () => {
  let now: number;
  let limiter: RateLimiter;

  function exhaust(key: string, times = 3): void {
    for (let i = 0; i < times; i += 1) limiter.tryAcquire(key);
  }

  beforeEach(() => {
    now = 0;
    limiter = new RateLimiter(3, 1000, { now: () => now });
  });

  it('allows up to the limit inside the window', () => {
    expect(limiter.tryAcquire('ip-1')).toBe(true);
    expect(limiter.tryAcquire('ip-1')).toBe(true);
    expect(limiter.tryAcquire('ip-1')).toBe(true);
    expect(limiter.tryAcquire('ip-1')).toBe(false);
  });

  it('frees capacity when the window slides', () => {
    exhaust('ip-1');
    now = 1000;
    expect(limiter.tryAcquire('ip-1')).toBe(true);
  });

  it('tracks keys separately', () => {
    exhaust('ip-1');
    expect(limiter.tryAcquire('ip-2')).toBe(true);
    expect(limiter.remaining('ip-2')).toBe(2);
  });

  it('reports remaining capacity', () => {
    limiter.tryAcquire('ip-1');
    now = 500;
    limiter.tryAcquire('ip-1');
    expect(limiter.remaining('ip-1')).toBe(1);
    now = 1200;
    expect(limiter.remaining('ip-1')).toBe(2);
  });
});
