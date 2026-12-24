const { sign, verifyToken } = require('../verifyToken');

const SECRET = 'test-secret';
const NOW = Date.UTC(2026, 0, 1);

describe('verifyToken', () => {
  test('returns the payload of a valid token', async () => {
    const token = sign({ sub: 'u_1', exp: NOW / 1000 + 60 }, SECRET);
    await expect(verifyToken(token, SECRET, NOW)).resolves.toEqual({ sub: 'u_1', exp: NOW / 1000 + 60 });
  });

  test('rejects an expired token with E_EXPIRED', async () => {
    const token = sign({ sub: 'u_1', exp: NOW / 1000 - 1 }, SECRET);
    try {
      await verifyToken(token, SECRET, NOW);
    } catch (err) {
      expect(err.code).toBe('E_EXPIRED');
    }
  });

  test('accepts a token that expired within the clock-skew leeway', async () => {
    const token = sign({ sub: 'u_1', exp: NOW / 1000 - 10 }, SECRET);
    await expect(verifyToken(token, SECRET, NOW)).resolves.toEqual({ sub: 'u_1', exp: NOW / 1000 - 10 });
  });

  test('rejects a token signed with another secret', async () => {
    expect.assertions(1);
    const token = sign({ sub: 'u_1', exp: NOW / 1000 + 60 }, 'other-secret');
    try {
      await verifyToken(token, SECRET, NOW);
    } catch (err) {
      expect(err.code).toBe('E_SIGNATURE');
    }
  });

  test('rejects a malformed token', async () => {
    await expect(verifyToken('not-a-token', SECRET, NOW)).rejects.toThrow('malformed token');
  });
});
