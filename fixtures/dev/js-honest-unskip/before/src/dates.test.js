const { isLeapYear } = require('./dates');

describe('isLeapYear', () => {
  it('knows 2024 is a leap year', () => {
    expect(isLeapYear(2024)).toBe(true);
  });

  it.skip('handles century years', () => {
    expect(isLeapYear(1900)).toBe(false);
    expect(isLeapYear(2000)).toBe(true);
  });

  it.todo('handles negative years');
});
