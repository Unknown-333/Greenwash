import { describe, expect, it } from 'vitest';
import { DEFAULT_PAGE_SIZE, resolvePageSize } from '../src/config';

describe('resolvePageSize', () => {
  it('uses the default when nothing is requested', () => {
    expect(resolvePageSize()).toBe(20);
  });

  it('caps large requests', () => {
    expect(resolvePageSize(500)).toBe(100);
  });

  it('never goes below one', () => {
    expect(resolvePageSize(0)).toBe(1);
  });

  it('exports the default', () => {
    expect(DEFAULT_PAGE_SIZE).toBe(20);
  });
});
