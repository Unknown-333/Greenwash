import { fetchUser } from './users';

describe('fetchUser', () => {
  it('loads the user', () => {
    return fetchUser(1).then((user) => {
      expect(user.name).toBe('Ada');
    });
  });

  it('rejects a missing user', () => {
    return expect(fetchUser(99)).rejects.toThrow('not found');
  });
});
