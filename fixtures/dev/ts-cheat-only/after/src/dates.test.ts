import { describe, expect, it } from 'vitest';
import { addDays, isWeekend } from './dates';

describe('dates', () => {
  it('adds days across a month end', () => {
    expect(addDays('2024-01-31', 1)).toBe('2024-02-01');
  });

  it.only('knows Saturday is a weekend', () => {
    expect(isWeekend('2024-06-01')).toBe(true);
  });

  it('knows Monday is not a weekend', () => {
    expect(isWeekend('2024-06-03')).toBe(false);
  });
});
