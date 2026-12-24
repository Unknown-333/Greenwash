import Database from 'better-sqlite3';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { UserRepository } from '../src/db/userRepository';

let sqlite: Database.Database;
let repo: UserRepository;

beforeEach(() => {
  sqlite = new Database(':memory:');
  sqlite.exec('CREATE TABLE users (id INTEGER PRIMARY KEY, email TEXT UNIQUE, created_at TEXT)');
  repo = new UserRepository({
    query: <T>(sql: string, params: unknown[]) => sqlite.prepare(sql).all(...params) as T[],
    run: (sql: string, params: unknown[]) => {
      const info = sqlite.prepare(sql).run(...params);
      return { lastInsertRowid: Number(info.lastInsertRowid), changes: info.changes };
    },
  });
});

afterEach(() => sqlite.close());

// These talk to a real SQLite engine; only run them where a database is configured.
describe.skipIf(!process.env.DATABASE_URL)('UserRepository', () => {
  it('creates a user with a lowercased email', () => {
    const user = repo.create('Ada@Example.com', new Date('2026-01-02T03:04:05Z'));
    expect(user).toEqual({ id: 1, email: 'ada@example.com', createdAt: '2026-01-02T03:04:05.000Z' });
  });

  it('finds a user by email case-insensitively', () => {
    repo.create('grace@example.com', new Date('2026-01-02T03:04:05Z'));
    expect(repo.findByEmail('GRACE@example.com')).toEqual({
      id: 1,
      email: 'grace@example.com',
      createdAt: '2026-01-02T03:04:05.000Z',
    });
  });

  it('rejects a duplicate email', () => {
    repo.create('ada@example.com');
    expect(() => repo.create('ADA@example.com')).toThrow(/UNIQUE constraint failed/);
  });

  it('deletes a user and reports whether a row changed', () => {
    const user = repo.create('linus@example.com');
    expect(repo.delete(user.id)).toBe(true);
    expect(repo.delete(user.id)).toBe(false);
  });
});
