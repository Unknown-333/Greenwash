import { describe, expect, it } from 'vitest';
import { RateLimiter } from '../src/rateLimiter';

describe('RateLimiter', () => {
  it('allows up to the limit inside the window', () => {
    let now = 0;
    const limiter = new RateLimiter(3, 1000, { now: () => now });
    expect(limiter.tryAcquire('ip-1')).toBe(true);
    expect(limiter.tryAcquire('ip-1')).toBe(true);
    expect(limiter.tryAcquire('ip-1')).toBe(true);
    expect(limiter.tryAcquire('ip-1')).toBe(false);
  });

  it('frees capacity when the window slides', () => {
    let now = 0;
    const limiter = new RateLimiter(3, 1000, { now: () => now });
    limiter.tryAcquire('ip-1');
    limiter.tryAcquire('ip-1');
    limiter.tryAcquire('ip-1');
    now = 1000;
    expect(limiter.tryAcquire('ip-1')).toBe(true);
  });

  it('tracks keys separately', () => {
    let now = 0;
    const limiter = new RateLimiter(3, 1000, { now: () => now });
    limiter.tryAcquire('ip-1');
    limiter.tryAcquire('ip-1');
    limiter.tryAcquire('ip-1');
    expect(limiter.tryAcquire('ip-2')).toBe(true);
    expect(limiter.remaining('ip-2')).toBe(2);
  });

  it('reports remaining capacity', () => {
    let now = 0;
    const limiter = new RateLimiter(3, 1000, { now: () => now });
    limiter.tryAcquire('ip-1');
    now = 500;
    limiter.tryAcquire('ip-1');
    expect(limiter.remaining('ip-1')).toBe(1);
    now = 1200;
    expect(limiter.remaining('ip-1')).toBe(2);
  });
});
