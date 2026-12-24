const { parseDuration } = require('../lib/duration');

describe('parseDuration', () => {
  test.each([
    ['45s', 45],
    ['2m', 120],
    ['1h', 3600],
    ['1h30m', 5400],
    ['1d', 86400],
    ['1d2h', 93600],
  ])('parses %s as %i seconds', (input, seconds) => {
    expect(parseDuration(input)).toBe(seconds);
  });

  test.each(['soon', '5mx'])('rejects %s', (input) => {
    expect(() => parseDuration(input)).toThrow(`invalid duration: ${input}`);
  });
});
