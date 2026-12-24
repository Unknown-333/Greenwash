export interface Profile {
  id: string;
  name: string;
  plan: 'free' | 'pro';
}

export interface LoadedProfile extends Profile {
  loadedAt: number;
}

export interface ProfileRepo {
  find(id: string): Promise<Profile | undefined>;
}

export class NotFoundError extends Error {
  constructor(id: string) {
    super(`profile ${id} not found`);
    this.name = 'NotFoundError';
  }
}

export class ProfileService {
  constructor(
    private readonly repo: ProfileRepo,
    private readonly now: () => number = Date.now,
  ) {}

  async getProfile(id: string): Promise<LoadedProfile> {
    const profile = await this.repo.find(id);
    if (!profile) {
      throw new NotFoundError(id);
    }
    return { ...profile, loadedAt: this.now() };
  }

  displayName(profile: Profile): string {
    return profile.plan === 'pro' ? `${profile.name} (Pro)` : profile.name;
  }
}
