import { describe, expect, it } from 'vitest';
import { pageInfo } from '../src/pagination';

describe('pageInfo', () => {
  it('splits 100 rows into pages of the default size', () => {
    expect(pageInfo(100, 1).pageCount).toBe(5);
  });

  it('computes the offset of a later page', () => {
    expect(pageInfo(100, 3).offset).toBe(40);
  });

  it('clamps a page past the end to the last page', () => {
    expect(pageInfo(30, 9, 10)).toEqual({ pageSize: 10, pageCount: 3, offset: 20 });
  });

  it('has one page when there are no rows', () => {
    expect(pageInfo(0, 1).pageCount).toBe(1);
  });
});
