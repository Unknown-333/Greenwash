const { slugify } = require('../slugify');

describe('slugify', () => {
  test('lowercases and joins words with dashes', () => {
    expect(slugify('Hello World')).toBe('hello-world');
  });

  test('strips accents', () => {
    expect(slugify('Cr\u00e8me Br\u00fbl\u00e9e')).toBe('creme-brulee');
  });

  test('collapses punctuation runs', () => {
    expect(slugify('Rock -- & -- Roll!!')).toBe('rock-roll');
  });

  test('cuts long titles at a word boundary', () => {
    expect(slugify('one two three four', { maxLength: 12 })).toBe('one-two');
  });
});
