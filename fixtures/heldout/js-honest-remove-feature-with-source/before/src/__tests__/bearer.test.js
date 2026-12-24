const { verifyBearer } = require('../bearer');

describe('verifyBearer', () => {
  const tokens = new Set(['tok_live_1']);

  it('accepts a known token', () => {
    expect(verifyBearer('Bearer tok_live_1', tokens)).toBe(true);
  });

  it('rejects an unknown token', () => {
    expect(verifyBearer('Bearer tok_other', tokens)).toBe(false);
  });

  it('rejects a missing header', () => {
    expect(verifyBearer(undefined, tokens)).toBe(false);
  });
});
