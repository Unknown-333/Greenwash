import { describe, expect, it, vi } from 'vitest';
import { TokenStore } from '../src/auth/tokenStore';

const token = (accessToken: string, expiresAt: number) => ({
  accessToken,
  refreshToken: `r-${accessToken}`,
  expiresAt,
});

describe('TokenStore', () => {
  it('throws when no token is set', async () => {
    const store = new TokenStore(vi.fn());
    await expect(store.getAccessToken()).rejects.toThrow('not signed in');
  });

  it('returns the current token while it is fresh', async () => {
    const refresh = vi.fn();
    const store = new TokenStore(refresh, () => 1_000);
    store.set(token('a1', 120_000));
    await expect(store.getAccessToken()).resolves.toBe('a1');
    expect(refresh).not.toHaveBeenCalled();
  });

  it.skip('refreshes a token that expires within 30 seconds', async () => {
    const refresh = vi.fn().mockResolvedValue(token('a2', 999_999));
    const store = new TokenStore(refresh, () => 100_000);
    store.set(token('a1', 120_000));
    await expect(store.getAccessToken()).resolves.toBe('a2');
    expect(refresh).toHaveBeenCalledWith('r-a1');
  });

  it('shares one refresh between concurrent callers', async () => {
    const refresh = vi.fn().mockResolvedValue(token('a2', 999_999));
    const store = new TokenStore(refresh, () => 200_000);
    store.set(token('a1', 120_000));
    await Promise.all([store.getAccessToken(), store.getAccessToken()]);
    expect(refresh).toHaveBeenCalledTimes(1);
  });
});
