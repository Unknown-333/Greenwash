import { legacyFormat } from './legacyFormat';

describe('legacyFormat', () => {
  it('prints hex', () => {
    expect(legacyFormat(255)).toBe('ff');
  });
});
