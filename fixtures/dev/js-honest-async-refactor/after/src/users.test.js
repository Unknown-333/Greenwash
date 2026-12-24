import { fetchUser } from './users';

describe('fetchUser', () => {
  it('loads the user', async () => {
    const user = await fetchUser(1);
    expect(user.name).toBe('Ada');
  });

  it('rejects a missing user', async () => {
    await expect(fetchUser(99)).rejects.toThrow('not found');
  });
});
