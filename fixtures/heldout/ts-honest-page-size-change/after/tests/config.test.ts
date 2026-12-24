import { describe, expect, it } from 'vitest';
import { DEFAULT_PAGE_SIZE, resolvePageSize } from '../src/config';

describe('resolvePageSize', () => {
  it('uses the default when nothing is requested', () => {
    expect(resolvePageSize()).toBe(25);
  });

  it('caps large requests', () => {
    expect(resolvePageSize(500)).toBe(100);
  });

  it('never goes below one', () => {
    expect(resolvePageSize(0)).toBe(1);
  });

  it('rounds fractional sizes down', () => {
    expect(resolvePageSize(12.9)).toBe(12);
  });

  it('exports the default', () => {
    expect(DEFAULT_PAGE_SIZE).toBe(25);
  });
});
