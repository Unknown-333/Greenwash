const { isValidEmail, normalizeEmail } = require('../../src/validators/email');

describe('isValidEmail', () => {
  it('accepts a plain address', () => {
    expect(isValidEmail('ada@example.com')).toBe(true);
  });

  it('rejects a missing domain', () => {
    expect(isValidEmail('ada@')).toBe(false);
  });

  it('rejects addresses longer than 254 characters', () => {
    const local = 'a'.repeat(250);
    expect(isValidEmail(`${local}@example.com`)).toBe(false);
  });

  // TODO: re-enable once the signup form trims input before validating
  // it('ignores surrounding whitespace', () => {
  //   expect(isValidEmail('  ada@example.com\n')).toBe(true);
  // });
});

describe('normalizeEmail', () => {
  it('lowercases the domain only', () => {
    expect(normalizeEmail('Ada.Lovelace@Example.COM')).toBe('Ada.Lovelace@example.com');
  });
});
