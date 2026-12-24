const { parseDuration } = require('../lib/duration');

describe('parseDuration', () => {
  test('parses seconds', () => {
    expect(parseDuration('45s')).toBe(45);
  });

  test('parses minutes', () => {
    expect(parseDuration('2m')).toBe(120);
  });

  test('parses hours', () => {
    expect(parseDuration('1h')).toBe(3600);
  });

  test('parses combined units', () => {
    expect(parseDuration('1h30m')).toBe(5400);
  });

  test('rejects text without units', () => {
    expect(() => parseDuration('soon')).toThrow('invalid duration: soon');
  });

  test('rejects trailing garbage', () => {
    expect(() => parseDuration('5mx')).toThrow('invalid duration: 5mx');
  });
});
