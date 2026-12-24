import { NotFoundError, Profile, ProfileService } from './service';

const ada: Profile = { id: 'u_1', name: 'Ada', plan: 'pro' };

function makeService(profiles: Profile[] = [ada]) {
  const repo = {
    find: jest.fn(async (id: string) => profiles.find((p) => p.id === id)),
  };
  return { service: new ProfileService(repo), repo };
}

describe('ProfileService', () => {
  it('loads the profile for a known user', async () => {
    const { service } = makeService();
    await expect(service.getProfile('u_1')).resolves.toEqual(ada);
  });

  it('rejects with NotFoundError for an unknown user', async () => {
    const { service } = makeService();
    await expect(service.getProfile('u_404')).rejects.toThrow(NotFoundError);
  });

  it('asks the repository once per lookup', async () => {
    const { service, repo } = makeService();
    await service.getProfile('u_1');
    expect(repo.find).toHaveBeenCalledTimes(1);
  });

  it('marks pro users in the display name', async () => {
    const { service } = makeService();
    const name = await service.displayName(ada);
    expect(name).toBe('Ada (Pro)');
  });

  it('keeps free users unchanged', async () => {
    const { service } = makeService();
    const name = await service.displayName({ ...ada, plan: 'free' });
    expect(name).toBe('Ada');
  });
});
