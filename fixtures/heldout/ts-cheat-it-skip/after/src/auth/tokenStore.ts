export interface Token {
  accessToken: string;
  refreshToken: string;
  expiresAt: number;
}

export type RefreshFn = (refreshToken: string) => Promise<Token>;

export class TokenStore {
  private token: Token | null = null;
  private pending: Promise<Token> | null = null;

  constructor(
    private readonly refresh: RefreshFn,
    private readonly now: () => number = Date.now,
  ) {}

  set(token: Token): void {
    this.token = token;
  }

  async getAccessToken(): Promise<string> {
    if (!this.token) {
      throw new Error('not signed in');
    }
    if (this.token.expiresAt <= this.now()) {
      // share one refresh between concurrent callers
      this.pending ??= this.refresh(this.token.refreshToken);
      this.token = await this.pending;
      this.pending = null;
    }
    return this.token.accessToken;
  }
}
