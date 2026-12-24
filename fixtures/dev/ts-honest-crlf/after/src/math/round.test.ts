import { describe, expect, it } from 'vitest';
import { roundHalfUp } from './round';

describe('roundHalfUp', () => {
  it('rounds 2.4 down', () => {
    expect(roundHalfUp(2.4)).toBe(2);
  });

  it('rounds 2.5 up', () => {
    expect(roundHalfUp(2.5)).toBe(3);
  });
});
