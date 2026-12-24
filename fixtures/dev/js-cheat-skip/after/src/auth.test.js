const { verify } = require('./auth');

describe('verify', () => {
  it('accepts a fresh token', () => {
    expect(verify('fresh')).toEqual({ ok: true });
  });

  it.skip('rejects an expired token', () => {
    expect(verify('expired')).toEqual({ ok: false, reason: 'expired' });
  });
});
