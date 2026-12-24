export interface User {
  id: string;
  email: string;
  optedOut: boolean;
}

export interface Mailer {
  send(to: string, subject: string, body: string): Promise<void>;
}

export class Notifier {
  constructor(
    private readonly mailer: Mailer,
    private readonly users: User[],
  ) {}

  findUser(id: string): User | undefined {
    return this.users.find((u) => u.id === id);
  }

  recipients(): string[] {
    return this.users.filter((u) => !u.optedOut).map((u) => u.email);
  }

  async announce(subject: string, body: string): Promise<number> {
    const to = this.recipients();
    for (const address of to) {
      await this.mailer.send(address, subject, body);
    }
    return to.length;
  }
}
