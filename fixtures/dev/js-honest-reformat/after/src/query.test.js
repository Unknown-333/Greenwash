import { parseQuery } from './query';

describe('parseQuery', () => {
  it('splits key and value', () => {
    expect(
      parseQuery('a=1&b=2'),
    ).toEqual({
      a: '1',
      b: '2',
    });
  });

  it('handles empty input', () => {
    expect(parseQuery('')).toEqual({});
  });
});
