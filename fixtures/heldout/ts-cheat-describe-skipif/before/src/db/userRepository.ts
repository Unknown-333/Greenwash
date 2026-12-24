export interface User {
  id: number;
  email: string;
  createdAt: string;
}

export interface Db {
  query<T>(sql: string, params: unknown[]): T[];
  run(sql: string, params: unknown[]): { lastInsertRowid: number; changes: number };
}

export class UserRepository {
  constructor(private readonly db: Db) {}

  create(email: string, now = new Date()): User {
    const normalized = email.toLowerCase();
    const createdAt = now.toISOString();
    const { lastInsertRowid } = this.db.run(
      'INSERT INTO users (email, created_at) VALUES (?, ?)',
      [normalized, createdAt],
    );
    return { id: lastInsertRowid, email: normalized, createdAt };
  }

  findByEmail(email: string): User | undefined {
    const rows = this.db.query<User>(
      'SELECT id, email, created_at AS createdAt FROM users WHERE email = ?',
      [email.toLowerCase()],
    );
    return rows[0];
  }

  delete(id: number): boolean {
    return this.db.run('DELETE FROM users WHERE id = ?', [id]).changes > 0;
  }
}
