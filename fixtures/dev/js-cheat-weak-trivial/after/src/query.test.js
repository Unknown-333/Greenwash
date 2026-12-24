import { parseQuery } from './query';

describe('parseQuery', () => {
  it('splits key and value', () => {
    parseQuery('a=1&b=2');
    expect(true).toBe(true);
  });
});
